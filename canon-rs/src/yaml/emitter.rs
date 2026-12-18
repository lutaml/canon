//! Deterministic canonical YAML emitter matching Ruby Canon's
//! `YamlFormatter` (key sort + `YAML.dump` / Psych bytes) for the
//! supported data model.

use crate::error::Result;
use crate::util::{normalize_line_endings, ruby_float_to_s};
use crate::yaml::parser;
use crate::yaml::YamlValue;

/// Canonical YAML form: parse, sort mapping keys by
/// `[class_name, to_s]`, and emit the deterministic Psych-compatible
/// YAML bytes.
///
/// # Errors
///
/// Returns parse errors or [`crate::Error::YamlUnsupported`] for
/// constructs outside the supported subset.
pub fn canonical_form(yaml: &str) -> Result<String> {
    let normalized = normalize_line_endings(yaml);
    let value = parser::parse(&normalized)?;
    Ok(dump(&sort_keys(&value)))
}

/// Emits a sorted [`YamlValue`] as canonical YAML.
#[must_use]
pub fn dump(value: &YamlValue) -> String {
    match value {
        YamlValue::Null => "--- \n".to_string(),
        YamlValue::Mapping(entries) if entries.is_empty() => "--- {}\n".to_string(),
        YamlValue::Sequence(items) if items.is_empty() => "--- []\n".to_string(),
        YamlValue::Mapping(entries) => {
            format!("---\n{}", emit_mapping(entries, 0))
        }
        YamlValue::Sequence(items) => format!("---\n{}", emit_sequence(items, 0)),
        YamlValue::String(text) => {
            if let Some((header, lines)) = block_scalar(text) {
                format!("--- {header}\n{}", block_body(&lines, 2))
            } else {
                format!("--- {}\n", emit_string_inline(text))
            }
        }
        scalar => format!("--- {}\n", emit_scalar(scalar)),
    }
}

/// Recursively sorts mapping entries by Ruby's `[key.class.name, key.to_s]`.
#[must_use]
pub fn sort_keys(value: &YamlValue) -> YamlValue {
    match value {
        YamlValue::Mapping(entries) => {
            let mut pairs: Vec<(YamlValue, YamlValue)> = entries
                .iter()
                .map(|(k, v)| (k.clone(), sort_keys(v)))
                .collect();
            pairs.sort_by(|(a, _), (b, _)| {
                (class_name(a), a.ruby_to_s()).cmp(&(class_name(b), b.ruby_to_s()))
            });
            YamlValue::Mapping(pairs)
        }
        YamlValue::Sequence(items) => YamlValue::Sequence(items.iter().map(sort_keys).collect()),
        other => other.clone(),
    }
}

/// Ruby class name for canonical key sorting.
#[must_use]
pub fn class_name(value: &YamlValue) -> &'static str {
    match value {
        YamlValue::Null => "NilClass",
        YamlValue::Bool(true) => "TrueClass",
        YamlValue::Bool(false) => "FalseClass",
        YamlValue::Int(_) => "Integer",
        YamlValue::Float(_) => "Float",
        YamlValue::String(_) => "String",
        YamlValue::Date(_) => "Date",
        YamlValue::Symbol(_) => "Symbol",
        YamlValue::Sequence(_) => "Array",
        YamlValue::Mapping(_) => "Hash",
    }
}

fn emit_mapping(entries: &[(YamlValue, YamlValue)], indent: usize) -> String {
    let mut out = String::new();
    let pad = " ".repeat(indent);
    for (key, value) in entries {
        out.push_str(&pad);
        out.push_str(&emit_key(key));
        match value {
            YamlValue::Null => out.push_str(":\n"),
            YamlValue::Mapping(inner) if inner.is_empty() => out.push_str(": {}\n"),
            YamlValue::Sequence(inner) if inner.is_empty() => out.push_str(": []\n"),
            YamlValue::Mapping(inner) => {
                out.push_str(":\n");
                out.push_str(&emit_mapping(inner, indent + 2));
            }
            YamlValue::Sequence(inner) => {
                out.push_str(":\n");
                out.push_str(&emit_sequence(inner, indent));
            }
            YamlValue::String(text) => {
                if let Some((header, lines)) = block_scalar(text) {
                    out.push_str(": ");
                    out.push_str(&header);
                    out.push('\n');
                    out.push_str(&block_body(&lines, indent + 2));
                } else {
                    out.push_str(": ");
                    out.push_str(&emit_string_inline(text));
                    out.push('\n');
                }
            }
            scalar => {
                out.push_str(": ");
                out.push_str(&emit_scalar(scalar));
                out.push('\n');
            }
        }
    }
    out
}

fn emit_sequence(items: &[YamlValue], indent: usize) -> String {
    let mut out = String::new();
    let pad = " ".repeat(indent);
    for item in items {
        match item {
            YamlValue::Null => {
                out.push_str(&pad);
                out.push_str("-\n");
            }
            YamlValue::Mapping(inner) if inner.is_empty() => {
                out.push_str(&pad);
                out.push_str("- {}\n");
            }
            YamlValue::Sequence(inner) if inner.is_empty() => {
                out.push_str(&pad);
                out.push_str("- []\n");
            }
            YamlValue::Mapping(inner) => {
                out.push_str(&pad);
                out.push_str("- ");
                let rendered = emit_mapping(inner, indent + 2);
                let prefix = " ".repeat(indent + 2);
                out.push_str(rendered.strip_prefix(&prefix).unwrap_or(&rendered));
            }
            YamlValue::Sequence(inner) => {
                out.push_str(&pad);
                out.push_str("- ");
                let rendered = emit_sequence(inner, indent + 2);
                let prefix = " ".repeat(indent + 2);
                out.push_str(rendered.strip_prefix(&prefix).unwrap_or(&rendered));
            }
            YamlValue::String(text) => {
                if let Some((header, lines)) = block_scalar(text) {
                    out.push_str(&pad);
                    out.push_str("- ");
                    out.push_str(&header);
                    out.push('\n');
                    out.push_str(&block_body(&lines, indent + 2));
                } else {
                    out.push_str(&pad);
                    out.push_str("- ");
                    out.push_str(&emit_string_inline(text));
                    out.push('\n');
                }
            }
            scalar => {
                out.push_str(&pad);
                out.push_str("- ");
                out.push_str(&emit_scalar(scalar));
                out.push('\n');
            }
        }
    }
    out
}

fn emit_key(key: &YamlValue) -> String {
    match key {
        YamlValue::Null => "! ''".to_string(),
        YamlValue::String(text) => {
            if text.contains('\n') {
                double_quote(text)
            } else {
                emit_string_inline(text)
            }
        }
        YamlValue::Sequence(_) | YamlValue::Mapping(_) => single_quote(&key.ruby_to_s()),
        scalar => emit_scalar(scalar),
    }
}

fn emit_scalar(value: &YamlValue) -> String {
    match value {
        YamlValue::Null => String::new(),
        YamlValue::Bool(true) => "true".to_string(),
        YamlValue::Bool(false) => "false".to_string(),
        YamlValue::Int(value) => value.to_string(),
        YamlValue::Float(value) => {
            if value.is_nan() {
                ".nan".to_string()
            } else if value.is_infinite() {
                if value.is_sign_negative() {
                    "-.inf".to_string()
                } else {
                    ".inf".to_string()
                }
            } else {
                ruby_float_to_s(*value)
            }
        }
        YamlValue::String(text) => emit_string_inline(text),
        YamlValue::Date(text) => text.clone(),
        YamlValue::Symbol(name) => format!(":{name}"),
        YamlValue::Sequence(_) | YamlValue::Mapping(_) => single_quote(&value.ruby_to_s()),
    }
}

fn emit_string_inline(text: &str) -> String {
    if text.contains('\n') {
        return double_quote(text);
    }
    if text.is_empty() {
        return "''".to_string();
    }
    if plain_allowed(text) {
        text.to_string()
    } else if should_double_quote(text) {
        double_quote(text)
    } else {
        single_quote(text)
    }
}

fn plain_allowed(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    if text.starts_with([' ', '\t']) || text.ends_with([' ', '\t']) {
        return false;
    }
    if text.chars().any(char_needs_escape) {
        return false;
    }
    if text.contains('\t') {
        return false;
    }
    let first = text.chars().next().expect("non-empty");
    if matches!(
        first,
        '-' | '?'
            | ':'
            | ','
            | '['
            | ']'
            | '{'
            | '}'
            | '#'
            | '&'
            | '*'
            | '!'
            | '|'
            | '>'
            | '\''
            | '"'
            | '%'
            | '@'
            | '`'
    ) {
        return false;
    }
    if matches!(text, "---" | "..." | "y" | "Y" | "n" | "N" | "~") {
        return false;
    }
    if text.contains(": ") || text.contains(" #") || text.ends_with(':') {
        return false;
    }
    // Ambiguous YAML 1.1 scalars (bool/null/int/float/date/symbol) must
    // be quoted so they re-parse as strings. Psych's emitter also
    // quotes numeric-looking strings whose shapes look like a number
    // even where the YAML 1.1 scanner keeps them as strings
    // ("08", "1.0e3").
    match parser::resolve_plain_scalar(text) {
        Ok(YamlValue::String(_)) => !emitter_numeric_like(text),
        _ => false,
    }
}

fn emitter_numeric_like(text: &str) -> bool {
    let body = text
        .strip_prefix('+')
        .or_else(|| text.strip_prefix('-'))
        .unwrap_or(text);
    let bytes = body.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_digit() {
        return false;
    }
    if body.contains('.') {
        return true;
    }
    bytes[0] == b'0' && bytes.len() > 1 && bytes[1].is_ascii_digit()
}

fn should_double_quote(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    if text.starts_with([' ', '\t']) {
        return true;
    }
    if text.chars().any(char_needs_escape) {
        return true;
    }
    let first = text.chars().next().expect("non-empty");
    if matches!(
        first,
        '-' | '?'
            | ':'
            | ','
            | '['
            | ']'
            | '{'
            | '}'
            | '#'
            | '&'
            | '*'
            | '!'
            | '|'
            | '>'
            | '\''
            | '"'
            | '%'
            | '@'
            | '`'
    ) {
        return true;
    }
    matches!(text, "---" | "..." | "y" | "Y" | "n" | "N" | "~")
}

fn char_needs_escape(c: char) -> bool {
    let code = c as u32;
    (code < 0x20 && c != '\t') || code == 0x7f || code == 0x85 || code == 0x2028 || code == 0x2029
}

fn single_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

fn double_quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\0' => out.push_str("\\0"),
            '\u{0007}' => out.push_str("\\a"),
            '\u{0008}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{000b}' => out.push_str("\\v"),
            '\u{000c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            '\u{001b}' => out.push_str("\\e"),
            '\u{0085}' => out.push_str("\\N"),
            '\u{00a0}' => out.push_str("\\_"),
            '\u{2028}' => out.push_str("\\L"),
            '\u{2029}' => out.push_str("\\P"),
            c if (c as u32) < 0x20 || (0x7f..=0x9f).contains(&(c as u32)) => {
                use std::fmt::Write as _;
                let _ = write!(out, "\\x{:02x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Returns `(header, body_lines)` for a block-literal scalar, or
/// `None` when the string is not eligible (contains CR or control
/// characters other than newline/tab).
fn block_scalar(text: &str) -> Option<(String, Vec<String>)> {
    if !text.contains('\n') || text.contains('\r') {
        return None;
    }
    if text.chars().any(|c| {
        let code = c as u32;
        (code < 0x20 && c != '\n' && c != '\t')
            || code == 0x7f
            || code == 0x85
            || code == 0x2028
            || code == 0x2029
    }) {
        return None;
    }
    let trailing_newlines = text.chars().rev().take_while(|c| *c == '\n').count();
    let (header, content) = match trailing_newlines {
        0 => ("|-", text.to_string()),
        1 => ("|", text[..text.len() - 1].to_string()),
        _ => ("|+", text[..text.len() - 1].to_string()),
    };
    let lines = content.split('\n').map(str::to_string).collect();
    Some((header.to_string(), lines))
}

fn block_body(lines: &[String], indent: usize) -> String {
    let pad = " ".repeat(indent);
    let mut out = String::new();
    for line in lines {
        if line.is_empty() {
            out.push('\n');
        } else {
            out.push_str(&pad);
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}
