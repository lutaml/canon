//! canon-rs — canonicalization, canonical digests, and equivalence
//! for XML, JSON, and YAML: the Rust port of the Ruby `canon`
//! contract.
//!
//! # Canonical forms
//!
//! * [`Format::Xml`] — Inclusive Canonical XML 1.1 (C14N) with
//!   whitespace-only character data dropped (Ruby Canon's `noblanks`
//!   parse policy), matching `Canon.digest_xml` byte-for-byte.
//! * [`Format::Json`] — RFC 8785 JSON Canonicalization Scheme (JCS),
//!   matching `Canon::Json::JCS`.
//! * [`Format::Yaml`] — deterministic key-sorted YAML matching
//!   `Canon::Formatters::YamlFormatter` (see the README for the
//!   matched subset).
//!
//! [`ruby_canonical_form`] / [`ruby_canonical_digest`] expose exact
//! `Canon.format` / `Canon.digest` parity for all three formats
//! (including Ruby's sorted pretty JSON formatter for JSON).

mod compare;
mod error;
mod format;
mod html;
mod json;
mod util;
mod xml;
mod yaml;

pub use compare::{
    AttributeOrder, AttributeValues, CommentsBehavior, CompareOptions, ComparisonResult,
    CustomMatchOptions, DiffCode, DiffValue, Difference, Dimension, ElementPosition,
    JsonMatchOptions, KeyOrderBehavior, NamespacePrefix, Profile, ProfileDefinition, TextBehavior,
    XmlMatchOptions, YamlMatchOptions,
};
pub use error::{Error, Result};
pub use format::Format;
pub use json::{JsonNumber, JsonValue};
pub use yaml::YamlValue;

/// Options controlling canonicalization.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CanonicalizeOptions {
    /// XML only: include comment nodes in the canonical form. The
    /// default (`false`) drops comments — the canonical digest shape.
    pub with_comments: bool,
}

impl CanonicalizeOptions {
    /// Options with comments retained.
    #[must_use]
    pub const fn with_comments() -> Self {
        CanonicalizeOptions {
            with_comments: true,
        }
    }
}

/// Returns the canonical form of `content` in `format`.
///
/// # Errors
///
/// Returns a typed [`Error`] for malformed input or refusals.
pub fn canonical_form(format: Format, content: &str) -> Result<String> {
    canonical_form_with(format, content, &CanonicalizeOptions::default())
}

/// Returns the canonical form of `content` with explicit options.
///
/// # Errors
///
/// Returns a typed [`Error`] for malformed input or refusals.
pub fn canonical_form_with(
    format: Format,
    content: &str,
    options: &CanonicalizeOptions,
) -> Result<String> {
    match format {
        Format::Xml => xml::canonicalize(content, options.with_comments),
        Format::Json => json::jcs_canonicalize(content),
        Format::Yaml => yaml::canonical_form(content),
        Format::Html | Format::Html4 | Format::Html5 => html::canonical_form(content, format),
        Format::String => Err(Error::UnsupportedFormat(
            "string is a comparison-only format with no canonical form".to_string(),
        )),
    }
}

/// Returns the canonical form as UTF-8 bytes.
///
/// # Errors
///
/// Returns a typed [`Error`] for malformed input or refusals.
pub fn canonical_bytes(format: Format, content: &str) -> Result<Vec<u8>> {
    Ok(canonical_form(format, content)?.into_bytes())
}

/// Lowercase SHA-256 hex digest of the canonical form.
///
/// For XML this matches Ruby `Canon.digest_xml`; for YAML it matches
/// `Canon.digest_yaml`; for JSON it is the digest of the RFC 8785 JCS
/// form (see [`ruby_canonical_digest`] for Ruby's formatter digest).
///
/// # Errors
///
/// Returns a typed [`Error`] for malformed input or refusals.
pub fn canonical_digest(format: Format, content: &str) -> Result<String> {
    let canonical = canonical_form(format, content)?;
    Ok(util::sha256_hex(canonical.as_bytes()))
}

/// Ruby `Canon.format(content, format)` parity.
///
/// XML returns C14N (comments dropped); YAML returns the key-sorted
/// canonical YAML; JSON returns Ruby's sorted `JSON.pretty_generate`
/// form (distinct from RFC 8785 JCS).
///
/// # Errors
///
/// Returns a typed [`Error`] for malformed input or refusals.
pub fn ruby_canonical_form(format: Format, content: &str) -> Result<String> {
    match format {
        Format::Xml => xml::canonicalize(content, false),
        Format::Json => json::canon_form_formatter(content),
        Format::Yaml => yaml::canonical_form(content),
        Format::Html | Format::Html4 | Format::Html5 => html::canonical_form(content, format),
        Format::String => Err(Error::UnsupportedFormat(
            "string is a comparison-only format with no canonical form".to_string(),
        )),
    }
}

/// Ruby `Canon.digest(content, format)` parity: lowercase SHA-256 hex
/// of [`ruby_canonical_form`].
///
/// # Errors
///
/// Returns a typed [`Error`] for malformed input or refusals.
pub fn ruby_canonical_digest(format: Format, content: &str) -> Result<String> {
    let canonical = ruby_canonical_form(format, content)?;
    Ok(util::sha256_hex(canonical.as_bytes()))
}

/// RFC 8785 JCS canonicalization of JSON text (mirrors
/// `Canon::Json::JCS.canonicalize`).
///
/// # Errors
///
/// Returns a typed [`Error`] for malformed input, duplicate keys,
/// lone surrogates, integers beyond 2^53, or non-finite numbers.
pub fn jcs_canonicalize(content: &str) -> Result<String> {
    json::jcs_canonicalize(content)
}

/// RFC 8785 JCS serialization of an already-parsed [`JsonValue`].
///
/// # Errors
///
/// Returns [`Error::JcsIntegerOutOfRange`],
/// [`Error::JcsNonFiniteNumber`], or [`Error::JsonDuplicateKey`].
pub fn jcs_serialize(value: &JsonValue) -> Result<String> {
    json::jcs_serialize(value)
}

/// Parses JSON text into a [`JsonValue`].
///
/// # Errors
///
/// Returns [`Error::JsonParse`] or [`Error::JsonDuplicateKey`].
pub fn parse_json(content: &str) -> Result<JsonValue> {
    json::parse(content)
}

/// Parses YAML text into a [`YamlValue`].
///
/// # Errors
///
/// Returns [`Error::YamlParse`] or [`Error::YamlUnsupported`].
pub fn parse_yaml(content: &str) -> Result<YamlValue> {
    yaml::parse(content)
}

/// True when `first` and `second` are equivalent under the format's
/// default profile.
///
/// # Errors
///
/// Returns a typed [`Error`] for malformed input.
pub fn equivalent(format: Format, first: &str, second: &str) -> Result<bool> {
    equivalent_with_options(format, first, second, &CompareOptions::default())
}

/// True when `first` and `second` are equivalent under `profile`.
///
/// # Errors
///
/// Returns a typed [`Error`] for malformed input or an unsupported
/// profile.
pub fn equivalent_with_profile(
    format: Format,
    first: &str,
    second: &str,
    profile: Profile,
) -> Result<bool> {
    equivalent_with_options(format, first, second, &CompareOptions::new(profile))
}

/// True when `first` and `second` are equivalent under `options`.
///
/// # Errors
///
/// Returns a typed [`Error`] for malformed input or an unsupported
/// profile.
pub fn equivalent_with_options(
    format: Format,
    first: &str,
    second: &str,
    options: &CompareOptions,
) -> Result<bool> {
    Ok(diff_with_options(format, first, second, options)?.equivalent)
}

/// Structured comparison result under the format's default profile.
///
/// # Errors
///
/// Returns a typed [`Error`] for malformed input.
pub fn diff(format: Format, first: &str, second: &str) -> Result<ComparisonResult> {
    diff_with_options(format, first, second, &CompareOptions::default())
}

/// Structured comparison result under `profile`.
///
/// # Errors
///
/// Returns a typed [`Error`] for malformed input or an unsupported
/// profile.
pub fn diff_with_profile(
    format: Format,
    first: &str,
    second: &str,
    profile: Profile,
) -> Result<ComparisonResult> {
    diff_with_options(format, first, second, &CompareOptions::new(profile))
}

/// Structured comparison result under `options` (alias of [`diff_with_options`]).
///
/// # Errors
///
/// Returns a typed [`Error`] for malformed input or an unsupported
/// profile.
pub fn equivalent_with_diff(
    format: Format,
    first: &str,
    second: &str,
    options: &CompareOptions,
) -> Result<ComparisonResult> {
    diff_with_options(format, first, second, options)
}

/// Structured comparison result under `options`.
///
/// # Errors
///
/// Returns a typed [`Error`] for malformed input or an unsupported
/// profile.
pub fn diff_with_options(
    format: Format,
    first: &str,
    second: &str,
    options: &CompareOptions,
) -> Result<ComparisonResult> {
    match format {
        Format::Xml => {
            let result = match options.custom {
                Some(CustomMatchOptions::Xml(xml_options)) => {
                    xml::compare_with_options(first, second, &xml_options)?
                }
                _ => xml::compare_with(first, second, options.profile)?,
            };
            Ok(ComparisonResult {
                format,
                profile: options.profile,
                profile_definition: None,
                differences: result.differences,
                equivalent: result.equivalent,
            })
        }
        Format::Json => {
            let result = match options.custom {
                Some(CustomMatchOptions::Json(json_options)) => {
                    json::compare_with_options(first, second, &json_options)?
                }
                _ => json::compare_with(first, second, options.profile)?,
            };
            Ok(ComparisonResult {
                format,
                profile: options.profile,
                profile_definition: None,
                differences: result.differences,
                equivalent: result.equivalent,
            })
        }
        Format::Yaml => {
            let result = match options.custom {
                Some(CustomMatchOptions::Yaml(yaml_options)) => {
                    yaml::compare_with_options(first, second, &yaml_options)?
                }
                _ => yaml::compare_with(first, second, options.profile)?,
            };
            Ok(ComparisonResult {
                format,
                profile: options.profile,
                profile_definition: None,
                differences: result.differences,
                equivalent: result.equivalent,
            })
        }
        Format::String => Ok(string_comparison(format, first, second, options.profile)),
        Format::Html | Format::Html4 | Format::Html5 => {
            let result = match options.custom {
                Some(CustomMatchOptions::Xml(xml_options)) => {
                    html::compare_with_options(first, second, &xml_options)?
                }
                _ => html::compare_with(first, second, options.profile)?,
            };
            Ok(ComparisonResult {
                format,
                profile: options.profile,
                profile_definition: None,
                differences: result.differences,
                equivalent: result.equivalent,
            })
        }
    }
}

fn string_comparison(
    format: Format,
    first: &str,
    second: &str,
    profile: Profile,
) -> ComparisonResult {
    let equivalent = first == second;
    let differences = if equivalent {
        Vec::new()
    } else {
        vec![Difference {
            path: String::new(),
            dimension: Dimension::TextContent,
            code: DiffCode::UnequalTextContents,
            reason: "strings differ".to_string(),
            value_a: Some(DiffValue::String(first.to_string())),
            value_b: Some(DiffValue::String(second.to_string())),
            normative: true,
        }]
    };
    ComparisonResult {
        format,
        profile,
        profile_definition: None,
        differences,
        equivalent,
    }
}

/// Structured comparison under custom per-dimension match options
/// (Ruby Canon's `match:` hash).
///
/// # Errors
///
/// Returns a typed [`Error`] for malformed input.
pub fn diff_with_match_options(
    format: Format,
    first: &str,
    second: &str,
    options: &CustomMatchOptions,
) -> Result<ComparisonResult> {
    diff_with_options(
        format,
        first,
        second,
        &CompareOptions::default().with_custom(*options),
    )
}

/// True when the two documents are equivalent under custom
/// per-dimension match options.
///
/// # Errors
///
/// Returns a typed [`Error`] for malformed input.
pub fn equivalent_with_match_options(
    format: Format,
    first: &str,
    second: &str,
    options: &CustomMatchOptions,
) -> Result<bool> {
    Ok(diff_with_match_options(format, first, second, options)?.equivalent)
}

/// Compares two documents, returning an incompatibility error if
/// callers explicitly supply mismatched formats.
///
/// # Errors
///
/// Returns [`Error::CompareFormatMismatch`] when the format hints
/// differ.
pub fn compare(
    format_a: Format,
    first: &str,
    format_b: Format,
    second: &str,
    options: &CompareOptions,
) -> Result<ComparisonResult> {
    if format_a != format_b {
        return Err(Error::CompareFormatMismatch {
            first: format_a,
            second: format_b,
        });
    }
    diff_with_options(format_a, first, second, options)
}
