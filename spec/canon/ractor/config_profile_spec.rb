# frozen_string_literal: true

require "spec_helper"
require "support/ractor_worker"

# Profile files are GLOBAL READ-ONLY content: the main Ractor caches what it
# loaded and republishes the whole cache deep-frozen on every new entry, so
# worker Ractors read the profiles it already resolved; a worker that arrives
# first loads into its own bag — Ruby forbids a non-main Ractor from writing
# the module ivar the old `@cache ||= {}` wrote (lutaml/canon#366).
RSpec.describe "Canon::Config profiles across Ractors" do
  include RactorWorkerSupport

  # The Config resolver path a worker reaches, resolved by the child's main
  # Ractor (Ruby < 3.4 cannot autoload in a worker).
  def resolve_config_helpers
    <<~RUBY
      Canon::Config::ProfileLoader
      [Canon::Config::ConfigDSL, Canon::Config::EnvProvider, Canon::Config::EnvSchema,
       Canon::Config::OverrideResolver, Canon::Config::TypeConverter, Canon::ColorDetector]
      Canon::Config.instance
    RUBY
  end

  around do |example|
    example.run
    Canon::Config::ProfileLoader.reset_cache!
  end

  describe "from a worker Ractor" do
    it "reads the profiles the main Ractor already loaded" do
      out, status = run_worker_script(resolve_config_helpers + <<~'RUBY')
        main_profile = Canon::Config::ProfileLoader.load(:metanorma)

        ractor = Ractor.new { Canon::Config::ProfileLoader.load(:metanorma) }
        worker_profile = worker_value(ractor)
        raise "worker rebuilt the published profile" unless worker_profile.object_id == main_profile.object_id
        raise "profile content: #{worker_profile.inspect}" unless worker_profile == main_profile
        puts "RACTOR_OK"
      RUBY
      expect_worker_ok(out, status)
    end

    it "loads a profile the main Ractor never touched into its own bag" do
      out, status = run_worker_script(resolve_config_helpers + <<~'RUBY')

        ractor = Ractor.new { Canon::Config::ProfileLoader.load(:metanorma_debug) }
        worker_profile = worker_value(ractor)
        raise "worker profile: #{worker_profile.inspect}" unless worker_profile.key?("formats")
        main_profile = Canon::Config::ProfileLoader.load(:metanorma_debug)
        raise "worker cached into the main Ractor" unless main_profile.object_id != worker_profile.object_id
        raise "copies disagree" unless main_profile == worker_profile
        puts "RACTOR_OK"
      RUBY
      expect_worker_ok(out, status)
    end

    it "applies a profile to its own Config and lists the built-in profiles" do
      out, status = run_worker_script(resolve_config_helpers + <<~'RUBY')

        ractor = Ractor.new do
          config = Canon::Config.instance
          config.profile = :metanorma
          [config.profile,
           Canon::Config::ProfileLoader.available_profiles,
           Canon::Config.instance.equal?(config)]
        end
        got = worker_value(ractor)
        raise "profile not applied: #{got[0].inspect}" unless got[0] == :metanorma
        raise "built-in profiles: #{got[1].inspect}" unless got[1] == %i[metanorma metanorma_debug]
        raise "worker Config is not per Ractor" unless got[2]
        raise "main Config affected" unless Canon::Config.instance.profile.nil?
        puts "RACTOR_OK"
      RUBY
      expect_worker_ok(out, status)
    end

    it "clears only its own cache on reset_cache!" do
      out, status = run_worker_script(resolve_config_helpers + <<~'RUBY')
        main_profile = Canon::Config::ProfileLoader.load(:metanorma)

        ractor = Ractor.new do
          first = Canon::Config::ProfileLoader.load(:metanorma_debug)
          Canon::Config::ProfileLoader.reset_cache!
          [first, Canon::Config::ProfileLoader.load(:metanorma_debug)]
        end
        got = worker_value(ractor)
        raise "worker cache lost: #{got.inspect}" unless got[0] == got[1]
        raise "worker reset cleared the main cache" unless Canon::Config::ProfileLoader.load(:metanorma).object_id == main_profile.object_id
        puts "RACTOR_OK"
      RUBY
      expect_worker_ok(out, status)
    end
  end

  describe "in the main Ractor" do
    it "caches one copy per profile for the threads sharing the Ractor" do
      profile = Canon::Config::ProfileLoader.load(:metanorma)

      other_thread = Thread.new { Canon::Config::ProfileLoader.load(:metanorma) }.value

      expect(other_thread).to equal(profile)
    end

    it "serves frozen profile data" do
      profile = Canon::Config::ProfileLoader.load(:metanorma)

      expect(profile).to be_frozen
      expect(profile.values).to all(be_frozen)
    end

    it "loads again after reset_cache!" do
      profile = Canon::Config::ProfileLoader.load(:metanorma)
      Canon::Config::ProfileLoader.reset_cache!

      expect(Canon::Config::ProfileLoader.load(:metanorma)).not_to equal(profile)
    end
  end
end
