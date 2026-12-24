# frozen_string_literal: true

# digest/sha256 must load explicitly so Digest::SHA256 is available
# to the cache keys.
require "digest/sha2"

module Canon
  # Cache for expensive operations during document comparison
  #
  # Provides thread-safe caching with size limits to prevent memory bloat.
  # Uses LRU (Least Recently Used) eviction when cache is full.
  #
  # Cached values are mutable, per-Ractor state: every Ractor — the main
  # one included — owns its own {Store}, so neither a lock nor a cache
  # table crosses the Ractor boundary (lutaml/canon#367).  Only the
  # immutable metadata (the size limit) is shared.
  #
  # @example Cache a parsed document
  #   key = Cache.key_for_document(xml_string, :xml, :none)
  #   parsed = Cache.fetch(:document_parse, key) { parse_xml(xml_string) }
  #
  # @example Clear all caches (e.g., between test cases)
  #   Cache.clear_all
  module Cache
    # Maximum number of entries per cache category
    MAX_CACHE_SIZE = 100

    # Worker Ractors keep their store in the Ractor-local bag that
    # lutaml/canon#371's RactorSupport.local uses.
    LOCAL_SLOT = :canon_ractor_local
    STORE_KEY = :cache_store
    private_constant :LOCAL_SLOT, :STORE_KEY

    # One Ractor's cache: category → key → entry. The entries are the
    # Ractor's own mutable state; the only shared metadata is the size
    # limit.
    class Store
      def initialize(max_size = MAX_CACHE_SIZE)
        @max_size = max_size
        @caches = {}
        @clock = 0
        @lock = Mutex.new
      end

      # Fetch a value, or compute and cache it.
      #
      # The lock covers the cache operations only — never the compute
      # block — so threads sharing a Ractor stay parallel; duplicate
      # computes for the same key may race (last write wins), which any
      # check-then-compute cache accepts.
      #
      # @param category [Symbol] Cache category
      # @param key [String] Cache key
      # @yield Block to compute value if not cached
      # @return [Object] Cached or computed value
      def fetch(category, key)
        @lock.synchronize do
          cache = (@caches[category] ||= {})
          entry = cache[key]
          if entry
            entry[:accessed] = tick
            return entry[:value]
          end
        end

        value = yield

        @lock.synchronize do
          cache = (@caches[category] ||= {})
          evict(cache) if cache.size >= @max_size
          cache[key] = { value: value, accessed: tick }
        end
        value
      end

      # Drop every entry of every category.
      def clear_all
        @lock.synchronize { @caches.clear }
      end

      # Drop every entry of one category.
      #
      # @param category [Symbol] Cache category to clear
      def clear_category(category)
        @lock.synchronize { @caches[category]&.clear }
      end

      # Entry count per category.
      #
      # @return [Hash{Symbol => Integer}]
      def stats
        @lock.synchronize { @caches.transform_values(&:size) }
      end

      private

      # Monotonic access counter for LRU ordering.
      def tick
        @clock += 1
      end

      # Evict the least recently used entry.
      def evict(cache)
        oldest_key = cache.min_by { |_, v| v[:accessed] }&.first
        cache.delete(oldest_key) if oldest_key
      end
    end

    class << self
      # The cache store of the current Ractor.
      #
      # Follows canon's two-tier Ractor law (lutaml/canon#371): global
      # read-only content is shared, mutable state stays per Ractor. The
      # main Ractor keeps its store in this module's ivar, shared by the
      # threads running in it; a worker Ractor — which Ruby forbids from
      # setting a module ivar — keeps its own in its Ractor-local bag. No
      # cache table and no lock crosses the Ractor boundary
      # (lutaml/canon#367).
      #
      # @return [Store] the Ractor-local cache
      def store
        return @store ||= Store.new if main_ractor?

        bag = Thread.current[LOCAL_SLOT] ||= {}
        bag[STORE_KEY] ||= Store.new
      end

      # Fetch a value from cache, or compute and cache it.
      #
      # @param category [Symbol] Cache category (:document_parse, :format_detect, etc.)
      # @param key [String] Cache key
      # @yield Block to compute value if not cached
      # @return [Object] Cached or computed value
      def fetch(category, key, &compute)
        store.fetch(category, key, &compute)
      end

      # Clear all caches of the current Ractor
      #
      # Useful for tests or when memory needs to be freed
      def clear_all
        store.clear_all
      end

      # Clear a specific cache category of the current Ractor
      #
      # @param category [Symbol] Cache category to clear
      def clear_category(category)
        store.clear_category(category)
      end

      # Get cache statistics for the current Ractor
      #
      # @return [Hash] Statistics about cache usage
      def stats
        store.stats
      end

      # Generate cache key for document parsing
      def key_for_document(content, format, preprocessing)
        "doc:#{format}:#{preprocessing}:#{content_hash(content)}"
      end

      # Generate cache key for XML canonicalization
      def key_for_c14n(content, with_comments)
        "c14n:#{with_comments}:#{content_hash(content)}"
      end

      # Generate cache key for preprocessing
      def key_for_preprocessing(content, preprocessing)
        "pre:#{preprocessing}:#{content_hash(content)}"
      end

      private

      # True in the main Ractor, and on runtimes without Ractor — the only
      # Ractor allowed to hold module-level state. The same test as
      # lutaml/canon#371's RactorSupport.main_ractor?; carried locally so
      # this fix does not depend on that PR.
      def main_ractor?
        !defined?(::Ractor) || ::Ractor.current == ::Ractor.main
      end

      # Generate a hash string for cache keys
      def content_hash(content)
        ::Digest::SHA256.hexdigest(content)[0..16]
      end
    end
  end
end
