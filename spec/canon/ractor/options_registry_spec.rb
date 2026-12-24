# frozen_string_literal: true

require "spec_helper"
require "support/ractor_worker"

# The option table is GLOBAL READ-ONLY content: the main Ractor builds it
# once and publishes it deep-frozen, so every worker reads the same object;
# a worker that arrives first builds its own copy into its Ractor-local bag
# (lutaml/canon#375).
RSpec.describe "Canon::Options::Registry across Ractors" do
  include RactorWorkerSupport

  describe "from a worker Ractor" do
    it "reads the table the main Ractor published" do
      out, status = run_worker_script(<<~'RUBY')
        Canon::Options::Registry.all_options

        ractor = Ractor.new do
          table = Canon::Options::Registry.all_options
          [table.object_id, table.size, table.frozen?]
        end
        published_id, size, frozen = worker_value(ractor)
        raise "worker copied the table" unless published_id == Canon::Options::Registry.all_options.object_id
        raise "table not frozen" unless frozen
        raise "worker sees #{size} options, main #{Canon::Options::Registry.all_options.size}" unless size == Canon::Options::Registry.all_options.size
        puts "RACTOR_OK"
      RUBY
      expect_worker_ok(out, status)
    end

    it "builds its own copy when it arrives first" do
      out, status = run_worker_script(<<~'RUBY')
        Canon::Options::Registry # resolved by the main Ractor, table untouched

        ractor = Ractor.new { Canon::Options::Registry.all_options }
        worker_table = worker_value(ractor)
        raise "worker table not frozen" unless worker_table.frozen?
        raise "worker table: #{worker_table.map { |o| o[:name] }.inspect}" unless worker_table.any? { |o| o[:name] == :match_profile }
        raise "worker leaked its copy into the main Ractor" unless Canon::Options::Registry.all_options.object_id != worker_table.object_id
        raise "copies disagree" unless Canon::Options::Registry.all_options == worker_table
        puts "RACTOR_OK"
      RUBY
      expect_worker_ok(out, status)
    end

    it "answers the format-scoped queries" do
      out, status = run_worker_script(<<~'RUBY')
        Canon::Options::Registry

        ractor = Ractor.new do
          json = Canon::Options::Registry.options_for_format(:json).map { |o| o[:name] }
          [json,
           Canon::Options::Registry.default_for(:diff_mode, :html),
           Canon::Options::Registry.default_for(:diff_mode),
           Canon::Options::Registry.cli_flag_for(:context_lines)]
        end
        got = worker_value(ractor)
        raise "json options: #{got[0].inspect}" unless got[0].include?(:key_order) && !got[0].include?(:attribute_order)
        raise "html diff_mode default: #{got[1].inspect}" unless got[1] == :by_line
        raise "diff_mode default: #{got[2].inspect}" unless got[2] == :by_object
        raise "cli flag: #{got[3].inspect}" unless got[3] == "--context-lines"
        puts "RACTOR_OK"
      RUBY
      expect_worker_ok(out, status)
    end
  end

  describe "in the main Ractor" do
    it "derives the per-dimension options from the DimensionSets" do
      table = Canon::Options::Registry.all_options

      expect(table.map { |o| o[:name] }).to include(:namespace_prefix, :key_order,
                                                    :text_content, :match_profile)
      namespace = table.find { |o| o[:name] == :namespace_prefix }
      expect(namespace[:values]).to eq(%w[significant ignore])
      expect(namespace[:applies_to]).to eq(%i[xml html])
      expect(namespace[:format_defaults]).to eq(html: :significant, xml: :significant)
    end

    it "validates options against the formats a dimension applies to" do
      expect do
        Canon::Options::Registry.validate_options!({ attribute_order: :strict }, :json)
      end.to raise_error(Canon::Error, /Invalid options for json/)
    end
  end
end
