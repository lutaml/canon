# frozen_string_literal: true

require "spec_helper"
require "support/ractor_worker"

# The opener memo DiffNodeEnricher used to keep in the +OPENER_CACHE+
# constant was written while a diff ran, which made the constant
# unshareable and the enrichment un-runnable from a non-main Ractor
# (lutaml/canon#368). The memo now belongs to the enricher instance, so a
# diff carries its own state and every Ractor can enrich.
RSpec.describe "Canon::Diff::DiffNodeEnricher across Ractors" do
  include RactorWorkerSupport

  # Identical siblings: the anchor for +item[2]+ is the third occurrence,
  # which the opener-offset walk (not a first-occurrence search) finds.
  let(:text1) { "<root><item>aaa</item><item>aaa</item><item>aaa</item></root>" }
  let(:removed_item) { "<item>aaa</item>" }

  def build_removed_item_node(path, serialized)
    Canon::Diff::DiffNode.new(
      node1: nil, node2: nil, dimension: :element_structure,
      path: path, serialized_before: serialized, serialized_after: nil
    )
  end

  def enrichment_of(text1, path, serialized)
    node = build_removed_item_node(path, serialized)
    Canon::Diff::DiffNodeEnricher.build([node], text1, "<root/>")
    node.char_ranges.map { |range| [range.line_number, range.start_col, range.end_col, range.side] }
  end

  describe "from a worker Ractor" do
    it "anchors an identical sibling by its path index" do
      out, status = run_worker_script(<<~'RUBY')
        text1 = "<root><item>aaa</item><item>aaa</item><item>aaa</item></root>"
        ractor = Ractor.new(text1) do |text|
          node = Canon::Diff::DiffNode.new(
            node1: nil, node2: nil, dimension: :element_structure,
            path: "/root[0]/item[2]",
            serialized_before: "<item>aaa</item>", serialized_after: nil,
          )
          Canon::Diff::DiffNodeEnricher.build([node], text, "<root/>")
          node.char_ranges.map { |r| [r.line_number, r.start_col, r.end_col, r.side] }
        end
        got = worker_value(ractor)
        raise "ranges: #{got.inspect}" unless got == [[0, 38, 54, :old]]
        puts "RACTOR_OK"
      RUBY
      expect_worker_ok(out, status)
    end

    it "enriches two diffs in one worker without sharing the memo" do
      out, status = run_worker_script(<<~'RUBY')
        ractor = Ractor.new do
          enrich = lambda do |text, path, serialized|
            node = Canon::Diff::DiffNode.new(
              node1: nil, node2: nil, dimension: :element_structure,
              path: path, serialized_before: serialized, serialized_after: nil,
            )
            Canon::Diff::DiffNodeEnricher.build([node], text, "<root/>")
            node.char_ranges.map { |r| [r.start_col, r.end_col] }
          end

          first = enrich.call(
            "<root><item>aaa</item><item>aaa</item><item>aaa</item></root>",
            "/root[0]/item[2]", "<item>aaa</item>",
          )
          # A different element name and a different document: the second
          # diff must compute its own opener, not reuse the first's.
          second = enrich.call(
            "<root><para>bb</para><para>bb</para></root>",
            "/root[0]/para[1]", "<para>bb</para>",
          )
          [first, second]
        end
        got = worker_value(ractor)
        raise "first: #{got[0].inspect}" unless got[0] == [[38, 54]]
        raise "second: #{got[1].inspect}" unless got[1] == [[21, 36]]
        puts "RACTOR_OK"
      RUBY
      expect_worker_ok(out, status)
    end
  end

  describe "parity with the main Ractor" do
    it "produces the same char ranges in either Ractor" do
      expect(enrichment_of(text1, "/root[0]/item[2]", removed_item))
        .to eq([[0, 38, 54, :old]])
    end

    it "still anchors the first sibling when the path index is 0" do
      expect(enrichment_of(text1, "/root[0]/item[0]", removed_item))
        .to eq([[0, 6, 22, :old]])
    end
  end
end
