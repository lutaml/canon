# frozen_string_literal: true

module Canon
  # Selection of the XML engine.
  #
  # Two independent concerns, deliberately separated (MECE):
  # - XML engine — :nokogiri (raw) or :moxml (adapter-mediated). Drives DOM
  #   parsing and serialization of XML (see Canon::XmlParsing).
  # - HTML support — the dedicated HTML pipeline stays on Nokogiri
  #   (see Canon::Html::NokogiriSupport); the XML lane additionally
  #   accepts HTML-shaped content through moxml's Context#parse_html
  #   (engine HTML modes: leptris >= 1.9.80, nokogiri) — see
  #   XmlParsing.parse_with_html_fallback (leptris#1564).
  #
  # SSOT: moxml owns adapter preference (Moxml::Config prefers leptris
  # when installed; see XmlParsing.moxml_adapter_name). Both engines
  # follow the resolved adapter: SAX since leptris#625/#99 were fixed,
  # DOM since moxml#143's materialize_fields stream (zero-allocation
  # flat buffers) made the conversion competitive. Conformance parity
  # is complete (engine_parity_spec 12/12). CANON_XML_BACKEND forces
  # either engine; the CI performance gate is the standing referee.
  #
  # HTML stays on Nokogiri on CRuby (Canon::Html::NokogiriSupport) and the
  # pretty-printers keep the Nokogiri pipeline — pretty-printed bytes are
  # canon's product (moxml#129).
  module XmlBackend
    VALID_BACKENDS = %i[nokogiri moxml].freeze

    # The label both Ractor guards name the raw Nokogiri engine by (see
    # NokogiriLoader.main_ractor_only!).
    NOKOGIRI_ENGINE = "CANON_XML_BACKEND=nokogiri"
    private_constant :NOKOGIRI_ENGINE

    class << self
      # The active backend, resolved once per Ractor.
      #
      # The memo lives in the XML Context (Canon::Xml::Context), never in
      # a module ivar: Ruby forbids a worker Ractor from writing one, so
      # the first XML call in a worker raised Ractor::IsolationError
      # (canon#362). The resolved value is a Symbol — immutable data —
      # and every Ractor resolves it the same way (ENV is process-wide),
      # so engine selection stays Ractor-invariant.
      def active
        Canon::Xml::Context.local.xml_backend do
          backend = forced || detect
          # moxml may resolve the nokogiri ADAPTER (leptris absent) with
          # no CANON_XML_BACKEND set: that engine is Ractor-unsafe exactly
          # as the forced one is (canon#369).
          NokogiriLoader.main_ractor_only!(NOKOGIRI_ENGINE) if backend == :nokogiri
          backend
        end
      end

      def nokogiri?
        active == :nokogiri
      end

      def moxml?
        active == :moxml
      end

      # Clears this Ractor's memo so the backend is resolved again (specs
      # and ENV changes).
      def reset!
        Canon::Xml::Context.local.xml_backend = nil
      end

      private

      # Escape hatch and A/B test switch: CANON_XML_BACKEND=nokogiri|moxml.
      def forced
        value = ENV.fetch("CANON_XML_BACKEND", nil)
        return nil if value.nil? || value.empty?

        backend = value.to_sym
        unless VALID_BACKENDS.include?(backend)
          raise Canon::Error,
                "Invalid CANON_XML_BACKEND: #{value.inspect}. " \
                "Must be one of: #{VALID_BACKENDS.join(', ')}"
        end

        # The raw :nokogiri engine executes raw Nokogiri::XML calls —
        # with nokogiri optional, fail here (at selection) with the
        # actionable message rather than NameError at first parse.
        Canon::NokogiriLoader.require!(NOKOGIRI_ENGINE) if backend == :nokogiri

        backend
      end

      def detect
        # Both engines now run leptris: SAX since leptris#625/#99
        # (CI-gated), DOM since moxml#143's zero-allocation
        # materialize_fields stream made the conversion competitive.
        # The CI performance gate is the standing referee.
        XmlParsing.moxml_adapter_name == :nokogiri ? :nokogiri : :moxml
      end
    end
  end
end
