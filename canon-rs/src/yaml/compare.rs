//! YAML comparison oracle and structured diff matching Ruby Canon's
//! `YamlComparator` / internal `RubyObjectComparator`.

use crate::compare::{
    DiffCode, DiffValue, Difference, Dimension, KeyOrderBehavior, Profile, YamlMatchOptions,
};
use crate::error::Result;
use crate::yaml::{parser, YamlValue};

/// Outcome of comparing two YAML value trees.
#[derive(Debug, Clone, PartialEq)]
pub struct YamlComparison {
    /// Structured differences.
    pub differences: Vec<Difference>,
    /// True when no normative difference exists.
    pub equivalent: bool,
}

/// Compares two YAML documents under the given profile.
///
/// # Errors
///
/// Returns parse errors when either document is malformed, and
/// [`Error::UnsupportedProfile`] for profiles YAML does not define
/// (`Rendered`).
pub fn compare_with(first: &str, second: &str, profile: Profile) -> Result<YamlComparison> {
    compare_with_options(first, second, &YamlMatchOptions::from_profile(profile)?)
}

/// Compares two YAML documents under explicit per-dimension match
/// options.
///
/// # Errors
///
/// Returns parse errors when either document is malformed.
pub fn compare_with_options(
    first: &str,
    second: &str,
    options: &YamlMatchOptions,
) -> Result<YamlComparison> {
    let strict_key_order = options.key_order == KeyOrderBehavior::Strict;
    let a = parser::parse(&crate::util::normalize_line_endings(first))?;
    let b = parser::parse(&crate::util::normalize_line_endings(second))?;
    Ok(compare(&a, &b, strict_key_order))
}

/// Compares two parsed YAML value trees.
#[must_use]
pub fn compare(first: &YamlValue, second: &YamlValue, strict_key_order: bool) -> YamlComparison {
    let mut differences = Vec::new();
    let equivalent = compare_values(first, second, "", strict_key_order, &mut differences);
    YamlComparison {
        differences,
        equivalent,
    }
}

fn keys_equal(a: &YamlValue, b: &YamlValue) -> bool {
    a == b
}

/// Ruby value equality (`==`): numeric cross-class equality for
/// values, order-insensitive mappings with `eql?` key identity.
fn ruby_eq(a: &YamlValue, b: &YamlValue) -> bool {
    match (a, b) {
        (YamlValue::Null, YamlValue::Null) => true,
        (YamlValue::Bool(x), YamlValue::Bool(y)) => x == y,
        (YamlValue::Int(x), YamlValue::Int(y)) => x == y,
        (YamlValue::Float(x), YamlValue::Float(y)) => x == y,
        (YamlValue::Int(x), YamlValue::Float(y)) => (*x as f64) == *y,
        (YamlValue::Float(x), YamlValue::Int(y)) => *x == (*y as f64),
        (YamlValue::String(x), YamlValue::String(y)) => x == y,
        (YamlValue::Date(x), YamlValue::Date(y)) => x == y,
        (YamlValue::Symbol(x), YamlValue::Symbol(y)) => x == y,
        (YamlValue::Sequence(x), YamlValue::Sequence(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(m, n)| ruby_eq(m, n))
        }
        (YamlValue::Mapping(x), YamlValue::Mapping(y)) => {
            x.len() == y.len()
                && x.iter().all(|(key, value)| {
                    y.iter()
                        .find(|(other_key, _)| keys_equal(other_key, key))
                        .is_some_and(|(_, other_value)| ruby_eq(value, other_value))
                })
        }
        _ => false,
    }
}

/// Ruby `deep_equal?`: `==` plus identical mapping key order.
fn deep_equal(a: &YamlValue, b: &YamlValue) -> bool {
    if !ruby_eq(a, b) {
        return false;
    }
    match (a, b) {
        (YamlValue::Mapping(x), YamlValue::Mapping(y)) => x
            .iter()
            .map(|(k, _)| k)
            .zip(y.iter().map(|(k, _)| k))
            .all(|(m, n)| keys_equal(m, n)),
        _ => true,
    }
}

fn same_type(a: &YamlValue, b: &YamlValue) -> bool {
    matches!(
        (a, b),
        (YamlValue::Null, YamlValue::Null)
            | (YamlValue::Bool(_), YamlValue::Bool(_))
            | (YamlValue::Int(_), YamlValue::Int(_))
            | (YamlValue::Float(_), YamlValue::Float(_))
            | (YamlValue::String(_), YamlValue::String(_))
            | (YamlValue::Date(_), YamlValue::Date(_))
            | (YamlValue::Symbol(_), YamlValue::Symbol(_))
            | (YamlValue::Sequence(_), YamlValue::Sequence(_))
            | (YamlValue::Mapping(_), YamlValue::Mapping(_))
    )
}

fn push_diff(
    differences: &mut Vec<Difference>,
    path: String,
    code: DiffCode,
    reason: String,
    value_a: Option<&YamlValue>,
    value_b: Option<&YamlValue>,
) {
    differences.push(Difference {
        path,
        dimension: if code == DiffCode::UnequalHashKeyOrder {
            Dimension::KeyOrder
        } else {
            Dimension::Value
        },
        code,
        reason,
        value_a: value_a.map(DiffValue::from_yaml),
        value_b: value_b.map(DiffValue::from_yaml),
        normative: true,
    });
}

fn child_path(path: &str, key: &YamlValue) -> String {
    let key_text = key.ruby_to_s();
    if path.is_empty() {
        key_text
    } else {
        format!("{path}.{key_text}")
    }
}

fn mapping_entries(value: &YamlValue) -> &[(YamlValue, YamlValue)] {
    match value {
        YamlValue::Mapping(entries) => entries,
        _ => &[],
    }
}

fn mapping_has_key(entries: &[(YamlValue, YamlValue)], key: &YamlValue) -> bool {
    entries
        .iter()
        .any(|(existing, _)| keys_equal(existing, key))
}

fn mapping_lookup<'a>(
    entries: &'a [(YamlValue, YamlValue)],
    key: &YamlValue,
) -> Option<&'a YamlValue> {
    entries
        .iter()
        .find(|(existing, _)| keys_equal(existing, key))
        .map(|(_, value)| value)
}

fn compare_values(
    a: &YamlValue,
    b: &YamlValue,
    path: &str,
    strict_key_order: bool,
    differences: &mut Vec<Difference>,
) -> bool {
    if !same_type(a, b) {
        push_diff(
            differences,
            path.to_string(),
            DiffCode::UnequalTypes,
            format!("types differ: {} vs {}", a.inspect_ruby(), b.inspect_ruby()),
            Some(a),
            Some(b),
        );
        return false;
    }
    match (a, b) {
        (YamlValue::Mapping(_), YamlValue::Mapping(_)) => {
            compare_mappings(a, b, path, strict_key_order, differences)
        }
        (YamlValue::Sequence(x), YamlValue::Sequence(y)) => {
            if x.len() != y.len() {
                push_diff(
                    differences,
                    path.to_string(),
                    DiffCode::UnequalArrayLengths,
                    format!("array lengths differ: {} vs {}", x.len(), y.len()),
                    Some(a),
                    Some(b),
                );
                return false;
            }
            let mut all_equivalent = true;
            for (index, (left, right)) in x.iter().zip(y).enumerate() {
                if deep_equal(left, right) {
                    continue;
                }
                let element_path = format!("{path}[{index}]");
                if !compare_values(left, right, &element_path, strict_key_order, differences) {
                    all_equivalent = false;
                }
            }
            all_equivalent
        }
        _ => {
            if deep_equal(a, b) {
                true
            } else {
                push_diff(
                    differences,
                    path.to_string(),
                    DiffCode::UnequalPrimitives,
                    format!(
                        "primitives differ: {} vs {}",
                        a.inspect_ruby(),
                        b.inspect_ruby()
                    ),
                    Some(a),
                    Some(b),
                );
                false
            }
        }
    }
}

fn compare_mappings(
    a: &YamlValue,
    b: &YamlValue,
    path: &str,
    strict_key_order: bool,
    differences: &mut Vec<Difference>,
) -> bool {
    let entries_a = mapping_entries(a);
    let entries_b = mapping_entries(b);

    let mut keys1: Vec<YamlValue> = entries_a.iter().map(|(k, _)| k.clone()).collect();
    let mut keys2: Vec<YamlValue> = entries_b.iter().map(|(k, _)| k.clone()).collect();

    if !strict_key_order {
        keys1.sort_by_key(YamlValue::ruby_to_s);
        keys2.sort_by_key(YamlValue::ruby_to_s);
    } else if keys1 != keys2 {
        let mut sorted1 = keys1.clone();
        let mut sorted2 = keys2.clone();
        sorted1.sort_by_key(YamlValue::ruby_to_s);
        sorted2.sort_by_key(YamlValue::ruby_to_s);
        if sorted1 == sorted2 {
            let order_path = if path.is_empty() {
                "(key order)".to_string()
            } else {
                format!("{path}.(key order)")
            };
            let keys_diff_a = YamlValue::Sequence(keys1.clone());
            let keys_diff_b = YamlValue::Sequence(keys2.clone());
            push_diff(
                differences,
                order_path,
                DiffCode::UnequalHashKeyOrder,
                "hash key order differs".to_string(),
                Some(&keys_diff_a),
                Some(&keys_diff_b),
            );
            return false;
        }
    }

    let missing_in_second: Vec<YamlValue> = keys1
        .iter()
        .filter(|key| !mapping_has_key(entries_b, key))
        .cloned()
        .collect();
    let missing_in_first: Vec<YamlValue> = keys2
        .iter()
        .filter(|key| !mapping_has_key(entries_a, key))
        .cloned()
        .collect();

    for key in &missing_in_second {
        let key_path = child_path(path, key);
        let value_a = mapping_lookup(entries_a, key);
        push_diff(
            differences,
            key_path,
            DiffCode::MissingHashKey,
            format!("missing hash key: {}", key.ruby_to_s()),
            value_a,
            None,
        );
    }
    for key in &missing_in_first {
        let key_path = child_path(path, key);
        let value_b = mapping_lookup(entries_b, key);
        push_diff(
            differences,
            key_path,
            DiffCode::MissingHashKey,
            format!("missing hash key: {}", key.ruby_to_s()),
            None,
            value_b,
        );
    }

    let has_missing = !missing_in_second.is_empty() || !missing_in_first.is_empty();
    let common_keys: Vec<YamlValue> = keys1
        .iter()
        .filter(|key| mapping_has_key(entries_b, key))
        .cloned()
        .collect();

    let mut all_equivalent = true;
    for key in &common_keys {
        let value1 = mapping_lookup(entries_a, key).expect("common key in first mapping");
        let value2 = mapping_lookup(entries_b, key).expect("common key in second mapping");
        if deep_equal(value1, value2) {
            continue;
        }
        let key_path = child_path(path, key);
        if !compare_values(value1, value2, &key_path, strict_key_order, differences) {
            all_equivalent = false;
        }
    }
    if has_missing {
        false
    } else {
        all_equivalent
    }
}
