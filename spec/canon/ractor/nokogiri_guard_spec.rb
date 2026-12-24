# frozen_string_literal: true

require "spec_helper"
require "support/ractor"

# The Nokogiri engine and the Nokogiri-based HTML lane are Ractor-unsafe by
# construction (canon#369): Nokogiri's C extension keeps libxml2 global
# state, so a worker Ractor that reaches it dies inside the extension with
# `Ractor::UnsafeError: ractor unsafe method called from not main ractor`.
#
# canon turns that into an actionable Canon::RactorUnsafeEngineError at the
# seams a worker can reach:
#
# * Canon::XmlBackend.active — the active ENGINE is Ractor-unsafe (forced
#   with CANON_XML_BACKEND=nokogiri, or detected when moxml resolves the
#   nokogiri adapter because leptris is absent);
# * Canon::NokogiriLoader.require! — the seam every residual Nokogiri lane
#   enters through (the raw engine, the HTML fallback lane, display modes).
#
# Worker XML runs on the moxml/leptris lane, which is Ractor-safe.
RACTOR_GUARD_DOCUMENT = %(<root><a>1</a></root>)

RSpec.describe "the Nokogiri Ractor guard" do
  before do
    skip RactorSpecSupport::UNSUPPORTED unless RactorSpecSupport.workers_supported?
  end

  describe "with CANON_XML_BACKEND=nokogiri" do
    around do |example|
      previous = ENV.fetch("CANON_XML_BACKEND", nil)
      ENV["CANON_XML_BACKEND"] = "nokogiri"
      Canon::XmlBackend.reset!
      example.run
    ensure
      ENV["CANON_XML_BACKEND"] = previous
      Canon::XmlBackend.reset!
    end

    it "raises Canon::RactorUnsafeEngineError in a worker, not Ractor::UnsafeError" do
      worker = Ractor.new(RACTOR_GUARD_DOCUMENT) do |xml|
        Canon::Xml::C14n.canonicalize(xml)
        "no error"
      rescue StandardError => e
        "#{e.class}: #{e.message}"
      end

      result = RactorSpecSupport.result(worker)

      expect(result).to start_with("Canon::RactorUnsafeEngineError:")
      expect(result).to include("CANON_XML_BACKEND=nokogiri")
      expect(result).to include("moxml/leptris")
      expect(result).not_to include("Ractor::UnsafeError")
    end

    it "raises the clear error on every XML entry point in a worker" do
      worker = Ractor.new do
        entry_points = {
          parse: -> { Canon::XmlParsing.parse("<r/>") },
          model: -> { Canon::Xml::DataModel.from_xml("<r/>") },
          exclusive: -> { Canon::Xml::ExclusiveC14n.canonicalize("<r/>") },
          digest: -> { Canon.digest("<r/>") },
        }
        entry_points.map do |name, call|
          call.call
          "#{name}: no error"
        rescue StandardError => e
          "#{name}: #{e.class}"
        end
      end

      expect(RactorSpecSupport.result(worker)).to eq(
        %w[parse model exclusive digest].map { |name| "#{name}: Canon::RactorUnsafeEngineError" },
      )
    end

    it "still runs the Nokogiri engine on the main Ractor" do
      skip "nokogiri not installed" unless Canon::NokogiriLoader.available?

      expect(Canon::XmlBackend.active).to eq(:nokogiri)
      expect(Canon::Xml::C14n.canonicalize(RACTOR_GUARD_DOCUMENT)).to eq("<root><a>1</a></root>")
    end
  end

  describe "the Nokogiri seam itself (Canon::NokogiriLoader)" do
    it "refuses require! in a worker and names the worker-safe lane" do
      worker = Ractor.new do
        Canon::NokogiriLoader.require!("the HTML fallback lane")
        "no error"
      rescue StandardError => e
        "#{e.class}: #{e.message}"
      end

      result = RactorSpecSupport.result(worker)

      expect(result).to start_with("Canon::RactorUnsafeEngineError:")
      expect(result).to include("the HTML fallback lane")
      expect(result).to include("moxml/leptris")
    end

    it "answers main_ractor? for the calling Ractor" do
      expect(Canon::NokogiriLoader.main_ractor?).to be(true)
      expect(RactorSpecSupport.result(Ractor.new { Canon::NokogiriLoader.main_ractor? })).to be(false)
    end
  end
end
