//! JSON value model, RFC 8259 parser, and the RFC 8785 JCS canonical form.

mod compare;
mod jcs;
mod parser;
mod ruby_formatter;

pub use compare::{compare_with, compare_with_options};
pub use jcs::{canonicalize as jcs_canonicalize, serialize as jcs_serialize};
pub use parser::parse;
pub use ruby_formatter::canonical_form as canon_form_formatter;

/// A JSON number: exact integer or IEEE 754 double.
#[derive(Debug, Clone, PartialEq)]
pub enum JsonNumber {
    /// Integer (exact, supported within `i128`).
    Int(i128),
    /// Floating-point number (IEEE 754 double).
    Float(f64),
}

impl JsonNumber {
    /// Numeric value as `f64` (for loose numeric comparison).
    #[must_use]
    pub fn as_f64(&self) -> f64 {
        match self {
            JsonNumber::Int(value) => *value as f64,
            JsonNumber::Float(value) => *value,
        }
    }

    /// Ruby-style `to_s` rendering (used in diff paths/values).
    #[must_use]
    pub fn ruby_to_s(&self) -> String {
        match self {
            JsonNumber::Int(value) => value.to_string(),
            JsonNumber::Float(value) => crate::util::ruby_float_to_s(*value),
        }
    }
}

/// A parsed JSON value tree. Objects preserve source key order.
#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    /// `null`.
    Null,
    /// `true` / `false`.
    Bool(bool),
    /// Number.
    Number(JsonNumber),
    /// String.
    String(String),
    /// Array.
    Array(Vec<JsonValue>),
    /// Object as ordered (key, value) pairs.
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    /// Look up an object entry by key.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            JsonValue::Object(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// Ruby-style `to_s` rendering for a value (used in diff paths).
    #[must_use]
    pub fn ruby_to_s(&self) -> String {
        match self {
            JsonValue::Null => String::new(),
            JsonValue::Bool(value) => value.to_string(),
            JsonValue::Number(number) => number.ruby_to_s(),
            JsonValue::String(value) => value.clone(),
            JsonValue::Array(items) => {
                let parts: Vec<String> = items.iter().map(JsonValue::inspect_ruby).collect();
                format!("[{}]", parts.join(", "))
            }
            JsonValue::Object(entries) => {
                let parts: Vec<String> = entries
                    .iter()
                    .map(|(k, v)| format!("{k:?}=>{}", v.inspect_ruby()))
                    .collect();
                format!("{{{}}}", parts.join(", "))
            }
        }
    }

    /// Ruby `inspect` shape for composite values (used inside `to_s`).
    #[must_use]
    pub fn inspect_ruby(&self) -> String {
        match self {
            JsonValue::Null => "nil".to_string(),
            JsonValue::Bool(value) => value.to_string(),
            JsonValue::Number(number) => number.ruby_to_s(),
            JsonValue::String(value) => format!("{value:?}"),
            JsonValue::Array(items) => {
                let parts: Vec<String> = items.iter().map(JsonValue::inspect_ruby).collect();
                format!("[{}]", parts.join(", "))
            }
            JsonValue::Object(entries) => {
                let parts: Vec<String> = entries
                    .iter()
                    .map(|(k, v)| format!("{k:?}=>{}", v.inspect_ruby()))
                    .collect();
                format!("{{{}}}", parts.join(", "))
            }
        }
    }
}
