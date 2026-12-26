# frozen_string_literal: true

# Shared helpers for the Ractor conformance specs (spec/canon/ractor/,
# canon#362, canon#363, canon#364, canon#369, canon#370).
#
# Two Ruby facts shape every spec in that directory:
#
# * A worker block may only touch shareable state, so RSpec subjects are
#   unavailable inside one: `let`, instance variables and the example
#   object itself are all unshareable. Documents are passed in as frozen
#   arguments, worker-side assertions are made inside the worker, and
#   results come back as values (`Ractor#value` copies what is not
#   shareable, so a worker may return an ordinary String).
# * `Ractor#value` is Ruby 4.0+. Ruby 3.x named the same operation
#   `Ractor#take` (removed in 4.0), so {result} speaks both.
module RactorSpecSupport
  # A worker Ractor could not load a feature before Ruby 3.4: touching a
  # not-yet-loaded constant raises `Ractor::UnsafeError: require by
  # autoload on non-main Ractor is not supported`. That is a Ruby
  # limitation rather than a canon defect, so the worker specs skip below
  # it instead of failing there.
  MINIMUM_RUBY = Gem::Version.new("3.4")

  # The skip reason used below MINIMUM_RUBY.
  UNSUPPORTED = "worker Ractors cannot autoload features on Ruby " \
                "#{RUBY_VERSION} " \
                "(#{MINIMUM_RUBY}+ required)".freeze

  # A worker Ractor that triggers garbage collection hangs the process on
  # Windows Ruby before 4.1: the Win32 Ractor scheduler barrier deadlocks
  # (Ruby Bug #21537, fixed by the Ractor scheduler rewrite first shipped
  # in Ruby 4.1.0). Skip every worker-Ractor example there.
  WINDOWS_MINIMUM_RUBY = Gem::Version.new("4.1")

  # The skip reason on Windows below WINDOWS_MINIMUM_RUBY.
  WINDOWS_HANG = "worker Ractor GC hangs on Windows before Ruby 4.1 " \
                 "(Ruby Bug #21537)"

  # Worker XML runs on the moxml/leptris lane; the Nokogiri engine is
  # main-Ractor-only by construction (canon#369), so the worker specs do
  # not apply while CANON_XML_BACKEND forces it.
  NOKOGIRI_BACKEND = "worker XML runs on the moxml/leptris lane " \
                     "(CANON_XML_BACKEND=nokogiri is main-Ractor-only)"

  class << self
    # True where worker Ractors can spawn and join on this interpreter.
    def workers_supported?
      defined?(::Ractor) && Gem::Version.new(RUBY_VERSION) >= MINIMUM_RUBY &&
        !windows_hang?
    end

    # True on Windows before Ruby 4.1 (Ruby Bug #21537).
    def windows_hang?
      Gem.win_platform? && Gem::Version.new(RUBY_VERSION) < WINDOWS_MINIMUM_RUBY
    end

    # The reason a worker-Ractor example must skip here, or nil.
    def skip_reason
      return WINDOWS_HANG if windows_hang?

      workers_supported? ? nil : UNSUPPORTED
    end

    # A worker's result — `Ractor#value` on Ruby 4.0+, `Ractor#take` on 3.x.
    def result(worker)
      worker.respond_to?(:value) ? worker.value : worker.take
    end
  end
end
