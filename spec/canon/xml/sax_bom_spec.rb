# frozen_string_literal: true

require "spec_helper"

# A leading UTF-8 BOM is legal XML (XML 1.0 §2.2 / Annex F) and the DOM
# lane skips it, but the leptris SAX engine rejected it ("Expected '<'
# at top level") — and MoxmlDriver records the error via on_error
# instead of raising, so the builder silently returned an empty
# RootNode. Through the semantic lane that empty root became a nil
# tree and crashed TreeDiffIntegrator (canon#331, TBX fixtures).
RSpec.describe "SAX lane with a UTF-8 BOM" do
  let(:plain) { "<root><a>x</a></root>" }
  let(:bom) { "\xEF\xBB\xBF".b }

  describe Canon::Xml::Sax do
    it "strips a leading UTF-8 BOM" do
      expect(described_class.strip_bom(bom + plain)).to eq(plain)
    end

    it "strips from UTF-8-encoded strings as well as binary strings" do
      utf8 = "\uFEFF#{plain}"

      expect(described_class.strip_bom(utf8)).to eq(plain)
      expect(described_class.strip_bom(utf8).encoding).to eq(Encoding::UTF_8)
    end

    it "leaves BOM-less strings untouched" do
      expect(described_class.strip_bom(plain)).to equal(plain)
    end

    it "probes BOM-prefixed documents without a parse error" do
      probe = described_class.probe(bom + plain)

      expect(probe.saw_error?).to be(false)
      expect(probe.signature).to eq(described_class.probe(plain).signature)
    end
  end

  it "builds the full tree from BOM-prefixed documents" do
    tree = Canon::Xml::SaxBuilder.parse(bom + plain)

    expect(tree.children.size).to eq(1)
    expect(tree.children.first.name).to eq("root")
  end

  it "compares BOM-prefixed equivalent documents without a nil-tree crash" do
    result = Canon::Comparison.equivalent?(
      bom + plain, plain, format: :xml, diff_algorithm: :semantic,
                          verbose: true
    )

    expect(result.equivalent?).to be(true)
    expect(result.differences).to be_empty
  end

  it "compares a BOM-prefixed document with a document-level PI sibling" do
    doc = "#{bom}<?xml-model href=\"a.sch\" type=\"application/xml\"?><root><a/></root>"

    result = Canon::Comparison.equivalent?(
      doc, doc.dup, format: :xml, diff_algorithm: :semantic, verbose: true
    )

    expect(result.equivalent?).to be(true)
  end
end
