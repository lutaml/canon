# frozen_string_literal: true

require "spec_helper"
require "support/ractor_worker"

# The resolved YAML engine is per-Ractor Context: the main Ractor keeps the
# memo in the module ivar, a worker in its own bag — Ruby forbids a non-main
# Ractor from writing the ivar, so the first YAML call in a worker raised
# Ractor::IsolationError (lutaml/canon#375).
RSpec.describe "Canon::YamlBackend across Ractors" do
  include RactorWorkerSupport

  describe "from a worker Ractor" do
    it "adopts the engine the main Ractor resolved" do
      out, status = run_worker_script(<<~'RUBY')
        main_engine = Canon::YamlBackend.active

        ractor = Ractor.new { Canon::YamlBackend.active }
        got = worker_value(ractor)
        raise "worker resolved #{got.inspect}, main #{main_engine.inspect}" unless got == main_engine
        puts "RACTOR_OK"
      RUBY
      expect_worker_ok(out, status)
    end

    it "resolves the engine into its own bag when it arrives first" do
      out, status = run_worker_script(<<~'RUBY')
        ractor = Ractor.new { Canon::YamlBackend.active }
        got = worker_value(ractor)
        raise "not a backend: #{got.inspect}" unless Canon::YamlBackend::VALID_BACKENDS.include?(got)
        puts "RACTOR_OK"
      RUBY
      expect_worker_ok(out, status)
    end

    it "answers the engine predicates and formats YAML" do
      out, status = run_worker_script(<<~'RUBY')
        ractor = Ractor.new do
          [Canon::YamlBackend.yeptris?, Canon::YamlBackend.psych?,
           Canon::YamlBackend.active,
           Canon::YamlParsing.dump("a" => 1)]
        end
        got = worker_value(ractor)
        raise "predicates agree: #{got.inspect}" unless got[0] ^ got[1]
        raise "yeptris? disagrees with active: #{got.inspect}" unless got[0] == (got[2] == :yeptris)
        raise "dump: #{got[3].inspect}" unless got[3] == "---\na: 1\n"
        puts "RACTOR_OK"
      RUBY
      expect_worker_ok(out, status)
    end

    it "resolves the engine again after reset!" do
      out, status = run_worker_script(<<~'RUBY')
        ractor = Ractor.new do
          Canon::YamlBackend.active
          Canon::YamlBackend.reset!
          Canon::YamlBackend.active
        end
        got = worker_value(ractor)
        raise "not a backend after reset!: #{got.inspect}" unless Canon::YamlBackend::VALID_BACKENDS.include?(got)
        puts "RACTOR_OK"
      RUBY
      expect_worker_ok(out, status)
    end
  end

  describe "in the main Ractor" do
    around do |example|
      Canon::YamlBackend.reset!
      example.run
      Canon::YamlBackend.reset!
    end

    it "memoises one engine for the threads sharing the Ractor" do
      Canon::YamlBackend.active

      other_thread = Thread.new { Canon::YamlBackend.active }.value

      expect(other_thread).to eq(Canon::YamlBackend.active)
    end

    it "resolves the engine again after reset!" do
      engine = Canon::YamlBackend.active
      Canon::YamlBackend.reset!

      expect(Canon::YamlBackend.active).to eq(engine)
    end
  end
end
