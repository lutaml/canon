# frozen_string_literal: true

require "spec_helper"

DUMP_PARITY_CASES = {
  "nil value" => { "z" => nil },
  "nil seq item" => [1, nil, true],
  "special floats" => { "inf" => Float::INFINITY, "nan" => Float::NAN },
  "block scalar" => { "text" => "line1\nline2\n" },
  "y-string key and value" => { "y" => "yes" },
  "integer key" => { 1 => "int" },
  "nil key" => { nil => "nilkey" },
  "time" => { "t" => Time.utc(2026, 9, 7, 10, 0, 0) },
  "date" => { "d" => Date.new(2026, 9, 7) },
  "unicode" => { "ja" => "日本語" },
  "nested" => { "x" => { "y" => [1, 2, { "z" => nil }] } },
}.freeze

# Parity gate between canon's YAML engines (see Canon::YamlBackend).
# Every case must load identically through Canon::YamlParsing under
# Psych and yeptris before the default flips off :psych. The pending
# cases track the upstream divergences (yeptris-ruby issues).
PARITY_CASES = {
  "merge keys" => "base: &b\n  x: 1\nuse:\n  <<: *b\n  y: 2\n",
  "y/n booleans" => "a: y\nb: n\nc: yes\nd: no\n",
  "on/off booleans" => "a: on\nb: off\n",
  "octal and hex" => "a: 017\nb: 0o17\nc: 0x1f\n",
  "timestamps" => "d: 2026-09-07\nt: 2026-09-07T10:00:00Z\n",
  "symbols" => "a: :sym\n",
  "nulls" => "a: ~\nb: null\nc:\n",
  "special floats" => "a: .inf\nb: -.Inf\nc: .nan\n",
  "unicode" => "a: héllo　✓\nb: \"日本語\"\n",
  "anchors" => "a: &x 1\nb: *x\n",
  "nested structures" => "- - 1\n  - 2\n- k: v\n",
  "quoted keys" => "\"a b\": 1\n'c d': 2\n",
  "multiline scalars" => "a: |\n  line1\n  line2\nb: >\n  folded\n  text\n",
  "empty strings" => "a: ''\n",
  "underscored integers" => "a: 1_000\nb: +2\n",
}.freeze

# Formerly pending on yeptris-ruby#29/#30/#31/#37 — all fixed upstream
# (0.1.12–0.1.15.1); the duplicate-key verdict follows the resolved
# json gem's own behavior (>= 3 raises naming the key, 2.x last-wins).
FORMERLY_PENDING = {
  "empty documents" => "",
  "comment-only documents" => "# just a comment\n",
  "sexagesimal scalars" => "a: 1:30\n",
  "bignum integers" => "a: 12345678901234567890123\n",
}.freeze

JSON_PARITY_CASES = {
  "flat" => '{"a":1,"b":2,"c":true,"d":false,"e":null}',
  "nested" => '{"x":{"y":[1,[2,{"z":[]}]],"w":{}}}',
  "floats" => '{"a":1.5,"b":1e10,"c":-0.25}',
  "unicode escapes" => '{"a":"héllo","b":"日本語"}',
  "string escapes" => %q({"esc":"a\"b\nc\td","empty":""}),
  "top array" => '[1,"two",{"three":3}]',
  "whitespace" => "  {\"a\" : 1 }  \n",
  "deep" => (1..40).reduce("1") { |acc, _| "[#{acc}]" },
  # Quirk boundaries where the YAML (Psych-contract) and strict JSON
  # surfaces diverge: exponent-without-dot, y/n quoted, negative zero,
  # exponent forms, duplicate keys.
  "exponent no dot" => '{"a":1e3,"b":1E+2}',
  "quoted y n" => '{"a":"y","b":"n","c":"yes"}',
  "negative zero" => '{"a":-0,"b":-0.0}',
}.freeze

RSpec.describe "YAML engine parity" do
  def load_both(yaml)
    [Canon::YamlParsing.safe_load(yaml.dup, aliases: true),
     YAML.safe_load(yaml, permitted_classes: [Symbol, Date, Time],
                          aliases: true)]
  end

  # NaN != NaN in Ruby, so structural equality needs a NaN-aware pass.
  def deep_equal?(left, right)
    return true if left.equal?(right)
    return false unless left.instance_of?(right.class)
    return left.nan? && right.nan? if left.is_a?(Float) && (left.nan? || right.nan?)

    if left.is_a?(Hash)
      left.keys == right.keys &&
        left.keys.all? { |k| deep_equal?(left[k], right[k]) }
    elsif left.is_a?(Array)
      left.length == right.length && right.each_index.all? { |i| deep_equal?(left[i], right[i]) }
    else
      left == right
    end
  end

  it "default backend follows yeptris availability" do
    old = ENV.fetch("CANON_YAML_BACKEND", nil)
    ENV["CANON_YAML_BACKEND"] = nil
    Canon::YamlBackend.reset!
    available = Canon::YamlBackend.yeptris_available?
    begin
      expect(Canon::YamlBackend.active).to eq(available ? :yeptris : :psych)
    ensure
      ENV["CANON_YAML_BACKEND"] = old
      Canon::YamlBackend.reset!
    end
  end

  it "forced backend wins over availability" do
    old = ENV.fetch("CANON_YAML_BACKEND", nil)
    ENV["CANON_YAML_BACKEND"] = "psych"
    Canon::YamlBackend.reset!
    begin
      expect(Canon::YamlBackend.active).to eq(:psych)
    ensure
      ENV["CANON_YAML_BACKEND"] = old
      Canon::YamlBackend.reset!
    end
  end

  PARITY_CASES.merge(FORMERLY_PENDING).each do |name, yaml|
    it "loads #{name} identically to Psych" do
      canon_loaded, psych_loaded = load_both(yaml)
      expect(deep_equal?(canon_loaded, psych_loaded)).to be(true)
    end
  end

  # Duplicate object keys follow the resolved json gem (json >= 3
  # rejects, 2.x is last-wins — yeptris's parity rule); the strict
  # opt-in is canon's to request (#389, the JCS path).
  it "follows the resolved json gem on duplicate object keys" do
    if Yeptris::JSON::STRICT_DUPLICATE_KEYS
      expect { Canon::JsonParsing.parse('{"a":1,"a":2}') }
        .to raise_error(Yeptris::JSON::ParseError)
    else
      expect(Canon::JsonParsing.parse('{"a":1,"a":2}')).to eq("a" => 2)
    end
    expect { Canon::JsonParsing.parse('{"a":1,"a":2}', strict_duplicate_keys: true) }
      .to raise_error(Yeptris::JSON::ParseError, 'duplicate key "a" in JSON object')
  end

  # Dump-lane parity: format_yaml's emitter must stay byte-identical
  # to Psych across the scalar/spelling families that once diverged
  # (yeptris#290/#300 — nil rendering, .inf/.nan, block scalars,
  # key-type quoting, Time form, doc-order header). Gates the
  # format_yaml flip off Psych.

  DUMP_PARITY_CASES.each do |name, obj|
    it "dumps #{name} byte-identically to Psych" do
      expect(Canon::YamlParsing.dump(obj)).to eq(YAML.dump(obj))
    end
  end

  it "resolves anchors identically (canon always aliases: true)" do
    yaml = "base: &b\n  x: 1\nuse:\n  <<: *b\n  y: 2\n"
    canon_loaded, psych_loaded = load_both(yaml)
    expect(deep_equal?(canon_loaded, psych_loaded)).to be(true)
  end

  # JSON parse/generate round-trip through the yeptris surface (the
  # JSON lane is yeptris-only — no stdlib json gem).
  JSON_PARITY_CASES.each do |name, json|
    it "parses JSON #{name} and round-trips it through the yeptris surface" do
      canon_loaded = Canon::JsonParsing.parse(json.dup)
      regenerated = Canon::JsonParsing.generate(canon_loaded)
      expect(deep_equal?(Canon::JsonParsing.parse(regenerated), canon_loaded))
        .to be(true)
    end
  end
end
