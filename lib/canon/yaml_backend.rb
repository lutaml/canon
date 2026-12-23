# frozen_string_literal: true

module Canon
  # Selection of the YAML engine: :psych (stdlib) or :yeptris
  # (FFI over libyeptris — the YAML counterpart of the leptris XML
  # stack).
  #
  # Mirrors XmlBackend's discipline (MECE — this module owns selection,
  # YamlParsing owns the calls). yeptris loads 4.5–5x faster than Psych
  # (0.1.28 Marshal materialization, 2,000-item document) and the
  # Psych-safe_load parity spec runs clean — the former gate-blockers
  # (yeptris-ruby#29/#30/#31) are all fixed upstream. The default
  # therefore follows availability: yeptris when loadable, Psych
  # otherwise. CANON_YAML_BACKEND=psych forces the stdlib engine.
  #
  # Only the namespaced API (Yeptris::YAML) is ever used — requiring
  # "yeptris/psych" rebinds the global ::Psych constant for the whole
  # process, which a library must never do.
  module YamlBackend
    VALID_BACKENDS = %i[psych yeptris].freeze

    class << self
      def active
        @active ||= begin
          wanted = forced || (yeptris_available? ? :yeptris : :psych)
          # A forced yeptris without a loadable gem/native lib must
          # degrade to Psych, not NameError in the gateway.
          wanted = :psych if wanted == :yeptris && !yeptris_available?
          wanted
        end
      end

      def psych?
        active == :psych
      end

      def yeptris?
        active == :yeptris
      end

      def reset!
        @active = nil
      end

      def yeptris_available?
        return false if RUBY_ENGINE == "opal"

        require "yeptris"
        Yeptris::YAML.respond_to?(:load)
      rescue LoadError, StandardError
        false
      end

      private

      def forced
        value = ENV["CANON_YAML_BACKEND"].to_s.downcase
        return nil unless VALID_BACKENDS.include?(value.to_sym)

        value.to_sym
      end
    end
  end
end
