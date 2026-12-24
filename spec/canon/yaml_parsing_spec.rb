# frozen_string_literal: true

require "open3"
require "rbconfig"

# The default permitted_classes argument names Date, so the file has to
# load "date" itself: in a fresh process on Ruby 3.3 the default raised
# NameError because nothing else had loaded it (lutaml/canon#379). The
# suite always has Date loaded by then, so the check runs in a child.
RSpec.describe Canon::YamlParsing do
  it "loads a dated document through the default arguments in a fresh process" do
    script = <<~RUBY
      require "canon"
      loaded = Canon::YamlParsing.safe_load("made: 2026-12-25")
      print loaded["made"].class, " ", loaded["made"].iso8601
    RUBY
    stdout, stderr, status = Open3.capture3(
      RbConfig.ruby, "-I", File.expand_path("../../lib", __dir__), "-e", script
    )

    expect(status.success?).to be(true), stderr
    expect(stdout).to eq("Date 2026-12-25")
  end
end
