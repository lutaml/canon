# canon-rs

`canon-rs` is the Rust port of the [Ruby `canon`](../) contract: canonical
forms, canonical SHA-256 digests, and canonical-equivalence comparison with
structured differences for XML, JSON, and YAML. It is a standalone crate at
`canon-rs/` (package `canon-rs`, library `canon_rs`, MSRV 1.85).

## API

```rust
use canon_rs::{
    canonical_bytes, canonical_digest, canonical_form, canonical_form_with,
    diff, diff_with_profile, equivalent, equivalent_with_profile,
    ruby_canonical_digest, ruby_canonical_form,
    CanonicalizeOptions, CompareOptions, Format, Profile,
};

// Canonical forms
let xml = canonical_form(Format::Xml, "<r b=\"2\" a=\"1\"/>")?;
assert_eq!(xml, "<r a=\"1\" b=\"2\"></r>");
let xml_comments = canonical_form_with(
    Format::Xml,
    "<r><!-- c --><a/></r>",
    &CanonicalizeOptions::with_comments(),
)?;
assert_eq!(xml_comments, "<r><!-- c --><a></a></r>");

// JSON: RFC 8785 JCS
let json = canonical_form(Format::Json, r#"{ "b": 2, "a": 1 }"#)?;
assert_eq!(json, r#"{"a":1,"b":2}"#);
assert_eq!(canon_rs::jcs_canonicalize(r#"{ "a": 1 }"#)?, r#"{"a":1}"#);

// YAML: Ruby Canon::Formatters::YamlFormatter semantics
let yaml = canonical_form(Format::Yaml, "z: 3\na: 1\n")?;
assert_eq!(yaml, "---\na: 1\nz: 3\n");

// Digests: lowercase SHA-256 hex over the canonical form
let digest = canonical_digest(Format::Xml, "<root/>")?;
let bytes = canonical_bytes(Format::Yaml, "a: 1\n")?;

// Equivalence and structured difference
let eq = equivalent(Format::Xml, "<r><a/></r>", "<r><a></a></r>")?;
let result = diff_with_profile(
    Format::Json,
    r#"{"outer":{"inner":1}}"#,
    r#"{"outer":{"inner":2}}"#,
    Profile::SpecFriendly,
)?;
assert!(!result.is_equivalent());
for difference in result.normative_differences() {
    println!("{} {:?}: {}", difference.path, difference.code, difference.reason);
}
```

### Engines

canon-rs dogfoods the same native engine tier as the Ruby `canon` gem:

* **XML** — `leptris` crate: parsing (`leptris::Document`) and inclusive
  C14N 1.1 canonicalization (`leptris::c14n_canonicalize_with_comments`,
  the engine the Ruby gem's default C14N lane rides). The DOM comparator
  reads the leptris document model (element/attribute namespace URIs,
  mixed children, document-level comments/PIs).
* **YAML** — `yeptris` crate for parsing: the yeptris DOM supplies node
  kinds, scalar styles, tags, anchors and aliases; canon-rs applies
  Psych-compatible YAML 1.1 scalar resolution and merge-key (`<<`)
  handling over the raw scalar spans. Canonical YAML *emission* stays on
  canon-rs's Psych-byte-compatible emitter: the yeptris emitter targets
  YAML 1.2 core style, which diverges from Psych's `YAML.dump` bytes
  (e.g. `"08"` double-quoted vs Psych's `'08'`, `--- null` vs `--- `,
  `1e15` vs `1e15`/`1000000000000000.0` float spellings), and canon's
  canonical YAML contract is Psych bytes.
* **JSON** — canon-rs's own RFC 8785 JCS parser/serializer. The
  `yeptris::json` value parser is not used for JCS: RFC 8785 requires
  exact number-token preservation, duplicate-key refusal, and
  lone-surrogate refusal, which a generic value model discards.
* **HTML** — the `leptris` crate's HTML4-compatible engine lane
  (`Document::parse_html4`), the same shape the Ruby gem's
  `Html::DataModel.engine_html_parse` produces. The formatter mirrors
  `Canon::Formatters::HtmlFormatterBase` (attribute sort, whitespace
  normalization with pre/code/textarea/script/style preserved,
  serialization, block-element spacing); XHTML input under `Format::Html`
  takes the XML parse + XML serialization branch (no such branch under
  `Html4`/`Html5`, matching Ruby). HTML comparison runs the XML DOM
  comparator with HTML defaults and HTML whitespace-sensitivity.

### Format support and Ruby parity

| Format | `canonical_form` | `canonical_digest` | Notes |
| --- | --- | --- | --- |
| `Xml` | Inclusive C14N 1.1 via the `leptris` crate (`with_comments` toggle) | SHA-256 of the C14N form — matches `Canon.digest_xml` | Whitespace-only character data is dropped before parsing (Ruby Canon's `noblanks` policy). CDATA is escaped as text. Relative namespace URIs are refused with `Error::XmlRelativeNamespaceUri`. |
| `Json` | RFC 8785 JCS matching `Canon::Json::JCS` | SHA-256 of the JCS form | UTF-16 code-unit key sort, ES6 number serialization, RFC 8785 §3.2.2.2 escapes, `-0.0` → `0`, duplicate-key / lone-surrogate / `> 2^53` integer / non-finite refusals. |
| `Yaml` | Deterministic key-sorted YAML matching `Canon::Formatters::YamlFormatter` | SHA-256 of the YAML form — matches `Canon.digest_yaml` | Parsed on the `yeptris` DOM; see "Engines" and "Matched YAML subset" below. |
| `String` | — (comparison-only format, matching Ruby Canon's `:string`) | — | Equivalence is exact string equality; `canonical_form` returns `Error::UnsupportedFormat`. |
| `Html` / `Html4` / `Html5` | `Canon::Formatters::HtmlFormatter` semantics on the `leptris` HTML engine (XHTML input under `Html` follows the XML branch) | SHA-256 of the HTML form | Attribute sort, whitespace normalization (whitespace-sensitive: `pre`/`code`/`textarea`/`script`/`style`), block-element spacing. |

`ruby_canonical_form(format, content)` / `ruby_canonical_digest(format, content)`
expose exact `Canon.format` / `Canon.digest` parity for all three formats.
Note that Ruby's JSON formatter (`JSON.pretty_generate` over key-sorted data)
is distinct from RFC 8785 JCS, so for `Format::Json`,
`canonical_digest(Format::Json, doc)` is the SHA-256 of the JCS form, while
`ruby_canonical_digest(Format::Json, doc)` is the SHA-256 of Ruby's formatted
form (the W5.3 digest stability pin). For XML and YAML both functions agree.

### Comparison profiles

`equivalent` / `equivalent_with_profile` / `equivalent_with_options` use the
format's default profile. `diff` / `diff_with_profile` /
`equivalent_with_diff` return a `ComparisonResult` carrying `equivalent` and a
`Vec<Difference>` (`path`, `dimension`, `code`, `reason`, `value_a`, `value_b`,
`normative`).

| `Profile` | XML | JSON / YAML |
| --- | --- | --- |
| `Default` | Ruby XML defaults: strict text/attributes/comments/order, attribute order ignored | Ruby JSON/YAML defaults: key order ignored, exact value equality |
| `Strict` | As default plus attribute order significant | Key order significant |
| `Rendered` | Text normalized, structural whitespace normalized, comments ignored, prefix spelling significant | Rejected with `Error::UnsupportedProfile` |
| `SpecFriendly` | Text/attribute values normalized, structural whitespace and element position ignored, comments and prefix spelling ignored | Key order ignored, exact text |
| `ContentOnly` | Canonicalizes both inputs (C14N) before parsing; otherwise like `SpecFriendly` | Key order ignored, exact text |
| `Html4` | HTML4 profile: normalized attribute values, strict attribute order, element position ignored, comments ignored (HTML; XML maps the same dimension set) | Rejected with `Error::UnsupportedProfile` |
| `Html5` | HTML5 profile: strict attribute values and order, element position ignored, comments ignored (HTML; XML maps the same dimension set) | Rejected with `Error::UnsupportedProfile` |

HTML comparison uses HTML defaults (normalized text and structural
whitespace, attribute order and element position ignored, comments
ignored) with whitespace preserved inside `pre`/`code`/`textarea`/
`script`/`style` subtrees.

XML comparison mirrors Ruby Canon's DOM comparator: in-scope namespace maps are
compared (prefix spellings under `:significant`, declared URI sets under
ignore), attributes compare by expanded `{uri}local` name, whitespace-only text
nodes are excluded (unless `xml:space="preserve"` with strict text content),
element matching uses identity attributes (`id`, `ref`, `name`, `key`,
`class`), then name+namespace positions, then `class`, and `xml:space` is
respected. JSON/YAML compare value trees with Ruby `RubyObjectComparator`
semantics and emit the same difference paths/codes (`missing_hash_key`,
`unequal_hash_key_order`, `unequal_array_lengths`, `unequal_primitives`, …).

### Custom match options and profile definitions

`diff_with_match_options` / `equivalent_with_match_options` take explicit
per-dimension options instead of a preset profile (Ruby Canon's `match:`
hash):

```rust
use canon_rs::{
    equivalent_with_match_options, CommentsBehavior, CustomMatchOptions, Format,
    Profile, XmlMatchOptions,
};

let mut xml = XmlMatchOptions::from_profile(Profile::Default);
xml.comments = CommentsBehavior::Ignore;
let options = CustomMatchOptions::Xml(xml);
assert!(equivalent_with_match_options(
    Format::Xml,
    "<root><!-- a --><x/></root>",
    "<root><!-- b --><x/></root>",
    &options,
)?);
```

`XmlMatchOptions` exposes the XML dimensions (`text_content`,
`attribute_values`, `attribute_order`, `element_position`, `comments`,
`namespace_prefix`, `canonicalize_first`) and `JsonMatchOptions` /
`YamlMatchOptions` expose `key_order`. A named custom profile is a
`ProfileDefinition::new(name, options)`; its `diff` / `equivalent` methods run
the comparison and set `ComparisonResult.profile_definition` to the name.

## Matched YAML subset

Parsing follows Psych/YAML 1.1 plain-scalar resolution for the supported data
model:

* null (`~`, `null`, empty), booleans (`true`/`false`, `yes`/`no`, `on`/`off`
  case variants), integers (decimal, `0x` hex, leading-zero octal, underscores,
  sexagesimal `1:20` / `1:20:30`), floats (including `.inf`, `-.inf`, `.nan`;
  exponent forms require an explicit sign like Psych), strings, ISO dates
  (`YYYY-MM-DD`), and symbols (`:name`).
* Block and flow mappings/sequences, anchors and aliases, merge keys (`<<`,
  single mapping or sequence of mappings; explicit keys win, earlier merge
  sources win), duplicate keys (last value wins, matching Ruby `Hash`), and
  comments.
* Canonical key ordering matches Ruby's `sort_by { [key.class.name, key.to_s] }`
  with class names `NilClass`, `TrueClass`, `FalseClass`, `Integer`, `Float`,
  `String`, `Date`, `Symbol`, `Array`, `Hash`, serialized through `to_s`.
* Emitted YAML matches Psych's `YAML.dump` bytes for the pinned conformance
  corpus: `---` header, 2-space mapping indentation, sequences not indented
  under mapping keys, `- ` sequence items, flow `{}` / `[]` for empty
  collections, Psych's plain/single/double quoting choices and block scalars
  (`|`, `|-`, `|+`).

### Guarantees and refusals

* Canonical XML, JSON, and YAML bytes/digests are deterministic and pinned
  against Ruby Canon's specs/fixtures (`tests/fixtures/conformance.json`).
* Equivalent documents under the canonical form yield identical digests.
* JSON refusals: malformed JSON, duplicate object keys, lone surrogates,
  integers with `|n| > 2^53` under JCS, non-finite numbers, integers outside
  the crate's `i128` range.
* XML refusals: malformed XML, relative namespace URIs, and canonicalization
  refusals (e.g. invalid comment/PI content).
* YAML refusals (explicit, typed): malformed YAML, unsupported tags, and
  timestamp (`Date`/`Time`) scalars. `Date`-only scalars are supported; `Time`
  scalars such as `2020-01-02T03:04:05Z` return `Error::YamlUnsupported`.
* YAML non-idempotence quirk: a nil mapping key dumps as Psych's `! ''`
  spelling and reloads as the empty string key, so re-canonicalizing that
  exact output differs (matching Psych's own behavior). CDATA whitespace in
  XML is preserved as text on the first canonicalization and dropped on a
  second pass because of the `noblanks` policy — also matching Ruby Canon.

## Known limitations

* canon-rs ships no bindings of its own; the Ruby (magnus), Python and WASM
  canonical-form/digest/equivalence surfaces live in `lutaml-rs` (`src/canon.rs`,
  `ext/ruby/src/canon_api.rs`, `ext/python`, `src/portable/wasm.rs`).
* HTML comparison parses each document as a full engine document
  (`parse_html4`), while the Ruby comparator's fragment lane drops
  comments that follow ignored `html`/`body` start tags (moxml#389);
  trailing document-level comments can therefore differ from the Ruby
  gem's fragment quirk.

## Development

Build the engine libraries first (the crates link libleptris and
libyeptris dynamically; set `LEPTRIS_LIB_PATH` / `YEPTRIS_LIB_PATH` to
the directory holding the shared libraries), then:

```bash
cd canon-rs
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

`.github/workflows/canon-rs.yml` builds both engines from source before
running the suite, and runs a cross-runtime identity job: the Ruby canon gem
re-derives the shared conformance corpus
(`canon-rs/scripts/cross_runtime_identity.rb`), so a green CI run pins
Rust == Ruby == corpus.

Tests are self-contained (no Ruby runtime required): fixtures under
`tests/fixtures/` include copies of Ruby Canon's `spec/fixtures/{c14n,json,yaml}`
files and a `conformance.json` corpus generated from the Ruby gem covering XML
C14N vectors, JSON JCS vectors and refusals, YAML canonical forms, digest
stability pins, equivalence outcomes across profiles, and structured diff
outcomes.
