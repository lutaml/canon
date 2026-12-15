# frozen_string_literal: true

module Canon
  module Xml
    # SAX engine selection and driving for the data-model builder.
    #
    # The builder (SaxBuilder) owns tree construction and speaks a single
    # engine-neutral event protocol (Nokogiri-shaped: qname + attribute
    # pairs with xmlns entries inline). Each driver adapts one engine's SAX
    # API to that protocol. OCP: a new engine is a new driver plus one line
    # here; the builder never changes.
    #
    # Engine choice follows the resolved adapter — independent of the
    # DOM engine default: leptris SAX (corruption leptris#625 and the
    # missing xmlns reporting leptris-ruby#99 both fixed) builds canon
    # trees at parity with or faster than Nokogiri SAX, CI-gated. The
    # DOM engine default stays Nokogiri until the record conversion
    # passes the same gate (see XmlBackend). With leptris absent the
    # driver calls Nokogiri directly.
    module Sax
      autoload :NokogiriDriver, "canon/xml/sax/nokogiri_driver"
      autoload :MoxmlDriver, "canon/xml/sax/moxml_driver"
      autoload :Probe, "canon/xml/sax/probe"

      class << self
        # A leading UTF-8 BOM is legal (XML 1.0 §2.2 / Annex F) and the
        # DOM lane skips it, but the leptris SAX engine rejects it
        # ("Expected '<' at top level"). The driver records the error
        # instead of raising, so the builder would silently yield an
        # empty tree — the nil-tree crash of canon#331 (TBX fixtures
        # start with a BOM).
        UTF8_BOM = "\xEF\xBB\xBF".b.freeze

        def strip_bom(xml_string)
          return xml_string unless xml_string.is_a?(String) &&
            xml_string.encoding.ascii_compatible? &&
            xml_string.byteslice(0, 3).b == UTF8_BOM

          xml_string.byteslice(3..).force_encoding(xml_string.encoding)
        end

        # Drive `builder` with the runtime's SAX engine.
        def parse(xml_string, builder)
          xml_string = strip_bom(xml_string)
          if RUBY_ENGINE == "opal" || Canon::XmlParsing.moxml_adapter_name != :nokogiri
            MoxmlDriver.new(builder).parse(xml_string)
          else
            NokogiriDriver.new(builder).parse(xml_string)
          end
          nil
        end

        # Tree-free scan through the runtime's SAX engine: answers
        # recover errors and an attribute-name-order signature for
        # `xml_string` without building anything.
        def probe(xml_string)
          probe = Probe.new
          xml_string = strip_bom(xml_string)
          if RUBY_ENGINE == "opal" || Canon::XmlParsing.moxml_adapter_name != :nokogiri
            MoxmlDriver.new(probe).parse(xml_string)
          else
            NokogiriDriver.new(probe).parse(xml_string)
          end
          probe
        end
      end
    end
  end
end
