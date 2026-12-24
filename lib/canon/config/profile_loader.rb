# frozen_string_literal: true

require "yaml"

module Canon
  class Config
    # Loads configuration profiles from YAML files.
    # Supports built-in profiles (shipped with the gem) and external file paths.
    # Profiles can inherit from other profiles via the +inherits+ key.
    class ProfileLoader
      PROFILES_DIR = File.expand_path("profiles", __dir__).freeze

      # The Ractor-local bag slot a worker caches the profiles it loaded
      # itself in (see Canon::RactorSupport.local).
      LOCAL_CACHE_KEY = :profile_loader_cache
      private_constant :LOCAL_CACHE_KEY

      # The empty cache, before any profile is loaded.
      EMPTY_CACHE = {}.freeze
      private_constant :EMPTY_CACHE

      class << self
        # Load a profile by name (Symbol for built-in) or file path (String).
        # Returns a merged Hash with inheritance resolved.
        #
        # Profile content is GLOBAL READ-ONLY content: the main Ractor caches
        # what it loaded and republishes the whole cache deep-frozen on every
        # new entry (copy-on-write), so worker Ractors read it. A worker that
        # arrives first loads the profile itself into its own bag — Ruby
        # forbids a non-main Ractor from writing the module ivar, which the
        # old `@cache ||= {}` did (canon#366).
        def load(name_or_path)
          key = cache_key(name_or_path)
          return load_in_worker(key, name_or_path) unless Canon::RactorSupport.main_ractor?

          return cache[key] if cache.key?(key)

          resolved = Canon::RactorSupport.shareable_value(resolve(name_or_path, []))
          @cache = Canon::RactorSupport.shareable_value(cache.merge(key => resolved))
          resolved
        end

        # List available built-in profile names.
        def available_profiles
          return [] unless Dir.exist?(PROFILES_DIR)

          Dir.glob(File.join(PROFILES_DIR, "*.yml")).map do |path|
            File.basename(path, ".yml").to_sym
          end.sort
        end

        # Drop the profiles cached by this Ractor.
        def reset_cache!
          if Canon::RactorSupport.main_ractor?
            @cache = nil
          else
            Canon::RactorSupport.local.delete(LOCAL_CACHE_KEY)
          end
        end

        # Deep merge two hashes. Arrays are replaced (not concatenated).
        def deep_merge(base, overlay)
          result = base.dup
          overlay.each do |key, value|
            result[key] = if result[key].is_a?(Hash) && value.is_a?(Hash)
                            deep_merge(result[key], value)
                          else
                            value
                          end
          end
          result
        end

        private

        # The profiles this Ractor has loaded. The main Ractor's cache is a
        # module ivar holding shareable content, so workers read it too;
        # EMPTY_CACHE keeps the copy-on-write in +load+ allocation-free
        # until the first profile lands.
        def cache
          @cache || EMPTY_CACHE
        end

        # A worker's load: its own bag first, then what the main Ractor
        # already published, and only then the file — which it caches in its
        # bag, never in the module ivar.
        def load_in_worker(key, name_or_path)
          local_cache = Canon::RactorSupport.local[LOCAL_CACHE_KEY] ||= {}
          return local_cache[key] if local_cache.key?(key)
          return cache[key] if cache.key?(key)

          local_cache[key] = Canon::RactorSupport.shareable_value(
            resolve(name_or_path, []),
          )
        end

        def cache_key(name_or_path)
          if name_or_path.is_a?(Symbol)
            name_or_path
          else
            File.expand_path(name_or_path.to_s)
          end
        end

        # Resolve a profile, following inheritance chain.
        # +seen+ tracks visited profiles for cycle detection.
        def resolve(name_or_path, seen)
          path = resolve_path(name_or_path)
          resolve_from_path(path, seen)
        end

        def resolve_from_path(path, seen)
          canonical = File.expand_path(path)

          if seen.include?(canonical)
            chain = seen.map { |s| File.basename(s, ".yml") }.join(" -> ")
            raise Canon::Error,
                  "Profile inheritance cycle detected: #{chain} -> #{File.basename(
                    canonical, '.yml'
                  )}"
          end

          seen = seen + [canonical]
          data = load_yaml(path)

          if data["inherits"]
            parent_path = resolve_inherits_path(data["inherits"])
            parent = resolve_from_path(parent_path, seen)
            data = deep_merge(parent, data)
          end

          data.delete("inherits")
          data
        end

        # Determine the YAML file path from a name or path value.
        # Symbols are looked up as built-in profiles; strings are treated
        # as file paths.
        def resolve_path(name_or_path)
          if name_or_path.is_a?(Symbol)
            path = File.join(PROFILES_DIR, "#{name_or_path}.yml")
            unless File.exist?(path)
              available = available_profiles.join(", ")
              raise Canon::Error,
                    "Unknown config profile: #{name_or_path}. Available: #{available}"
            end

            path
          else
            expanded = File.expand_path(name_or_path.to_s)
            unless File.exist?(expanded)
              raise Canon::Error, "Profile file not found: #{expanded}"
            end

            expanded
          end
        end

        # Resolve an +inherits+ value from YAML (always a string).
        # Tries built-in profile name first, then file path.
        def resolve_inherits_path(value)
          builtin = File.join(PROFILES_DIR, "#{value}.yml")
          return builtin if File.exist?(builtin)

          expanded = File.expand_path(value)
          return expanded if File.exist?(expanded)

          raise Canon::Error, "Inherited profile not found: #{value}"
        end

        def load_yaml(path)
          content = File.read(path)
          Canon::YamlParsing.safe_load(content, permitted_classes: [Symbol]) || {}
        end
      end
    end
  end
end
