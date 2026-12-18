//! Ruby `Canon::Formatters::JsonFormatter` parity: keys sorted with
//! Ruby's codepoint string order and `JSON.pretty_generate` output
//! (2-space indent, no trailing newline).

use crate::error::Result;
use crate::json::parser;
use crate::json::{JsonNumber, JsonValue};
use crate::util::ruby_json_float;

/// Formats JSON exactly like Ruby `Canon.format(content, :json)`
/// (sorted keys + `JSON.pretty_generate`). This is the form Ruby's
/// `Canon.digest_json` hashes; it is distinct from RFC 8785 JCS.
///
/// # Errors
///
/// Returns parse errors for malformed/duplicate-key JSON, and
/// [`crate::Error::JsonNumberOutOfRange`] when a float is non-finite
/// (Ruby's `JSON::GeneratorError` equivalent).
pub fn canonical_form(json: &str) -> Result<String> {
    let value = parser::parse(json)?;
    let sorted = sort_keys(&value);
    let mut out = String::new();
    write_pretty(&sorted, 0, &mut out)?;
    Ok(out)
}

fn sort_keys(value: &JsonValue) -> JsonValue {
    match value {
        JsonValue::Object(entries) => {
            let mut sorted: Vec<(String, JsonValue)> = entries
                .iter()
                .map(|(k, v)| (k.clone(), sort_keys(v)))
                .collect();
            sorted.sort_by(|a, b| a.0.cmp(&b.0));
            JsonValue::Object(sorted)
        }
        JsonValue::Array(items) => JsonValue::Array(items.iter().map(sort_keys).collect()),
        other => other.clone(),
    }
}

fn write_pretty(value: &JsonValue, indent: usize, out: &mut String) -> Result<()> {
    match value {
        JsonValue::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return Ok(());
            }
            out.push_str("[\n");
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push_str(",\n");
                }
                push_indent(out, indent + 2);
                write_pretty(item, indent + 2, out)?;
            }
            out.push('\n');
            push_indent(out, indent);
            out.push(']');
        }
        JsonValue::Object(entries) => {
            if entries.is_empty() {
                out.push_str("{}");
                return Ok(());
            }
            out.push_str("{\n");
            for (index, (key, item)) in entries.iter().enumerate() {
                if index > 0 {
                    out.push_str(",\n");
                }
                push_indent(out, indent + 2);
                write_string(key, out);
                out.push_str(": ");
                write_pretty(item, indent + 2, out)?;
            }
            out.push('\n');
            push_indent(out, indent);
            out.push('}');
        }
        other => write_scalar(other, out)?,
    }
    Ok(())
}

fn push_indent(out: &mut String, count: usize) {
    for _ in 0..count {
        out.push(' ');
    }
}

fn write_scalar(value: &JsonValue, out: &mut String) -> Result<()> {
    match value {
        JsonValue::Null => out.push_str("null"),
        JsonValue::Bool(true) => out.push_str("true"),
        JsonValue::Bool(false) => out.push_str("false"),
        JsonValue::Number(JsonNumber::Int(value)) => {
            out.push_str(&value.to_string());
        }
        JsonValue::Number(JsonNumber::Float(value)) => {
            out.push_str(&ruby_json_float(*value)?);
        }
        JsonValue::String(text) => write_string(text, out),
        JsonValue::Array(_) | JsonValue::Object(_) => unreachable!("handled above"),
    }
    Ok(())
}

fn write_string(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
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
