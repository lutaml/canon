# frozen_string_literal: true

require "spec_helper"
require "support/ractor"

# Main-Ractor vs worker-Ractor canonical byte and digest parity
# (canon#364, canon#370).
#
# canon#364 was the lane-selection divergence: `C14n.native_canonicalize`
# wrapped the native leptris lane in `rescue StandardError`, so a Ractor
# error raised inside a worker (the module-ivar memos of canon#362/#363)
# was swallowed and the worker silently continued on the Ruby processor —
# while the main Ractor kept the native lane. The two lanes differ by
# design on document-level PIs, so one document produced different
# canonical bytes and digests per Ractor.
#
# Two pins: the native lane's rescue no longer swallows Ractor errors, and
# every Ractor selects the same lane, so bytes and digests agree.
RACTOR_PARITY_CORPUS = {
  "simple document" => %(<?xml version="1.0"?><root><a>1</a><b>2</b></root>),
  # Document-level PIs: the lanes differ here BY DESIGN (native emits
  # spec-correct document order, the Ruby processor root-first) — the
  # sharpest lane-selection probe in the corpus.
  "prolog and epilog PIs" =>
    %(<?xml version="1.0" encoding="UTF-8"?><?target data?><r a="1"><?inner d?></r><?after d2?>),
  "namespaces and prefixes" =>
    %(<root xmlns="urn:r" xmlns:p="urn:p"><p:child p:id="1"/></root>),
  "unsorted attributes" => %(<e z="1" a="2" m="3"/>),
  "comments" => %(<r><!-- c -->a<!-- d --></r>),
  "prolog and epilog comments" => %(<!-- before --><r/><!-- after -->),
}.freeze

RACTOR_PI_DOCUMENT = RACTOR_PARITY_CORPUS.fetch("prolog and epilog PIs")

RSpec.describe "main vs worker canonical bytes and digests" do
  before do
    skip RactorSpecSupport::UNSUPPORTED unless RactorSpecSupport.workers_supported?
    skip RactorSpecSupport::NOKOGIRI_BACKEND if Canon::XmlBackend.nokogiri?

    # The native-C14N probe memo is a class ivar on the main Ractor until
    # canon#371 moves it per Ractor — resolve it here so the workers below
    # exercise canon#362/#363/#364, not canon#371.
    Canon::Xml::C14n.canonicalize(RACTOR_PI_DOCUMENT)
  end

  def ruby_lane_bytes(document)
    previous = ENV.fetch("CANON_C14N_BACKEND", nil)
    ENV["CANON_C14N_BACKEND"] = "ruby"
    Canon::Xml::C14n.canonicalize(document)
  ensure
    ENV["CANON_C14N_BACKEND"] = previous
  end

  RACTOR_PARITY_CORPUS.each do |name, document|
    it "agrees on canonical bytes and digest for #{name}" do
      canonical = Canon::Xml::C14n.canonicalize(document)
      digest = Canon.digest(document)
      worker = Ractor.new(document) do |xml|
        [Canon::Xml::C14n.canonicalize(xml), Canon.digest(xml)]
      end

      expect(RactorSpecSupport.result(worker)).to eq([canonical, digest])
    end
  end

  describe "the forced Ruby lane" do
    around do |example|
      previous = ENV.fetch("CANON_C14N_BACKEND", nil)
      ENV["CANON_C14N_BACKEND"] = "ruby"
      example.run
    ensure
      ENV["CANON_C14N_BACKEND"] = previous
    end

    it "agrees between the main Ractor and a worker" do
      canonical = Canon::Xml::C14n.canonicalize(RACTOR_PI_DOCUMENT)
      worker = Ractor.new(RACTOR_PI_DOCUMENT) do |xml|
        Canon::Xml::C14n.canonicalize(xml)
      end

      expect(RactorSpecSupport.result(worker)).to eq(canonical)
    end
  end

  describe "lane selection is Ractor-invariant (canon#364)" do
    it "keeps a worker on the native lane instead of silently switching" do
      native = Canon::Xml::C14n.native_canonicalize(RACTOR_PI_DOCUMENT, false)
      ruby = ruby_lane_bytes(RACTOR_PI_DOCUMENT)

      # The corpus document makes the two lanes distinguishable.
      expect(native).not_to eq(ruby)

      worker = Ractor.new(RACTOR_PI_DOCUMENT) do |xml|
        [Canon::Xml::C14n.canonicalize(xml),
         Canon::Xml::C14n.native_canonicalize(xml, false)]
      end
      worker_canonical, worker_native = RactorSpecSupport.result(worker)

      # A worker that swallowed a Ractor error would have produced the
      # Ruby-lane bytes here.
      expect(worker_canonical).to eq(native)
      expect(worker_canonical).not_to eq(ruby)
      expect(worker_native).to eq(native)
    end
  end

  describe "the native lane's error handling" do
    it "propagates a Ractor error raised inside the lane" do
      allow(Canon::XmlParsing).to receive(:moxml_context)
        .and_raise(Ractor::IsolationError, "injected isolation error")

      expect { Canon::Xml::C14n.native_canonicalize(RACTOR_PI_DOCUMENT, false) }
        .to raise_error(Ractor::IsolationError, "injected isolation error")
    end

    it "still falls back to the Ruby processor for an ordinary failure" do
      allow(Canon::XmlParsing).to receive(:moxml_context)
        .and_raise(ArgumentError, "ordinary native-lane failure")

      expect(Canon::Xml::C14n.native_canonicalize(RACTOR_PI_DOCUMENT, false))
        .to be_nil
    end
  end
end
