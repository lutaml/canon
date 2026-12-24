# frozen_string_literal: true

module Canon
  module Xml
    # The XML lane's per-Ractor operating context — the ONE home for
    # every piece of mutable state the lane needs (the Moxml engine
    # context, the resolved XML backend, and the bounded construction
    # caches).
    #
    # == The state taxonomy this class enforces
    #
    # * **Global read-only content is shared** by every Ractor: frozen
    #   constants, the node classes, and TreeBuilder's construction
    #   kernel ({TreeBuilder::DEFAULT} is frozen and stateless).
    # * **Mutable state is Context, never global.** Nothing mutable is
    #   published through a class ivar or a constant: Ruby forbids a
    #   worker Ractor from writing either, so a module-level memo makes
    #   the lane unusable off the main Ractor (canon#362, canon#363).
    #   Each Ractor builds its own Context on first use instead.
    #
    #   Canon::Xml::Context.local.moxml_context  # this Ractor's engine
    #
    # Only immutable derived data (a backend Symbol) is memoized here, and
    # only ever per Ractor: the value a Ractor resolves is a fact of the
    # runtime, so every Ractor agrees — which is what keeps engine
    # selection Ractor-invariant (canon#364).
    #
    # == Threads
    #
    # Threads inside one Ractor share the instance (Ractor-local storage
    # is per Ractor, not per thread). The caches below are plain Hashes
    # written under the GVL: a single write is atomic, so concurrent use
    # costs at most a duplicated frozen copy of the same string — never a
    # corrupt cache, a wrong tree, or a raised exception. The previous
    # design shared ONE mutable instance across every Ractor and thread
    # with no lock at all (canon#363).
    class Context
      STORE_KEY = :canon_xml_context

      # Repetitive short strings — element/attribute names, prefixes,
      # namespace URIs — are interned so one frozen instance is shared
      # across every tree this Ractor builds: a thousand `<p>` elements
      # hold one "p". Bounded; cleared when full.
      INTERN_LIMIT = 8192

      # Namespace-node arrays, cached per merged scope object. Bounded;
      # cleared when full.
      NAMESPACE_NODE_LIMIT = 4096

      class << self
        # The Context of the calling Ractor, built on first use.
        #
        # `Ractor.current[key]` is Ractor-local: its values never cross a
        # Ractor boundary, which is exactly what an unshareable engine
        # context requires. Ractor-less runtimes fall back to thread
        # variables.
        def local
          if defined?(::Ractor)
            ::Ractor.current[STORE_KEY] ||= new
          else
            thread_store[STORE_KEY] ||= new
          end
        end

        private

        # Ruby < 3.0 has no Ractor: thread variables stand in for
        # Ractor-local storage.
        def thread_store
          Thread.current.thread_variable_get(STORE_KEY) ||
            Thread.current.thread_variable_set(STORE_KEY, {})
        end
      end

      def initialize
        @moxml_context = nil
        @xml_backend = nil
        @intern_cache = {}
        @namespace_node_cache = {}.compare_by_identity
      end

      # --- Engine ---

      # The Moxml engine context of this Ractor. Moxml contexts are
      # unshareable and are never published: each Ractor owns its own,
      # resolved against moxml's adapter preference (leptris when
      # installed and capable, nokogiri otherwise).
      def moxml_context
        @moxml_context ||= Moxml.new
      end

      # The XML backend this Ractor resolved (see Canon::XmlBackend).
      # Memoized per Ractor: the value is immutable data, but the memo
      # slot cannot be a module ivar, and a worker cannot inherit the
      # main Ractor's ENV-derived answer.
      def xml_backend
        @xml_backend ||= yield
      end

      # Clears the memoized backend (Canon::XmlBackend.reset!).
      def xml_backend=(backend)
        @xml_backend = backend
      end

      # --- Construction caches (Canon::Xml::TreeBuilder) ---

      # A frozen instance of `string`, shared by every tree this Ractor
      # builds. nil passes through. Values (text content, attribute
      # values) are unique and are never interned.
      def intern(string)
        return string if string.nil?

        @intern_cache.clear if @intern_cache.size >= INTERN_LIMIT
        @intern_cache.fetch(string) { @intern_cache[string] = string.freeze }
      end

      # The namespace-node array for a merged `scope`, cached per scope
      # object (identity keyed: two equal-content scopes from different
      # trees stay distinct). The caller builds the nodes — TreeBuilder
      # owns construction, the Context owns the memo.
      def namespace_nodes_for(scope)
        @namespace_node_cache.clear if @namespace_node_cache.size >= NAMESPACE_NODE_LIMIT
        @namespace_node_cache[scope] ||= yield.freeze
      end
    end
  end
end
