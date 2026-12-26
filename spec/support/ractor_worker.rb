# frozen_string_literal: true

require "open3"
require "rbconfig"
require "support/ractor"

# Runs worker-Ractor examples in a child Ruby process: a process that has
# spawned a Ractor can disturb later examples, and Ruby < 3.4 has no
# Ractor#value (the pattern used by spec/ractor_safety_spec).
#
# @example
#   out, status = run_worker_script(<<~'RUBY')
#     ractor = Ractor.new { Canon::Cache.fetch(:document_parse, "k") { :ok } }
#     raise "fetch failed" unless worker_value(ractor) == :ok
#     puts "RACTOR_OK"
#   RUBY
#   expect(status.success?).to be(true), out
#   expect(out).to include("RACTOR_OK")
module RactorWorkerSupport
  # Marker a worker script prints once its assertions held.
  RACTOR_OK = "RACTOR_OK"

  # The child-process worker specs still run below MINIMUM_RUBY (their
  # preamble preloads in the child's main Ractor), but not on Windows
  # before 4.1, where a worker Ractor that triggers GC hangs (Ruby Bug
  # #21537).
  def self.included(base)
    base.before do
      skip RactorSpecSupport::WINDOWS_HANG if RactorSpecSupport.windows_hang?
    end
  end

  # Run +script+ — Ruby source with +canon+ already required and
  # {#worker_value} available — in a fresh Ruby process.
  #
  # @param script [String] Ruby source to run
  # @return [Array(String, Process::Status)] output and exit status
  def run_worker_script(script)
    Open3.capture2e(RbConfig.ruby, "-I", File.expand_path("../../lib", __dir__),
                    "-e", worker_preamble + script)
  end

  # Assert that a worker script reached {RACTOR_OK}.
  #
  # @param output [String] combined output of the child process
  # @param status [Process::Status] exit status
  def expect_worker_ok(output, status)
    expect(status.success?).to be(true), output
    expect(output).to include(RACTOR_OK)
  end

  private

  # Child-process preamble: loads canon and provides the Ractor read
  # helper, so examples only contain their own scenario.
  #
  # Ruby < 3.4 cannot autoload in a worker, so the classes these scripts
  # use are resolved in the child's main Ractor first — the contract an
  # application on 3.3 follows before spawning workers.
  def worker_preamble
    <<~RUBY
      require "timeout"
      require "canon"
      Canon::Cache
      Canon::Diff.constants.each { |name| Canon::Diff.const_get(name) }

      def worker_value(ractor)
        Timeout.timeout(120) do
          defined?(::Ractor::Port) ? ractor.value : ractor.take
        end
      end

    RUBY
  end
end
