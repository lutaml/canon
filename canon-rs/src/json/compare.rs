//! JSON comparison oracle and structured value-tree diff matching
//! Ruby Canon's DOM comparator (`JsonComparator` / internal
//! `RubyObjectComparator`).

use crate::compare::{
    DiffCode, DiffValue, Difference, Dimension, JsonMatchOptions, KeyOrderBehavior, Profile,
};
use crate::error::Result;
use crate::json::parser;
use crate::json::{JsonNumber, JsonValue};

/// Outcome of comparing two JSON value trees.
#[derive(Debug, Clone, PartialEq)]
pub struct JsonComparison {
    /// Structured differences (each carries its Ruby diff code).
    pub differences: Vec<Difference>,
    /// True when no normative difference exists.
    pub equivalent: bool,
}

/// Compares two JSON documents under the given profile.
///
/// # Errors
///
/// Returns parse errors when either document is malformed, and
/// [`Error::UnsupportedProfile`] for profiles JSON does not define
/// (`Rendered`).
pub fn compare_with(first: &str, second: &str, profile: Profile) -> Result<JsonComparison> {
    compare_with_options(first, second, &JsonMatchOptions::from_profile(profile)?)
}

/// Compares two JSON documents under explicit per-dimension match
/// options.
///
/// # Errors
///
/// Returns parse errors when either document is malformed.
pub fn compare_with_options(
    first: &str,
    second: &str,
    options: &JsonMatchOptions,
) -> Result<JsonComparison> {
    let strict_key_order = options.key_order == KeyOrderBehavior::Strict;
    let a = parser::parse(first)?;
    let b = parser::parse(second)?;
    Ok(compare(&a, &b, strict_key_order))
}

/// Compares two parsed JSON value trees.
#[must_use]
pub fn compare(first: &JsonValue, second: &JsonValue, strict_key_order: bool) -> JsonComparison {
    let mut differences = Vec::new();
    let equivalent = compare_values(first, second, "", strict_key_order, &mut differences);
    JsonComparison {
        differences,
        equivalent,
    }
}

/// Ruby value equality (`==`): numeric cross-class equality is true
/// for values (Integer == Float), and objects compare order-insensitively.
fn ruby_eq(a: &JsonValue, b: &JsonValue) -> bool {
    match (a, b) {
        (JsonValue::Null, JsonValue::Null) => true,
        (JsonValue::Bool(x), JsonValue::Bool(y)) => x == y,
        (JsonValue::Number(JsonNumber::Int(x)), JsonValue::Number(JsonNumber::Int(y))) => x == y,
        (JsonValue::Number(JsonNumber::Float(x)), JsonValue::Number(JsonNumber::Float(y))) => {
            x == y
        }
        (JsonValue::Number(x), JsonValue::Number(y)) => {
            let xf = x.as_f64();
            let yf = y.as_f64();
            xf == yf
        }
        (JsonValue::String(x), JsonValue::String(y)) => x == y,
        (JsonValue::Array(x), JsonValue::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(m, n)| ruby_eq(m, n))
        }
        (JsonValue::Object(x), JsonValue::Object(y)) => {
            x.len() == y.len()
                && x.iter().all(|(key, value)| {
                    y.iter()
                        .find(|(other_key, _)| other_key == key)
                        .is_some_and(|(_, other_value)| ruby_eq(value, other_value))
                })
        }
        _ => false,
    }
}

/// Ruby `deep_equal?`: `==` plus identical key order for objects.
fn deep_equal(a: &JsonValue, b: &JsonValue) -> bool {
    if !ruby_eq(a, b) {
        return false;
    }
    match (a, b) {
        (JsonValue::Object(x), JsonValue::Object(y)) => {
            x.iter().map(|(k, _)| k).eq(y.iter().map(|(k, _)| k))
        }
        _ => true,
    }
}

fn same_type(a: &JsonValue, b: &JsonValue) -> bool {
    matches!(
        (a, b),
        (JsonValue::Null, JsonValue::Null)
            | (JsonValue::Bool(_), JsonValue::Bool(_))
            | (JsonValue::String(_), JsonValue::String(_))
            | (JsonValue::Array(_), JsonValue::Array(_))
            | (JsonValue::Object(_), JsonValue::Object(_))
            | (
                JsonValue::Number(JsonNumber::Int(_)),
                JsonValue::Number(JsonNumber::Int(_))
            )
            | (
                JsonValue::Number(JsonNumber::Float(_)),
                JsonValue::Number(JsonNumber::Float(_))
            )
    )
}

fn push_diff(
    differences: &mut Vec<Difference>,
    path: String,
    code: DiffCode,
    reason: String,
    value_a: Option<&JsonValue>,
    value_b: Option<&JsonValue>,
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
        value_a: value_a.map(DiffValue::from_json),
        value_b: value_b.map(DiffValue::from_json),
        normative: true,
    });
}

fn child_path(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_string()
    } else {
        format!("{path}.{key}")
    }
}

fn object_entries(value: &JsonValue) -> &[(String, JsonValue)] {
    match value {
        JsonValue::Object(entries) => entries,
        _ => &[],
    }
}

fn compare_values(
    a: &JsonValue,
    b: &JsonValue,
    path: &str,
    strict_key_order: bool,
    differences: &mut Vec<Difference>,
) -> bool {
    // Ruby compare_objects: class mismatch is UNEQUAL_TYPES (Integer
    // and Float are different classes; children are pre-filtered by
    // deep_equal? at the container level).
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
        (JsonValue::Object(_), JsonValue::Object(_)) => {
            compare_objects(a, b, path, strict_key_order, differences)
        }
        (JsonValue::Array(x), JsonValue::Array(y)) => {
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
        (JsonValue::Number(JsonNumber::Float(x)), JsonValue::Number(JsonNumber::Float(y))) => {
            if x == y {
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
        (JsonValue::Number(JsonNumber::Int(x)), JsonValue::Number(JsonNumber::Int(y))) => {
            if x == y {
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

fn compare_objects(
    a: &JsonValue,
    b: &JsonValue,
    path: &str,
    strict_key_order: bool,
    differences: &mut Vec<Difference>,
) -> bool {
    let entries_a = object_entries(a);
    let entries_b = object_entries(b);

    let mut keys1: Vec<&str> = entries_a.iter().map(|(k, _)| k.as_str()).collect();
    let mut keys2: Vec<&str> = entries_b.iter().map(|(k, _)| k.as_str()).collect();

    if !strict_key_order {
        keys1.sort_unstable();
        keys2.sort_unstable();
    } else if keys1 != keys2 {
        let mut sorted1 = keys1.clone();
        let mut sorted2 = keys2.clone();
        sorted1.sort_unstable();
        sorted2.sort_unstable();
        if sorted1 == sorted2 {
            let order_path = if path.is_empty() {
                "(key order)".to_string()
            } else {
                format!("{path}.(key order)")
            };
            let keys_diff_a = JsonValue::Array(
                keys1
                    .iter()
                    .map(|k| JsonValue::String((*k).to_string()))
                    .collect(),
            );
            let keys_diff_b = JsonValue::Array(
                keys2
                    .iter()
                    .map(|k| JsonValue::String((*k).to_string()))
                    .collect(),
            );
            push_diff(
                differences,
                order_path,
                DiffCode::UnequalHashKeyOrder,
                format!(
                    "hash key order differs: {} vs {}",
                    keys1.join(","),
                    keys2.join(",")
                ),
                Some(&keys_diff_a),
                Some(&keys_diff_b),
            );
            return false;
        }
    }

    let missing_in_second: Vec<&str> = keys1
        .iter()
        .copied()
        .filter(|key| !keys2.contains(key))
        .collect();
    let missing_in_first: Vec<&str> = keys2
        .iter()
        .copied()
        .filter(|key| !keys1.contains(key))
        .collect();

    for key in &missing_in_second {
        let key_path = child_path(path, key);
        let value_a = entries_a.iter().find(|(k, _)| k == key).map(|(_, v)| v);
        push_diff(
            differences,
            key_path,
            DiffCode::MissingHashKey,
            format!("missing hash key: {key}"),
            value_a,
            None,
        );
    }
    for key in &missing_in_first {
        let key_path = child_path(path, key);
        let value_b = entries_b.iter().find(|(k, _)| k == key).map(|(_, v)| v);
        push_diff(
            differences,
            key_path,
            DiffCode::MissingHashKey,
            format!("missing hash key: {key}"),
            None,
            value_b,
        );
    }

    let has_missing = !missing_in_second.is_empty() || !missing_in_first.is_empty();
    let common_keys: Vec<&str> = keys1
        .iter()
        .copied()
        .filter(|key| keys2.contains(key))
        .collect();

    let mut all_equivalent = true;
    for key in common_keys {
        let value1 = entries_a
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
            .expect("common key exists in first object");
        let value2 = entries_b
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
            .expect("common key exists in second object");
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
