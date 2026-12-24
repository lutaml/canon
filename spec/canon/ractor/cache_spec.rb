# frozen_string_literal: true

require "spec_helper"
require "support/ractor_worker"

# Lint/UselessDefaultValueArgument reads Cache.fetch's second argument as a
# Hash#fetch default; here it is the cache key and the block computes the
# value (same exception as comparison/pipeline.rb).
# rubocop:disable Lint/UselessDefaultValueArgument

# Canon::Cache holds mutable values, so it is per-Ractor state: the main
# Ractor's store is the module ivar (shared by the threads running in it),
# a worker's store is that worker's own. The +Mutex+ constant and the
# module-ivar cache table it replaced were both unreadable from a non-main
# Ractor (lutaml/canon#367).
RSpec.describe "Canon::Cache across Ractors" do
  include RactorWorkerSupport

  describe "from a worker Ractor" do
    it "fetches, memoizes and returns the computed value" do
      out, status = run_worker_script(<<~'RUBY')
        ractor = Ractor.new do
          computed = Canon::Cache.fetch(:document_parse, "doc:1") { :computed }
          memoized = Canon::Cache.fetch(:document_parse, "doc:1") do
            raise "compute block ran twice"
          end
          [computed, memoized, Canon::Cache.stats]
        end
        got = worker_value(ractor)
        raise "fetch: #{got.inspect}" unless got[0] == :computed && got[1] == :computed
        raise "stats: #{got[2].inspect}" unless got[2] == { document_parse: 1 }
        puts "RACTOR_OK"
      RUBY
      expect_worker_ok(out, status)
    end

    it "clears its own entries" do
      out, status = run_worker_script(<<~'RUBY')
        ractor = Ractor.new do
          Canon::Cache.fetch(:document_parse, "doc:1") { 1 }
          Canon::Cache.fetch(:format_detect, "fmt:1") { 2 }
          Canon::Cache.clear_category(:document_parse)
          after_category = Canon::Cache.stats
          Canon::Cache.clear_all
          [after_category, Canon::Cache.stats]
        end
        got = worker_value(ractor)
        raise "clear_category: #{got[0].inspect}" unless got[0] == { document_parse: 0, format_detect: 1 }
        raise "clear_all: #{got[1].inspect}" unless got[1].empty?
        puts "RACTOR_OK"
      RUBY
      expect_worker_ok(out, status)
    end

    it "owns a store separate from the main Ractor's" do
      out, status = run_worker_script(<<~'RUBY')
        main = Canon::Cache.fetch(:document_parse, "shared") { :from_main }
        raise "main cache missing" unless main == :from_main

        ractor = Ractor.new do
          value = Canon::Cache.fetch(:document_parse, "shared") { :from_worker }
          Canon::Cache.clear_all
          value
        end
        got = worker_value(ractor)
        raise "worker read the main cache: #{got.inspect}" unless got == :from_worker

        after = Canon::Cache.fetch(:document_parse, "shared") { :recomputed }
        raise "main cache lost: #{after.inspect}" unless after == :from_main
        puts "RACTOR_OK"
      RUBY
      expect_worker_ok(out, status)
    end
  end

  describe "in the main Ractor" do
    around do |example|
      Canon::Cache.clear_all
      example.run
      Canon::Cache.clear_all
    end

    it "keeps one store for the threads sharing the Ractor" do
      Canon::Cache.fetch(:document_parse, "doc:1") { :from_main_thread }

      other_thread = Thread.new do
        Canon::Cache.fetch(:document_parse, "doc:1") { :from_other_thread }
      end.value

      expect(other_thread).to eq(:from_main_thread)
    end

    it "evicts the least recently used entry at the size limit" do
      limit = Canon::Cache::MAX_CACHE_SIZE
      (limit + 5).times { |i| Canon::Cache.fetch(:document_parse, "doc:#{i}") { i } }

      expect(Canon::Cache.stats).to eq(document_parse: limit)
    end

    it "answers stats as a snapshot, not the live table" do
      Canon::Cache.fetch(:document_parse, "doc:1") { :value }
      snapshot = Canon::Cache.stats
      snapshot[:document_parse] = 99

      expect(Canon::Cache.stats).to eq(document_parse: 1)
    end
  end
end

# rubocop:enable Lint/UselessDefaultValueArgument
