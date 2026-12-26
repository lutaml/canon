# frozen_string_literal: true

require_relative "spec_helper"
require "open3"
require "rbconfig"
require "support/ractor"

# Canon's process-level state follows the two-tier Context law: the
# character-map tables are global read-only content (built on the main
# Ractor, published deep-frozen), the Rebaseliner's and the native C14N
# probe's memos are per Ractor. Each example runs in a child Ruby process:
# a process that spawned a Ractor can disturb later examples, and Ruby <
# 3.4 has no Ractor#value.
RSpec.describe "Canon from a non-main Ractor" do
  before do
    skip RactorSpecSupport::WINDOWS_HANG if RactorSpecSupport.windows_hang?
  end

  def run_script(body)
    script = <<~RUBY
      require "timeout"
      require "canon"
      #{body}
    RUBY
    lib = File.expand_path("../lib", __dir__)
    Open3.capture2e(RbConfig.ruby, "-I", lib, "-e", script)
  end

  it "reads the character-map tables published by the main Ractor" do
    out, status = run_script(<<~'RUBY')
      expected = Canon::DiffFormatter.character_map_data
      raise "main tables not built" if expected.empty?

      ractor = Ractor.new(expected) do |published|
        begin
          config = Canon::Config.instance
          [:ok, Canon::DiffFormatter.character_map_data.equal?(published),
           Canon::DiffFormatter::CHARACTER_METADATA.frozen?,
           config.equal?(Canon::Config.instance),
           Canon::Config::DiffConfig.config_keys.frozen?,
           Canon::Config::DiffConfig.new.context_lines]
        rescue Exception => e
          [:err, e.class.name, e.message]
        end
      end
      got = Timeout.timeout(60) do
        defined?(Ractor::Port) ? ractor.value : ractor.take
      end
      raise got.inspect unless got[0] == :ok
      raise "tables not shared" unless got[1]
      raise "metadata not frozen" unless got[2]
      raise "config not per Ractor" unless got[3] && !got[3].equal?(Canon::Config.instance)
      raise "config_keys not frozen" unless got[4]
      raise "getter: #{got[5].inspect}" unless got[5] == 3
      puts "RACTOR_OK"
    RUBY
    expect(status.success?).to be(true), out
    expect(out).to include("RACTOR_OK")
  end

  it "keeps the Rebaseliner's memos per Ractor" do
    out, status = run_script(<<~'RUBY')
      require "canon/rebaseliner"
      Canon::Rebaseliner.record_shift("spec/a.rb", 10, 2)
      main_shifts = Canon::Rebaseliner.line_shifts

      ractor = Ractor.new do
        begin
          Canon::Rebaseliner.record_shift("spec/b.rb", 5, 1)
          shifted = Canon::Rebaseliner.shifted_line("spec/b.rb", 6)
          Canon::Rebaseliner.reset!
          [:ok, shifted, Canon::Rebaseliner.line_shifts, !Canon::Rebaseliner.enabled?.nil?]
        rescue Exception => e
          [:err, e.class.name, e.message]
        end
      end
      got = Timeout.timeout(60) do
        defined?(Ractor::Port) ? ractor.value : ractor.take
      end
      raise got.inspect unless got[0] == :ok
      raise "worker shift #{got[1].inspect}" unless got[1] == 7
      raise "worker reset" unless got[2].empty?
      raise "enabled" unless got[3]
      raise "main shifts changed" unless Canon::Rebaseliner.line_shifts.equal?(main_shifts)
      puts "RACTOR_OK"
    RUBY
    expect(status.success?).to be(true), out
    expect(out).to include("RACTOR_OK")
  end

  it "probes the native C14N per Ractor" do
    out, status = run_script(<<~'RUBY')
      expected = Canon::Xml::C14n.native_c14n_available?

      ractor = Ractor.new do
        begin
          [:ok, Canon::Xml::C14n.native_c14n_available?]
        rescue Exception => e
          [:err, e.class.name, e.message]
        end
      end
      got = Timeout.timeout(60) do
        defined?(Ractor::Port) ? ractor.value : ractor.take
      end
      raise got.inspect unless got[0] == :ok
      raise "probe differs: #{got[1].inspect} vs #{expected.inspect}" unless got[1] == expected
      puts "RACTOR_OK"
    RUBY
    expect(status.success?).to be(true), out
    expect(out).to include("RACTOR_OK")
  end
end
