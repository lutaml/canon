# frozen_string_literal: true

require "spec_helper"
require "support/ractor_worker"

# The XML comparison pipeline and DiffFormatter in a worker Ractor
# (lutaml/canon#361):
#
# * Canon::Comparison::WhitespaceSensitivity memoized the resolved
#   element sets in a module ivar while a comparison ran — a worker hit
#   "can not set instance variables of classes/modules by non-main
#   Ractors" on the first text-node comparison. The cache is per-Ractor
#   Context now (the main Ractor keeps the module ivar, a worker its own
#   bag).
# * Canon::DiffFormatter::Theme's tables were shallow-frozen constants
#   whose nested hashes were not shareable — a worker rendering a report
#   hit "can not access non-shareable objects in constant ... THEMES".
#   The tables are GLOBAL READ-ONLY content now: deep-frozen and made
#   shareable at load, read by every Ractor.
RSpec.describe "XML comparison and DiffFormatter across Ractors" do
  include RactorWorkerSupport

  def resolve_comparison_lane
    <<~RUBY
      Canon::Comparison.constants.each { |name| Canon::Comparison.const_get(name) }
      Canon::Config.instance
      Canon::Options::Registry
      Canon::DiffFormatter
    RUBY
  end

  describe "Canon::Comparison.equivalent? on XML documents" do
    it "compares XML documents, verbosely too, and matches the main Ractor" do
      out, status = run_worker_script(resolve_comparison_lane + <<~'RUBY')
        left = "<root><a>1</a><b>2</b></root>"
        right = "<root><a>1</a><b>3</b></root>"

        # Warm before spawning: the engines' classes are resolved on the
        # main Ractor (Ruby 3.3 cannot autoload in a worker).
        main_equal = Canon::Comparison.equivalent?(left, right, format: :xml)
        main_verbose = Canon::Comparison.equivalent?(left, right,
                                                     format: :xml, verbose: true)
        main_same = Canon::Comparison.equivalent?(left, left, format: :xml)

        ractor = Ractor.new(left, right) do |x, y|
          differing = Canon::Comparison.equivalent?(x, y, format: :xml)
          verbose = Canon::Comparison.equivalent?(x, y, format: :xml,
                                                  verbose: true)
          [differing, verbose.equivalent?, verbose.differences.size,
           verbose.differences.map { |d| d.dimension.to_s }.sort,
           Canon::Comparison.equivalent?(x, x, format: :xml)]
        end
        got = worker_value(ractor)
        raise "xml comparison: #{got.inspect}" unless got[0] == main_equal
        raise "verbose: #{got.inspect}" unless got[1] == main_verbose.equivalent?
        raise "differences: #{got.inspect}" unless got[2] == main_verbose.differences.size
        raise "dimensions: #{got.inspect}" unless got[3] ==
          main_verbose.differences.map { |d| d.dimension.to_s }.sort
        raise "identical: #{got.inspect}" unless got[4] == main_same && got[4] == true
        puts "RACTOR_OK"
      RUBY
      expect_worker_ok(out, status)
    end
  end

  describe "Canon::DiffFormatter in a worker" do
    it "renders the same report as the main Ractor" do
      out, status = run_worker_script(resolve_comparison_lane + <<~'RUBY')
        left = "<?xml version=\"1.0\"?>\\n<root><a>1</a><b>2</b></root>"
        right = "<?xml version=\"1.0\"?>\\n<root><a>1</a><b>3</b></root>"
        result = Canon::Comparison.equivalent?(left, right, format: :xml,
                                               verbose: true)

        main_by_object = Canon::DiffFormatter.new(use_color: false)
          .format_comparison_result(result, left, right)
        main_by_line = Canon::DiffFormatter.new(use_color: false, mode: :by_line)
          .format_comparison_result(result, left, right)

        ractor = Ractor.new(left, right) do |x, y|
          res = Canon::Comparison.equivalent?(x, y, format: :xml, verbose: true)
          [Canon::DiffFormatter.new(use_color: false)
                                 .format_comparison_result(res, x, y),
           Canon::DiffFormatter.new(use_color: false, mode: :by_line)
                                 .format_comparison_result(res, x, y)]
        end
        got = worker_value(ractor)
        raise "by_object output differs" unless got[0] == main_by_object
        raise "by_line output differs" unless got[1] == main_by_line
        puts "RACTOR_OK"
      RUBY
      expect_worker_ok(out, status)
    end

    it "reads the theme tables in a worker and hands out a mutable copy" do
      out, status = run_worker_script(resolve_comparison_lane + <<~'RUBY')
        main_name = Canon::DiffFormatter::Theme[:dark][:name]

        ractor = Ractor.new do
          theme = Canon::DiffFormatter::Theme[:dark]
          theme[:name] = "changed in worker"
          Canon::DiffFormatter::Theme[:dark][:name]
        end
        got = worker_value(ractor)
        raise "theme name: #{got.inspect}" unless got == main_name
        puts "RACTOR_OK"
      RUBY
      expect_worker_ok(out, status)
    end
  end

  describe "the theme tables" do
    it "are shareable global read-only content" do
      expect(Ractor.shareable?(Canon::DiffFormatter::Theme::THEMES)).to be true
      expect(Canon::DiffFormatter::Theme::THEMES).to be_frozen
    end

    it "stays untouched by a mutated Theme[] copy" do
      copy = Canon::DiffFormatter::Theme[:dark]
      copy[:name] = "changed"
      expect(Canon::DiffFormatter::Theme[:dark][:name]).not_to eq("changed")
    end
  end
end
