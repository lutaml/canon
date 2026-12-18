//! RFC 8785 — the I-JSON Canonicalization Scheme (JCS), matching
//! Ruby `Canon::Json::JCS` semantics.

use crate::error::{Error, Result};
use crate::json::parser;
use crate::json::{JsonNumber, JsonValue};
use crate::util::shortest_digits;

/// Canonicalizes JSON text to its RFC 8785 JCS form.
///
/// # Errors
///
/// Returns [`Error::JsonParse`] for malformed input (including
/// duplicate keys and lone surrogates), [`Error::JcsIntegerOutOfRange`]
/// for integers beyond the IEEE 754 double exact-integer range, and
/// [`Error::JcsNonFiniteNumber`] for non-finite numbers.
pub fn canonicalize(json: &str) -> Result<String> {
    let value = parser::parse(json)?;
    serialize(&value)
}

/// Serializes a [`JsonValue`] to its RFC 8785 JCS canonical form.
///
/// # Errors
///
/// Returns [`Error::JcsIntegerOutOfRange`] for `2^53 < |n|` integers,
/// [`Error::JcsNonFiniteNumber`] for NaN/infinities, and
/// [`Error::JsonDuplicateKey`] if an object repeats a key.
pub fn serialize(value: &JsonValue) -> Result<String> {
    let mut out = String::new();
    write_value(value, &mut out)?;
    Ok(out)
}

fn write_value(value: &JsonValue, out: &mut String) -> Result<()> {
    match value {
        JsonValue::Null => out.push_str("null"),
        JsonValue::Bool(true) => out.push_str("true"),
        JsonValue::Bool(false) => out.push_str("false"),
        JsonValue::Number(number) => write_number(number, out)?,
        JsonValue::String(text) => write_string(text, out),
        JsonValue::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_value(item, out)?;
            }
            out.push(']');
        }
        JsonValue::Object(entries) => write_object(entries, out)?,
    }
    Ok(())
}

fn write_object(entries: &[(String, JsonValue)], out: &mut String) -> Result<()> {
    for (index, (key, _)) in entries.iter().enumerate() {
        if entries[..index].iter().any(|(existing, _)| existing == key) {
            return Err(Error::JsonDuplicateKey(key.clone()));
        }
    }
    let mut sorted: Vec<&(String, JsonValue)> = entries.iter().collect();
    sorted.sort_by_key(|entry| utf16_code_units(&entry.0));
    out.push('{');
    for (index, (key, value)) in sorted.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        write_string(key, out);
        out.push(':');
        write_value(value, out)?;
    }
    out.push('}');
    Ok(())
}

fn write_number(number: &JsonNumber, out: &mut String) -> Result<()> {
    match number {
        JsonNumber::Int(value) => {
            if value.unsigned_abs() > 9_007_199_254_740_992 {
                return Err(Error::JcsIntegerOutOfRange(value.to_string()));
            }
            out.push_str(&value.to_string());
        }
        JsonNumber::Float(value) => {
            out.push_str(&es6_number(*value)?);
        }
    }
    Ok(())
}

/// RFC 8785 §3.2.2.2 — the `JSON.stringify` escaping set: short
/// forms for `\b \t \n \f \r`, two-hex lowercase `\u00xx` for the
/// remaining C0 controls, `\"` and `\\`; every other code point is
/// emitted verbatim as UTF-8 (DEL U+007F is NOT escaped).
fn write_string(string: &str, out: &mut String) {
    out.push('"');
    for c in string.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{000c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 => {
                use std::fmt::Write as _;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// RFC 8785 §3.2.3: keys sort by their UTF-16 code units (the
/// ECMAScript array sort).
fn utf16_code_units(string: &str) -> Vec<u16> {
    string.encode_utf16().collect()
}

/// ECMA-262 `Number::toString` (the `JSON.stringify` number shape).
fn es6_number(value: f64) -> Result<String> {
    if value.is_nan() || value.is_infinite() {
        return Err(Error::JcsNonFiniteNumber);
    }
    if value == 0.0 {
        return Ok("0".to_string());
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    let (digits, exponent) = shortest_digits(value.abs());
    let digit_count = digits.len() as i32;
    let k = exponent + 1;
    Ok(format!("{sign}{}", format_digits(&digits, digit_count, k)))
}

fn format_digits(digits: &str, n: i32, k: i32) -> String {
    if k <= 0 {
        if k <= -6 {
            return exp_form(digits, k);
        }
        let mut out = String::from("0.");
        for _ in 0..(-k) {
            out.push('0');
        }
        out.push_str(digits);
        out
    } else if k >= n {
        if k == n {
            return digits.to_string();
        }
        if k > 21 {
            return exp_form(digits, k);
        }
        let mut out = digits.to_string();
        for _ in 0..(k - n) {
            out.push('0');
        }
        out
    } else {
        let (head, tail) = digits.split_at(k as usize);
        format!("{head}.{tail}")
    }
}

fn exp_form(digits: &str, k: i32) -> String {
    let mantissa = if digits.len() == 1 {
        digits.to_string()
    } else {
        let (head, tail) = digits.split_at(1);
        format!("{head}.{tail}")
    };
    let e = k - 1;
    if e < 0 {
        format!("{mantissa}e-{}", e.abs())
    } else {
        format!("{mantissa}e+{e}")
    }
}
