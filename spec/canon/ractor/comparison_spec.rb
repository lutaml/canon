# frozen_string_literal: true

require "spec_helper"
require "support/ractor_worker"

# Canon::Comparison's static tables (preset profiles, format defaults,
# comparator defaults) are GLOBAL READ-ONLY content, published deep-frozen
# so worker Ractors read them; the custom-profile registry is republished on
# every main-Ractor registration, and a worker's own registrations stay in
# that worker's bag (lutaml/canon#366, #375).
#
# The DSL block a profile is defined with is deliberately not exercised in a
# worker here: ProfileDefinition's generated methods are Proc-backed and
# Ruby refuses to call them off the main Ractor (lutaml/canon#365).
RSpec.describe "Canon::Comparison across Ractors" do
  include RactorWorkerSupport

  def resolve_comparison_lane
    <<~RUBY
      Canon::Comparison.constants.each { |name| Canon::Comparison.const_get(name) }
    RUBY
  end

  describe "the static tables" do
    it "resolves match options and presets in a worker" do
      out, status = run_worker_script(resolve_comparison_lane + <<~'RUBY')
        ractor = Ractor.new do
          resolved = Canon::Comparison::MatchOptions::Xml.resolve(format: :xml)
          preset = Canon::Comparison::MatchOptions::Json.get_profile_options(:strict)
          [resolved[:text_content], resolved[:format], preset[:key_order],
           Canon::Comparison::MatchOptions::Xml::MATCH_PROFILES.keys.size,
           Canon::Comparison::Dimensions::Registry.for(:json).names.size,
           Canon::Comparison::XmlComparator::DEFAULT_OPTS.frozen?]
        end
        got = worker_value(ractor)
        raise "resolve: #{got.inspect}" unless got[0] == :strict && got[1] == :xml
        raise "preset: #{got.inspect}" unless got[2] == :strict
        raise "tables unreadable: #{got.inspect}" unless got[3] == 6 && got[4] == 3 && got[5]
        puts "RACTOR_OK"
      RUBY
      expect_worker_ok(out, status)
    end
  end

  describe "custom profiles" do
    it "reads a profile the main Ractor registered" do
      out, status = run_worker_script(resolve_comparison_lane + <<~'RUBY')
        Canon::Comparison.define_profile(:from_main) do
          text_content :normalize
          comments :ignore
        end

        ractor = Ractor.new do
          [Canon::Comparison.load_profile(:from_main),
           Canon::Comparison.available_profiles.include?(:from_main)]
        end
        got = worker_value(ractor)
        raise "profile unreadable: #{got.inspect}" unless got[0] == { text_content: :normalize, comments: :ignore }
        raise "profile not listed" unless got[1]
        puts "RACTOR_OK"
      RUBY
      expect_worker_ok(out, status)
    end

    it "keeps a profile a worker registers to that worker" do
      out, status = run_worker_script(resolve_comparison_lane + <<~'RUBY')

        ractor = Ractor.new do
          Canon::Comparison.define_profile(:worker_only)
          [Canon::Comparison.load_profile(:worker_only),
           Canon::Comparison.available_profiles.include?(:worker_only)]
        end
        got = worker_value(ractor)
        raise "worker cannot use its own profile: #{got.inspect}" unless got == [{}, true]
        raise "worker profile reached the main Ractor" if Canon::Comparison.available_profiles.include?(:worker_only)
        puts "RACTOR_OK"
      RUBY
      expect_worker_ok(out, status)
    end
  end

  describe "equivalent?" do
    it "compares JSON and YAML documents in a worker" do
      out, status = run_worker_script(resolve_comparison_lane + <<~'RUBY')
        Canon::Config.instance
        Canon::Options::Registry
        # The parse engines register their classes lazily, which a worker on
        # Ruby 3.3 cannot reach: resolve them the way an application does,
        # by using each format once before spawning workers (differing
        # inputs, so the comparison actually parses).
        Canon::Comparison.equivalent?('{"a": 1}', '{"a": 2}', format: :json)
        Canon::Comparison.equivalent?("a: 1\n", "a: 2\n", format: :yaml)

        ractor = Ractor.new do
          same = Canon::Comparison.equivalent?('{"a": [1, 2]}', '{ "a": [1, 2] }', format: :json)
          differing = Canon::Comparison.equivalent?('{"a": 1}', '{"a": 2}', format: :json)
          verbose = Canon::Comparison.equivalent?('{"a": 1}', '{"a": 2}',
                                                  format: :json, verbose: true)
          yaml = Canon::Comparison.equivalent?("a: 1\n", "a: 1\n", format: :yaml)
          preset = Canon::Comparison.equivalent?('{"a": 1}', '{"a": 1}',
                                                 format: :json, profile: :spec_friendly)
          [same, differing, verbose.class.name, verbose.equivalent?, yaml, preset]
        end
        got = worker_value(ractor)
        raise "comparison: #{got.inspect}" unless got[0] == true && got[1] == false
        raise "verbose: #{got.inspect}" unless got[2] == "Canon::Comparison::ComparisonResult" && got[3] == false
        raise "yaml/preset: #{got.inspect}" unless got[4] == true && got[5] == true
        puts "RACTOR_OK"
      RUBY
      expect_worker_ok(out, status)
    end
  end

  describe "in the main Ractor" do
    it "republishes the registry on every registration" do
      Canon::Comparison.define_profile(:republished) do
        text_content :normalize
      end
      Canon::Comparison.define_profile(:republished_again) { comments :ignore }

      expect(Canon::Comparison.load_profile(:republished)).to eq(text_content: :normalize)
      expect(Canon::Comparison.load_profile(:republished_again)).to eq(comments: :ignore)
      expect(Canon::Comparison.available_profiles).to include(:republished, :republished_again)
    end

    it "returns a mutable copy of a registered profile" do
      Canon::Comparison.define_profile(:copyable) { comments :ignore }

      profile = Canon::Comparison.load_profile(:copyable)
      profile[:comments] = :strict

      expect(Canon::Comparison.load_profile(:copyable)).to eq(comments: :ignore)
    end
  end
end
