//! Self-contained conformance tests against goldens generated from the
//! Ruby `canon` gem and its spec fixtures. No Ruby runtime is needed.

use std::fs;
use std::path::PathBuf;

use canon_rs::{
    canonical_bytes, canonical_digest, canonical_form, canonical_form_with, compare,
    diff_with_profile, equivalent, equivalent_with_profile, jcs_canonicalize, jcs_serialize,
    ruby_canonical_digest, ruby_canonical_form, CanonicalizeOptions, CompareOptions, DiffCode,
    DiffValue, Dimension, Error, Format, JsonNumber, JsonValue, Profile,
};
use serde_json::Value;

fn fixture_path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(relative)
}

fn read_fixture(relative: &str) -> String {
    fs::read_to_string(fixture_path(relative))
        .unwrap_or_else(|error| panic!("cannot read fixture {relative}: {error}"))
}

fn goldens() -> Value {
    let raw = read_fixture("conformance.json");
    serde_json::from_str(&raw).expect("conformance.json is valid JSON")
}

fn profile_from(name: &str) -> Profile {
    match name {
        "default" => Profile::Default,
        "strict" => Profile::Strict,
        "rendered" => Profile::Rendered,
        "spec_friendly" => Profile::SpecFriendly,
        "content_only" => Profile::ContentOnly,
        other => panic!("unknown profile {other}"),
    }
}

#[test]
fn xml_c14n_goldens_match_ruby_canon() {
    let gold = goldens();
    for (name, case) in gold["xml_c14n"].as_object().unwrap() {
        let input = case["input"].as_str().unwrap();
        let with_comments = case["with_comments"].as_bool().unwrap_or(false);
        let options = CanonicalizeOptions { with_comments };

        if case.get("error").is_some() || case["canonical"].is_object() {
            let error = canonical_form_with(Format::Xml, input, &options)
                .expect_err("expected canonicalization error");
            assert!(
                matches!(error, Error::XmlRelativeNamespaceUri(_)),
                "{name}: unexpected error variant {error:?}"
            );
            continue;
        }

        let expected = case["canonical"].as_str().unwrap();
        let actual = canonical_form_with(Format::Xml, input, &options)
            .unwrap_or_else(|error| panic!("{name}: canonicalization failed: {error}"));
        assert_eq!(actual, expected, "{name}: canonical form");

        if let Some(digest) = case["digest"].as_str() {
            let actual_digest = canonical_digest(Format::Xml, input)
                .unwrap_or_else(|error| panic!("{name}: digest failed: {error}"));
            assert_eq!(actual_digest, digest, "{name}: canonical digest");
        }
    }
}

#[test]
fn digest_stability_pins_match_ruby_canon() {
    let gold = goldens();
    for (format_name, case) in gold["digest_stability"].as_object().unwrap() {
        let doc = case["doc"].as_str().unwrap();
        let expected = case["digest"].as_str().unwrap();
        let (format, actual) = match format_name.as_str() {
            "xml" => (Format::Xml, canonical_digest(Format::Xml, doc).unwrap()),
            "yaml" => (Format::Yaml, canonical_digest(Format::Yaml, doc).unwrap()),
            "json" => (
                Format::Json,
                ruby_canonical_digest(Format::Json, doc).unwrap(),
            ),
            other => panic!("unexpected format {other}"),
        };
        assert_eq!(actual, expected, "{format_name}: pinned digest");

        let form = if format == Format::Json {
            ruby_canonical_form(format, doc).unwrap()
        } else {
            canonical_form(format, doc).unwrap()
        };
        let digest_of_form = if format == Format::Json {
            ruby_canonical_digest(format, &form).unwrap()
        } else {
            canonical_digest(format, &form).unwrap()
        };
        assert_eq!(digest_of_form, expected, "{format_name}: fixed point");
    }

    let json_doc =
        "{\"library\":{\"books\":[{\"title\":\"Alpha\",\"author\":\"Zed\"},{\"title\":\"Beta\"}]}}";
    assert_eq!(
        canonical_form(Format::Json, json_doc).unwrap(),
        "{\"library\":{\"books\":[{\"author\":\"Zed\",\"title\":\"Alpha\"},{\"title\":\"Beta\"}]}}"
    );
    assert_eq!(
        canonical_digest(Format::Json, json_doc).unwrap(),
        "fd7a0dcca841e115f645ba53643df11a8245f8bc1209a9277d2b8012a39ab7c7"
    );
}

#[test]
fn jcs_goldens_match_ruby_canon() {
    let gold = goldens();
    for (name, case) in gold["jcs"].as_object().unwrap() {
        let input = case["input"].as_str().unwrap();
        if let Some(expected) = case["canonical"].as_str() {
            let actual = jcs_canonicalize(input)
                .unwrap_or_else(|error| panic!("{name}: JCS failed: {error}"));
            assert_eq!(actual, expected, "{name}: JCS form");
        } else {
            assert!(
                jcs_canonicalize(input).is_err(),
                "{name}: expected JCS refusal"
            );
        }
    }

    // Idempotence across the Ruby JCS spec's idempotence corpus.
    for doc in [
        "{\"a\":1,\"b\":[true,null],\"c\":{\"d\":\"e\"}}",
        "[1e21,1e-7]",
        "[1,2,3]",
        "{}",
        "[]",
        "{\"unicode\":\"héllo 日本語 ✓\",\"astral\":\"😀\"}",
    ] {
        let once = jcs_canonicalize(doc).unwrap();
        assert_eq!(jcs_canonicalize(&once).unwrap(), once, "idempotence: {doc}");
    }
}

#[test]
fn jcs_refusals_are_typed() {
    let duplicate = jcs_canonicalize("{\"a\":1,\"a\":2}").unwrap_err();
    assert!(matches!(duplicate, Error::JsonDuplicateKey(ref key) if key == "a"));

    let lone_surrogate = jcs_canonicalize("[\"\\ud800\"]").unwrap_err();
    assert!(matches!(lone_surrogate, Error::JsonParse(_)));

    let big_int = jcs_canonicalize("[9007199254740993]").unwrap_err();
    assert!(matches!(big_int, Error::JcsIntegerOutOfRange(_)));

    let infinite = jcs_serialize(&JsonValue::Number(JsonNumber::Float(f64::INFINITY))).unwrap_err();
    assert!(matches!(infinite, Error::JcsNonFiniteNumber));

    let nan = jcs_serialize(&JsonValue::Number(JsonNumber::Float(f64::NAN))).unwrap_err();
    assert!(matches!(nan, Error::JcsNonFiniteNumber));

    let at_limit = jcs_canonicalize("[9007199254740992]").unwrap();
    assert_eq!(at_limit, "[9007199254740992]");

    // -0.0 serializes as 0 per RFC 8785.
    assert_eq!(jcs_canonicalize("[-0.0]").unwrap(), "[0]");
}

#[test]
fn json_formatter_goldens_match_ruby_canon() {
    let gold = goldens();
    for (name, case) in gold["json_formatter"].as_object().unwrap() {
        let input = case["input"].as_str().unwrap();
        if let Some(expected) = case["form"].as_str() {
            let actual = ruby_canonical_form(Format::Json, input)
                .unwrap_or_else(|error| panic!("{name}: formatter failed: {error}"));
            assert_eq!(actual, expected, "{name}: Ruby formatter form");
        }
        if let Some(expected) = case["digest"].as_str() {
            let actual = ruby_canonical_digest(Format::Json, input)
                .unwrap_or_else(|error| panic!("{name}: formatter digest failed: {error}"));
            assert_eq!(actual, expected, "{name}: Ruby formatter digest");
        }
    }

    let error = ruby_canonical_form(Format::Json, "[1e400]").unwrap_err();
    assert!(matches!(error, Error::JsonNumberOutOfRange(_)));
    let malformed = ruby_canonical_form(Format::Json, "{").unwrap_err();
    assert!(matches!(malformed, Error::JsonParse(_)));
}

#[test]
fn yaml_canonical_goldens_match_ruby_canon() {
    let gold = goldens();
    for (name, case) in gold["yaml_canon"].as_object().unwrap() {
        let input = case["input"].as_str().unwrap();
        if case.get("error").is_some() || case["form"].is_object() {
            assert!(
                canonical_form(Format::Yaml, input).is_err(),
                "{name}: expected YAML canonicalization error"
            );
            continue;
        }
        let form = case["form"].as_str().unwrap();
        let actual = canonical_form(Format::Yaml, input)
            .unwrap_or_else(|error| panic!("{name}: YAML canonicalization failed: {error}"));
        assert_eq!(actual, form, "{name}: canonical YAML form");
        if name != "hetero-keys" {
            assert_eq!(
                canonical_form(Format::Yaml, &actual).unwrap(),
                actual,
                "{name}: canonical YAML is a fixed point"
            );
        }
        let digest = case["digest"].as_str().unwrap();
        assert_eq!(
            canonical_digest(Format::Yaml, input).unwrap(),
            digest,
            "{name}: canonical YAML digest"
        );
    }

    let unsupported = canonical_form(Format::Yaml, "t: 2020-01-02T03:04:05Z\n").unwrap_err();
    assert!(matches!(unsupported, Error::YamlUnsupported(_)));
    let malformed = canonical_form(Format::Yaml, "a: [1, 2\n").unwrap_err();
    assert!(matches!(malformed, Error::YamlParse(_)));
}

#[test]
fn equivalence_goldens_match_ruby_canon() {
    let gold = goldens();
    for (section, format) in [
        ("xml_equivalence", Format::Xml),
        ("yaml_equivalence", Format::Yaml),
        ("json_equivalence", Format::Json),
    ] {
        for (name, case) in gold[section].as_object().unwrap() {
            let first = case["a"].as_str().unwrap();
            let second = case["b"].as_str().unwrap();
            for (profile_name, expected) in case["results"].as_object().unwrap() {
                let profile = profile_from(profile_name);
                let actual = equivalent_with_profile(format, first, second, profile);
                if let Some(want) = expected.as_bool() {
                    let actual = actual
                        .unwrap_or_else(|error| panic!("{section}/{name}/{profile_name}: {error}"));
                    assert_eq!(actual, want, "{section}/{name}/{profile_name}: equivalence");
                } else {
                    assert!(
                        actual.is_err(),
                        "{section}/{name}/{profile_name}: expected error"
                    );
                }
            }
        }
    }
}

fn diff_pairs(result: &canon_rs::ComparisonResult) -> Vec<(String, String)> {
    result
        .differences
        .iter()
        .map(|difference| {
            (
                difference.path.clone(),
                difference.code.as_str().to_string(),
            )
        })
        .collect()
}

#[test]
fn structured_diff_goldens_match_ruby_canon() {
    let gold = goldens();
    for (section, format) in [("json_diffs", Format::Json), ("yaml_diffs", Format::Yaml)] {
        for (name, case) in gold[section].as_object().unwrap() {
            let first = case["a"].as_str().unwrap();
            let second = case["b"].as_str().unwrap();
            let profile = profile_from(case["profile"].as_str().unwrap());
            let expected_equivalent = case["equivalent"].as_bool().unwrap();
            let expected_differences: Vec<(String, String)> = case["differences"]
                .as_array()
                .unwrap()
                .iter()
                .map(|difference| {
                    (
                        difference["path"].as_str().unwrap_or("").to_string(),
                        difference["code"].as_str().unwrap_or("").to_string(),
                    )
                })
                .collect();
            let result = diff_with_profile(format, first, second, profile)
                .unwrap_or_else(|error| panic!("{section}/{name}: {error}"));
            assert_eq!(
                result.equivalent, expected_equivalent,
                "{section}/{name}: equivalent"
            );
            assert_eq!(
                result.equivalent,
                result.is_equivalent(),
                "{section}/{name}: is_equivalent"
            );
            assert_eq!(
                diff_pairs(&result),
                expected_differences,
                "{section}/{name}: differences"
            );
        }
    }

    // Structured values ride the difference.
    let result = diff_with_profile(
        Format::Json,
        "{\"key\":\"value1\"}",
        "{\"key\":\"value2\"}",
        Profile::Default,
    )
    .unwrap();
    let difference = &result.differences[0];
    assert_eq!(difference.path, "key");
    assert_eq!(difference.dimension, Dimension::Value);
    assert_eq!(difference.code, DiffCode::UnequalPrimitives);
    assert_eq!(difference.value_a, Some(DiffValue::String("value1".into())));
    assert_eq!(difference.value_b, Some(DiffValue::String("value2".into())));
    assert!(difference.normative);
    assert!(!result.is_equivalent());
    assert_eq!(
        result.summary(),
        "Not equivalent: primitives differ: \"value1\" vs \"value2\" at key"
    );

    // XML informative comment difference under spec_friendly.
    let xml_result = diff_with_profile(
        Format::Xml,
        "<root><!-- one --><item>Test</item></root>",
        "<root><item>Test</item></root>",
        Profile::SpecFriendly,
    )
    .unwrap();
    assert!(xml_result.is_equivalent());
    assert!(!xml_result.differences.is_empty());
    assert!(xml_result.differences.iter().all(|d| !d.normative));
    assert_eq!(xml_result.differences[0].dimension, Dimension::Comments);
    assert_eq!(xml_result.summary(), "Equivalent");
}

#[test]
fn ruby_spec_fixtures_match() {
    let raw_yaml = read_fixture("yaml/sample.raw.yaml");
    let canonical_yaml = read_fixture("yaml/sample.c14n.yaml");
    assert_eq!(
        canonical_form(Format::Yaml, &raw_yaml).unwrap(),
        canonical_yaml
    );

    let raw_json = read_fixture("json/sample.raw.json");
    let canonical_json = read_fixture("json/sample.c14n.json");
    let formatted_json = ruby_canonical_form(Format::Json, &raw_json).unwrap();
    assert_eq!(formatted_json.trim_end(), canonical_json.trim_end());
    assert_eq!(
        canonical_form(Format::Json, &raw_json).unwrap(),
        jcs_canonicalize(&raw_json).unwrap()
    );

    let ex33_input = read_fixture("c14n/example-3.3-start-end-tags.input.xml");
    let ex33_canonical = read_fixture("c14n/example-3.3-start-end-tags.canonical.xml");
    let ex33_actual = canonical_form(Format::Xml, &ex33_input).unwrap();
    assert_eq!(ex33_actual.trim(), ex33_canonical.trim());
    assert_eq!(
        canonical_digest(Format::Xml, &ex33_input).unwrap(),
        canonical_digest(Format::Xml, &ex33_canonical).unwrap()
    );

    let config1 = read_fixture("json/config1.json");
    let config2 = read_fixture("json/config2.json");
    assert!(!equivalent(Format::Json, &config1, &config2).unwrap());
    assert!(equivalent(Format::Json, &config1, &config1).unwrap());
    assert_ne!(
        canonical_digest(Format::Json, &config1).unwrap(),
        canonical_digest(Format::Json, &config2).unwrap()
    );
    let result = diff_with_profile(Format::Json, &config1, &config2, Profile::Default).unwrap();
    assert!(result
        .differences
        .iter()
        .any(|difference| difference.path == "version"));
    assert!(result.differences.iter().any(|difference| {
        difference.path == "config.cache" && difference.code == DiffCode::MissingHashKey
    }));
}

#[test]
fn canonical_digest_contract() {
    // Equivalent documents share a digest; distinct documents differ.
    assert_eq!(
        canonical_digest(Format::Xml, "<root x=\"1\" y=\"2\"><a/></root>").unwrap(),
        canonical_digest(Format::Xml, "<root y=\"2\" x=\"1\"><a></a></root>").unwrap()
    );
    assert_eq!(
        canonical_digest(Format::Yaml, "b: 2\na: 1\n").unwrap(),
        canonical_digest(Format::Yaml, "a: 1\nb: 2\n").unwrap()
    );
    assert_eq!(
        canonical_digest(Format::Json, "{\"a\":1,\"b\":[1,2]}").unwrap(),
        canonical_digest(Format::Json, "{ \"b\" : [ 1, 2 ], \"a\" : 1 }").unwrap()
    );
    assert_ne!(
        canonical_digest(Format::Xml, "<r><a/><b/></r>").unwrap(),
        canonical_digest(Format::Xml, "<r><b/><a/></r>").unwrap()
    );
    assert_ne!(
        canonical_digest(Format::Yaml, "a: 1\n").unwrap(),
        canonical_digest(Format::Yaml, "a: 2\n").unwrap()
    );

    let digest = canonical_digest(Format::Xml, "<root/>").unwrap();
    assert_eq!(digest.len(), 64);
    assert!(digest
        .chars()
        .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)));
    assert_eq!(
        canonical_bytes(Format::Xml, "<root/>").unwrap(),
        canonical_form(Format::Xml, "<root/>").unwrap().into_bytes()
    );
}

#[test]
fn canonical_form_options_and_profiles() {
    // Comments toggle for XML.
    let xml = "<root><!-- c --><a/></root>";
    assert_eq!(
        canonical_form(Format::Xml, xml).unwrap(),
        "<root><a></a></root>"
    );
    assert_eq!(
        canonical_form_with(Format::Xml, xml, &CanonicalizeOptions::with_comments()).unwrap(),
        "<root><!-- c --><a></a></root>"
    );
    assert_eq!(
        ruby_canonical_form(Format::Xml, xml).unwrap(),
        canonical_form(Format::Xml, xml).unwrap()
    );
    assert_eq!(
        ruby_canonical_digest(Format::Xml, xml).unwrap(),
        canonical_digest(Format::Xml, xml).unwrap()
    );
    assert_eq!(
        ruby_canonical_digest(Format::Yaml, "a: 1\n").unwrap(),
        canonical_digest(Format::Yaml, "a: 1\n").unwrap()
    );
    assert_ne!(
        ruby_canonical_digest(Format::Json, "{\"a\":1}").unwrap(),
        canonical_digest(Format::Json, "{\"a\":1}").unwrap()
    );

    // JSON/YAML reject the XML-only rendered profile; XML accepts all.
    for format in [Format::Json, Format::Yaml] {
        let error = equivalent_with_profile(format, "{}", "{}", Profile::Rendered).unwrap_err();
        assert!(matches!(error, Error::UnsupportedProfile { .. }));
    }
    assert!(equivalent_with_profile(Format::Xml, "<r/>", "<r></r>", Profile::Rendered).unwrap());

    // Format parsing.
    assert_eq!("xml".parse::<Format>().unwrap(), Format::Xml);
    assert_eq!("JSON".parse::<Format>().unwrap(), Format::Json);
    assert_eq!("yml".parse::<Format>().unwrap(), Format::Yaml);
    assert!(matches!(
        "toml".parse::<Format>().unwrap_err(),
        Error::UnsupportedFormat(_)
    ));

    // Format mismatch error.
    let mismatch = compare(
        Format::Xml,
        "<r/>",
        Format::Json,
        "{}",
        &CompareOptions::default(),
    )
    .unwrap_err();
    assert!(matches!(
        mismatch,
        Error::CompareFormatMismatch {
            first: Format::Xml,
            second: Format::Json
        }
    ));
}

#[test]
fn xml_document_level_siblings_participate_in_comparison() {
    // Prolog/epilog comments and PIs are part of XML equivalence
    // (Ruby Canon's compare_document_siblings).
    assert!(equivalent(Format::Xml, "<?pi a?><root/>", "<?pi a?><root/>").unwrap());
    let pi_diff = diff_with_profile(
        Format::Xml,
        "<?pi before?><root/>",
        "<?pi after?><root/>",
        Profile::Default,
    )
    .unwrap();
    assert!(!pi_diff.equivalent);
    assert!(pi_diff.differences.iter().any(|d| d.normative
        && d.code == DiffCode::UnequalTextContents
        && d.dimension == Dimension::TextContent));

    let count_diff = diff_with_profile(
        Format::Xml,
        "<root/><!-- post -->",
        "<root/>",
        Profile::Default,
    )
    .unwrap();
    assert!(!count_diff.equivalent);
    assert!(count_diff.differences.iter().any(|d| d.normative
        && d.code == DiffCode::MissingNode
        && d.dimension == Dimension::TextContent));

    let comment_diff = diff_with_profile(
        Format::Xml,
        "<root/><!-- a -->",
        "<root/><!-- b -->",
        Profile::Default,
    )
    .unwrap();
    assert!(!comment_diff.equivalent);
    assert!(comment_diff
        .differences
        .iter()
        .any(|d| d.normative && d.code == DiffCode::UnequalNodeTypes));
    // Profiles that ignore comments accept document-level comment changes.
    assert!(equivalent_with_profile(
        Format::Xml,
        "<root/><!-- a -->",
        "<root/><!-- b -->",
        Profile::SpecFriendly
    )
    .unwrap());

    let type_diff = diff_with_profile(
        Format::Xml,
        "<!-- x --><root/>",
        "<?pi x?><root/>",
        Profile::Default,
    )
    .unwrap();
    assert!(!type_diff.equivalent);
    assert!(type_diff
        .differences
        .iter()
        .any(|d| d.normative && d.code == DiffCode::UnequalNodeTypes));
}

#[test]
fn custom_match_options_and_profile_definitions() {
    use canon_rs::{
        equivalent_with_match_options, AttributeOrder, CommentsBehavior, CustomMatchOptions,
        JsonMatchOptions, KeyOrderBehavior, ProfileDefinition,
    };

    // Custom XML option hash: ignore comments, keep strict otherwise.
    let mut xml_options = canon_rs::XmlMatchOptions::from_profile(Profile::Default);
    xml_options.comments = CommentsBehavior::Ignore;
    let comment_options = CustomMatchOptions::Xml(xml_options);
    let xml_a = "<root><!-- a --><x/></root>";
    let xml_b = "<root><!-- b --><x/></root>";
    assert!(equivalent_with_match_options(Format::Xml, xml_a, xml_b, &comment_options).unwrap());
    assert!(!equivalent(Format::Xml, xml_a, xml_b).unwrap());

    // Strict preset rejects reordered attributes; the custom hash
    // with attribute_order ignored accepts them.
    let attr_a = "<r b=\"2\" a=\"1\"/>";
    let attr_b = "<r a=\"1\" b=\"2\"/>";
    assert!(!equivalent_with_profile(Format::Xml, attr_a, attr_b, Profile::Strict).unwrap());
    let mut xml_options = canon_rs::XmlMatchOptions::from_profile(Profile::Strict);
    xml_options.attribute_order = AttributeOrder::Ignore;
    let attr_options = CustomMatchOptions::Xml(xml_options);
    assert!(equivalent_with_match_options(Format::Xml, attr_a, attr_b, &attr_options).unwrap());

    // JSON custom key-order option.
    let json_a = "{\"a\":1,\"b\":2}";
    let json_b = "{\"b\":2,\"a\":1}";
    assert!(equivalent(Format::Json, json_a, json_b).unwrap());
    let strict_json = CustomMatchOptions::Json(JsonMatchOptions {
        key_order: KeyOrderBehavior::Strict,
    });
    assert!(!equivalent_with_match_options(Format::Json, json_a, json_b, &strict_json).unwrap());

    // A named custom profile definition carries the profile name on
    // its results.
    let profile = ProfileDefinition::new("comments_ignored_xml", comment_options);
    assert_eq!(profile.name(), "comments_ignored_xml");
    let result = profile.diff(Format::Xml, xml_a, xml_b).unwrap();
    assert!(result.is_equivalent());
    assert_eq!(
        result.profile_definition.as_deref(),
        Some("comments_ignored_xml")
    );
    assert!(profile.equivalent(Format::Xml, xml_a, xml_b).unwrap());
}

#[test]
fn string_format_compares_plain_text() {
    assert_eq!("string".parse::<Format>().unwrap(), Format::String);
    assert_eq!(Format::String.as_str(), "string");
    assert!(equivalent(Format::String, "same text", "same text").unwrap());
    assert!(!equivalent(Format::String, "a", "b").unwrap());

    let result = diff_with_profile(Format::String, "a", "b", Profile::Default).unwrap();
    assert!(!result.equivalent);
    assert_eq!(result.differences.len(), 1);
    assert_eq!(result.differences[0].code, DiffCode::UnequalTextContents);
    assert_eq!(result.differences[0].dimension, Dimension::TextContent);

    // Comparison-only: no canonical form in either the JCS or the Ruby
    // formatter lane.
    assert!(matches!(
        canonical_form(Format::String, "x").unwrap_err(),
        Error::UnsupportedFormat(_)
    ));
    assert!(matches!(
        ruby_canonical_form(Format::String, "x").unwrap_err(),
        Error::UnsupportedFormat(_)
    ));
}

fn html_goldens() -> Value {
    let raw = read_fixture("html_conformance.json");
    serde_json::from_str(&raw).expect("html_conformance.json is valid JSON")
}

#[test]
fn html_canonical_goldens_match_ruby_canon() {
    assert_eq!("html".parse::<Format>().unwrap(), Format::Html);
    assert_eq!("html4".parse::<Format>().unwrap(), Format::Html4);
    assert_eq!("html5".parse::<Format>().unwrap(), Format::Html5);
    for (name, case) in html_goldens()["html_canon"].as_object().unwrap() {
        let input = case["input"].as_str().unwrap();
        let actual = canonical_form(Format::Html, input)
            .unwrap_or_else(|error| panic!("{name}: HTML canonicalization failed: {error}"));
        assert_eq!(
            actual,
            case["form"].as_str().unwrap(),
            "{name}: HTML canonical form"
        );
        assert_eq!(
            ruby_canonical_form(Format::Html, input).unwrap(),
            actual,
            "{name}: ruby_canonical_form agrees for HTML"
        );
        if name != "xhtml" {
            assert_eq!(
                canonical_form(Format::Html4, input).unwrap(),
                actual,
                "{name}: Html4 canonical form agrees for non-XHTML input"
            );
        }
    }
}

#[test]
fn html_equivalence_goldens_match_ruby_canon() {
    for (name, case) in html_goldens()["html_equivalence"].as_object().unwrap() {
        let first = case["a"].as_str().unwrap();
        let second = case["b"].as_str().unwrap();
        for (profile_name, expected) in case["results"].as_object().unwrap() {
            let profile = match profile_name.as_str() {
                "default" => Profile::Default,
                "strict" => Profile::Strict,
                "rendered" => Profile::Rendered,
                "spec_friendly" => Profile::SpecFriendly,
                "content_only" => Profile::ContentOnly,
                "html4" => Profile::Html4,
                "html5" => Profile::Html5,
                other => panic!("unknown HTML profile {other}"),
            };
            let actual = equivalent_with_profile(Format::Html, first, second, profile);
            if let Some(want) = expected.as_bool() {
                let actual =
                    actual.unwrap_or_else(|error| panic!("html/{name}/{profile_name}: {error}"));
                assert_eq!(actual, want, "html/{name}/{profile_name}: equivalence");
            } else {
                assert!(
                    actual.is_err(),
                    "html/{name}/{profile_name}: expected an error"
                );
            }
        }
    }
}
