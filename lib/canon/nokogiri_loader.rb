# frozen_string_literal: true

module Canon
  # Nokogiri is an OPTIONAL dependency.
  #
  # canon's XML engine runs on moxml's resolved adapter — leptris on every
  # platform (leptris ships native gems for all of them, including platforms
  # where nokogiri has no prebuilt). Nokogiri is required only by the raw
  # `CANON_XML_BACKEND=nokogiri` engine and by HTML support (moxml has no
  # HTML adapter). Everything here turns "nokogiri missing" into a loud,
  # actionable Canon::Error at the moment a nokogiri-only feature is used,
  # instead of a LoadError at gem-install or require time.
  module NokogiriLoader
    MSG = "requires the nokogiri gem, which is not installed. " \
          "XML canonicalization, comparison, diffing, and pretty-printing " \
          "work without it (moxml + leptris engine); install nokogiri only " \
          "if you need HTML support or the CANON_XML_BACKEND=nokogiri engine."
    private_constant :MSG

    # Nokogiri's C extension is not Ractor-safe: a worker Ractor that
    # reaches any Nokogiri lane dies inside the extension with
    # Ractor::UnsafeError (libxml2 keeps global state). Canon says so
    # here, at the seam every Nokogiri lane enters through, naming the
    # worker-safe engine (canon#369).
    WORKER_MSG = "cannot run outside the main Ractor: Nokogiri is " \
                 "Ractor-unsafe by construction. Worker Ractors run XML on " \
                 "the moxml/leptris lane — unset CANON_XML_BACKEND (or set " \
                 "CANON_XML_BACKEND=moxml) and keep Nokogiri lanes on the " \
                 "main Ractor."
    private_constant :WORKER_MSG

    class << self
      # True in the main Ractor, and on runtimes without Ractor.
      def main_ractor?
        !defined?(::Ractor) || ::Ractor.current == ::Ractor.main
      end

      # Raise Canon::RactorUnsafeEngineError unless this is the main
      # Ractor. +feature+ names the lane the caller was entering.
      def main_ractor_only!(feature)
        return if main_ractor?

        raise Canon::RactorUnsafeEngineError, "#{feature} #{WORKER_MSG}"
      end

      # Load nokogiri or raise a helpful Canon::Error naming the feature.
      #
      # Also the Ractor gate: every Nokogiri lane enters through here, so
      # a worker Ractor gets the actionable error instead of a
      # Ractor::UnsafeError raised from inside the extension.
      def require!(feature)
        main_ractor_only!(feature)
        require "nokogiri"
      rescue LoadError
        raise Canon::Error, "#{feature} #{MSG}"
      end

      # True when nokogiri can be loaded (never raises).
      def available?
        require "nokogiri"
        true
      rescue LoadError
        false
      end
    end
  end
end
