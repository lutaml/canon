# frozen_string_literal: true

require "spec_helper"
require "support/ractor"

# The XML lane's state taxonomy (canon#361, canon#362, canon#363):
#
# * GLOBAL READ-ONLY content is shared by every Ractor — frozen constants
#   and the construction kernel, Canon::Xml::TreeBuilder::DEFAULT, which is
#   frozen and holds no state at all.
# * MUTABLE per-Ractor state lives in Canon::Xml::Context: the Moxml engine
#   context, the resolved backend, and the two bounded construction caches
#   (interned strings, namespace-node arrays).
#
# canon#363 was a constant holding a mutable object: `TreeBuilder::DEFAULT`
# interned strings and memoized namespace-node arrays in instance variables,
# so a worker could not even read the constant ("can not access non-shareable
# objects in constant Canon::Xml::TreeBuilder::DEFAULT") and the caches had no
# lock across threads either. The caches moved into the Context; the
# constant is now genuinely immutable.
RSpec.describe "the XML lane's Ractor state" do
  before do
    skip RactorSpecSupport::UNSUPPORTED unless RactorSpecSupport.workers_supported?
  end

  describe Canon::Xml::Context do
    describe ".local" do
      it "is one Context for the calling Ractor" do
        main = described_class.local
        expect(described_class.local).to equal(main)

        # The class rides in as an argument: a worker block cannot see
        # `described_class` (an example method), and Ractor isolation
        # rejects captured outer variables.
        worker_ids = Array.new(3) do
          RactorSpecSupport.result(Ractor.new(described_class) { |klass| klass.local.object_id })
        end

        expect(worker_ids.uniq.size).to eq(3)
        expect(worker_ids).not_to include(main.object_id)
      end

      it "owns the Ractor's Moxml engine context" do
        context = described_class.local

        expect(context.moxml_context).to be_a(Moxml::Context)
        expect(context.moxml_context).to equal(context.moxml_context)
      end
    end

    describe "#intern" do
      # `+"p"` builds equal but DISTINCT strings, so identity is the
      # observable: interning two of them yields one frozen instance.
      it "returns one frozen instance per value" do
        context = described_class.new

        first = context.intern(+"p")
        expect(first).to eq("p")
        expect(first).to be_frozen
        expect(context.intern(+"p")).to equal(first)
      end

      it "passes nil through" do
        expect(described_class.new.intern(nil)).to be_nil
      end

      it "is bounded — a full cache is cleared, not grown without limit" do
        context = described_class.new
        first = context.intern(+"element-name")

        described_class::INTERN_LIMIT.times { |i| context.intern("filler-#{i}") }

        expect(context.intern(+"element-name")).not_to equal(first)
      end
    end

    describe "#namespace_nodes_for" do
      it "memoizes the array per scope object" do
        context = described_class.new
        scope = { "p" => "urn:p" }.freeze
        nodes = context.namespace_nodes_for(scope) { [:built] }

        expect(nodes).to eq([:built])
        expect(context.namespace_nodes_for(scope) { raise "block must not run twice" })
          .to equal(nodes)
      end

      it "keeps equal-content scopes distinct" do
        context = described_class.new
        left = context.namespace_nodes_for({ "p" => "urn:p" }.freeze) { [:left] }

        expect(context.namespace_nodes_for({ "p" => "urn:p" }.freeze) { [:right] })
          .not_to equal(left)
      end
    end
  end

  describe Canon::Xml::TreeBuilder do
    it "keeps DEFAULT frozen, stateless and shareable" do
      builder = described_class::DEFAULT

      # No mutable constant object: the instance carries no state, so
      # every Ractor reads the same shareable kernel (canon#363).
      expect(builder).to be_frozen
      expect(builder.instance_variables).to be_empty
      expect(Ractor.shareable?(builder)).to be(true)
    end

    it "interns into the calling Ractor's Context, never into the constant" do
      interned = RactorSpecSupport.result(
        Ractor.new { Canon::Xml::TreeBuilder::DEFAULT.intern("worker-name") },
      )

      expect(interned).to eq("worker-name")
      expect(interned).to be_frozen
      expect(Canon::Xml::TreeBuilder::DEFAULT.instance_variables).to be_empty
    end
  end
end
