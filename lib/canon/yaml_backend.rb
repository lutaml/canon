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

    # The Ractor-local bag slot the resolved backend is memoised in
    # (see Canon::RactorSupport.local).
    ACTIVE_KEY = :yaml_backend_active
    private_constant :ACTIVE_KEY

    class << self
      # The active backend, resolved once per Ractor.
      #
      # The memo is per-Ractor Context, never a module ivar a worker
      # wrote: Ruby forbids that, so the first YAML call in a worker raised
      # Ractor::IsolationError (canon#375). The main Ractor keeps its memo
      # in the module ivar, a worker in its own bag. The engine is a process
      # level fact, so a worker adopts what the main Ractor resolved and only
      # probes for itself when it arrives first — probing cannot be relied on
      # off the main Ractor on Ruby 3.3, where the engine's own lazily
      # required constants are unreachable.
      def active
        unless Canon::RactorSupport.main_ractor?
          return @active || (Canon::RactorSupport.local[ACTIVE_KEY] ||= detect)
        end

        @active ||= detect
      end

      def psych?
        active == :psych
      end

      def yeptris?
        active == :yeptris
      end

      # Clears this Ractor's memo so the backend is resolved again (specs
      # and ENV changes). Resets the current Ractor's state.
      def reset!
        if Canon::RactorSupport.main_ractor?
          @active = nil
        else
          Canon::RactorSupport.local.delete(ACTIVE_KEY)
        end
      end

      def yeptris_available?
        require "yeptris"
        Yeptris::YAML.respond_to?(:load)
      rescue LoadError, StandardError
        false
      end

      private

      # Resolve the backend for this Ractor: an explicit CANON_YAML_BACKEND
      # wins, otherwise the engine follows availability.
      def detect
        wanted = forced || (yeptris_available? ? :yeptris : :psych)
        # A forced yeptris without a loadable gem/native lib must
        # degrade to Psych, not NameError in the gateway.
        wanted = :psych if wanted == :yeptris && !yeptris_available?
        wanted
      end

      def forced
        value = ENV["CANON_YAML_BACKEND"].to_s.downcase
        return nil unless VALID_BACKENDS.include?(value.to_sym)

        value.to_sym
      end
    end
  end
end
