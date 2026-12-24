# frozen_string_literal: true

require "spec_helper"
require "support/ractor"

# The XML lane inside worker Ractors (canon#362, canon#363, canon#370).
#
# Before the Context enclosure the lane kept its mutable state in two
# places a worker Ractor cannot touch: `Canon::XmlParsing` memoized its
# Moxml engine context in a module ivar (cold worker: "can not set
# instance variables of classes/modules by non-main Ractors"; warm worker:
# "can not get unshareable values from instance variables ...") and
# `Canon::Xml::TreeBuilder::DEFAULT` was a constant holding two mutable
# caches ("can not access non-shareable objects in constant"). Every XML
# entry point — C14n, ExclusiveC14n, parse, digest, both tree feeds — died
# in a worker.
#
# The lane's mutable state now lives in Canon::Xml::Context, one per
# Ractor, so a worker is self-sufficient: nothing it needs is a memo some
# other Ractor wrote. Note what "cold" means here: a worker's Context is
# ALWAYS empty when the Ractor starts (canon#362/#363 is exactly the
# absence of cross-Ractor memos), so the cold examples below are the
# worker's first canon call and the warm examples add a main Ractor and an
# earlier worker that already ran the lane.
RACTOR_LANE_DOCUMENT = <<~XML
  <?xml version="1.0" encoding="UTF-8"?>
  <?xml-stylesheet type="text/xsl" href="sheet.xsl"?>
  <root xmlns="urn:r" xmlns:p="urn:p">
    <p:child p:id="1">text &amp; tail</p:child>
    <!-- a comment -->
    <empty a="1" b="2"/>
  </root>
XML

RSpec.describe "the XML lane in worker Ractors" do
  before do
    skip RactorSpecSupport::UNSUPPORTED unless RactorSpecSupport.workers_supported?
    skip RactorSpecSupport::NOKOGIRI_BACKEND if Canon::XmlBackend.nokogiri?

    # The native-C14N capability probe is memoized in a class ivar on the
    # main Ractor; canon#371 moves that memo per Ractor. A worker that
    # arrives before the main Ractor has resolved it is canon#371's case,
    # so each example runs the lane on the main Ractor first. What stays
    # cold is the WORKER's own Context — built from nothing, which is the
    # canon#362/canon#363 condition.
    Canon::Xml::C14n.canonicalize(RACTOR_LANE_DOCUMENT)
  end

  describe "a cold worker (its first canon call)" do
    it "canonicalizes with C14N 1.1" do
      worker = Ractor.new(RACTOR_LANE_DOCUMENT) do |xml|
        Canon::Xml::C14n.canonicalize(xml)
      end

      expect(RactorSpecSupport.result(worker))
        .to eq(Canon::Xml::C14n.canonicalize(RACTOR_LANE_DOCUMENT))
    end

    it "canonicalizes with exclusive C14N" do
      worker = Ractor.new(RACTOR_LANE_DOCUMENT) do |xml|
        Canon::Xml::ExclusiveC14n.canonicalize(xml)
      end

      expect(RactorSpecSupport.result(worker))
        .to eq(Canon::Xml::ExclusiveC14n.canonicalize(RACTOR_LANE_DOCUMENT))
    end

    it "parses a document" do
      worker = Ractor.new(RACTOR_LANE_DOCUMENT) do |xml|
        Canon::XmlParsing.parse(xml).root.name
      end

      expect(RactorSpecSupport.result(worker)).to eq("root")
    end

    it "builds canon trees through both feeds" do
      worker = Ractor.new(RACTOR_LANE_DOCUMENT) do |xml|
        [Canon::Xml::SaxBuilder.parse(xml).children.length,
         Canon::Xml::DataModel.from_xml(xml).children.length,
         Canon::Xml::DataModel.from_xml(xml).children.first.name]
      end

      # Document-level PI + the root element on both feeds.
      expect(RactorSpecSupport.result(worker)).to eq([2, 2, "root"])
    end

    it "digests a document" do
      worker = Ractor.new(RACTOR_LANE_DOCUMENT) { |xml| Canon.digest(xml) }

      expect(RactorSpecSupport.result(worker)).to eq(Canon.digest(RACTOR_LANE_DOCUMENT))
    end

    it "resolves the active XML engine" do
      worker = Ractor.new { Canon::XmlBackend.active }

      expect(RactorSpecSupport.result(worker)).to eq(Canon::XmlBackend.active)
    end
  end

  describe "a warm worker (the main Ractor already ran the lane)" do
    it "canonicalizes and digests identically to the main Ractor" do
      # The case that used to raise "can not get unshareable values from
      # instance variables": the main Ractor holds a live engine context.
      canonical = Canon::Xml::C14n.canonicalize(RACTOR_LANE_DOCUMENT)
      digest = Canon.digest(RACTOR_LANE_DOCUMENT)
      worker = Ractor.new(RACTOR_LANE_DOCUMENT) do |xml|
        [Canon::Xml::C14n.canonicalize(xml), Canon.digest(xml)]
      end

      expect(RactorSpecSupport.result(worker)).to eq([canonical, digest])
    end

    it "is self-sufficient after another worker warmed the lane" do
      first = Ractor.new(RACTOR_LANE_DOCUMENT) { |xml| Canon.digest(xml) }
      second = Ractor.new(RACTOR_LANE_DOCUMENT) { |xml| Canon.digest(xml) }

      expect(RactorSpecSupport.result(second)).to eq(RactorSpecSupport.result(first))
    end
  end

  describe "three workers" do
    it "canonicalize concurrently and agree with the main Ractor" do
      canonical = Canon::Xml::C14n.canonicalize(RACTOR_LANE_DOCUMENT)
      digest = Canon.digest(RACTOR_LANE_DOCUMENT)
      workers = Array.new(3) do
        Ractor.new(RACTOR_LANE_DOCUMENT) do |xml|
          [Canon::Xml::C14n.canonicalize(xml),
           Canon::Xml::ExclusiveC14n.canonicalize(xml),
           Canon.digest(xml)]
        end
      end

      results = workers.map { |worker| RactorSpecSupport.result(worker) }

      expect(results.uniq.size).to eq(1)
      expect(results.first).to eq(
        [canonical,
         Canon::Xml::ExclusiveC14n.canonicalize(RACTOR_LANE_DOCUMENT),
         digest],
      )
    end
  end
end
