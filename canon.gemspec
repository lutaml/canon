# frozen_string_literal: true

require_relative "lib/canon/version"

Gem::Specification.new do |spec|
  spec.name = "canon"
  spec.version = Canon::VERSION
  spec.authors = ["Ribose Inc."]
  spec.email = ["open.source@ribose.com"]

  spec.summary       = "Canonicalization, formatting and comparison library for serialization formats (XML, HTML, JSON, YAML)"
  spec.description   = "Canon provides canonicalization and pretty-printing for various serialization
formats (XML, HTML, JSON, YAML), producing standardized forms suitable for
comparison, testing, digital signatures, and human-readable output."
  spec.homepage      = "https://github.com/moxml/canon"
  spec.license       = "BSD-2-Clause"

  gemspec = File.basename(__FILE__)
  spec.files = IO.popen(%w[git ls-files -z], chdir: __dir__,
                                             err: IO::NULL) do |ls|
    ls.readlines("\x0", chomp: true).reject do |f|
      (f == gemspec) ||
        f.start_with?(*%w[bin/ test/ spec/ features/ .git .github
                          Gemfile])
    end
  end
  spec.bindir = "exe"
  spec.executables = spec.files.grep(%r{\Aexe/}) { |f| File.basename(f) }
  spec.require_paths = ["lib"]
  spec.required_ruby_version = ">= 2.7.0"

  spec.add_dependency "diff-lcs"
  # JSON runs on the yeptris C engine (Yeptris::JSON): the stdlib json
  # gem is not a dependency of canon.
  # Nokogiri is deliberately NOT a runtime dependency: canon's XML engine
  # runs on moxml's leptris adapter, which ships native gems for every
  # platform (nokogiri has no prebuilt for aarch64-mingw-ucrt and friends).
  # Nokogiri is loaded lazily by Canon::NokogiriLoader, only for HTML
  # support and the CANON_XML_BACKEND=nokogiri engine.
  spec.add_dependency "leptris", "~> 1.10.1"
  # moxml 0.6.0 removed the legacy cross-language surface
  # (lutaml/moxml#516, phase 4); canon runs on the leptris adapter.
  # Owner call: forward-pin the 0.6 series alongside lutaml
  # (lutaml/lutaml#1062).
  spec.add_dependency "moxml", "~> 0.6.56"
  spec.add_dependency "paint"
  spec.add_dependency "rainbow"
  spec.add_dependency "table_tennis"
  spec.add_dependency "thor", "~> 1.4"
  spec.add_dependency "unicode-name"
  # yeptris 0.6.119.3 carries Yeptris::JSON.load's strict_duplicate_keys
  # opt-in: the JCS refusal of duplicate keys must not follow the
  # resolved json gem's major (#389).
  spec.add_dependency "yeptris", ">= 0.6.119.3", "< 0.7"

  spec.metadata["homepage_uri"] = spec.homepage
  spec.metadata["source_code_uri"] = spec.homepage
  spec.metadata["changelog_uri"] = spec.homepage
  spec.metadata["rubygems_mfa_required"] = "true"
end
