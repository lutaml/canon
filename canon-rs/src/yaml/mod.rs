//! YAML value model, canonical form, and comparison.

mod compare;
mod emitter;
mod parser;

pub use compare::{compare_with, compare_with_options};
pub use emitter::canonical_form;
pub use parser::parse;

use crate::util::ruby_float_to_s;

/// A YAML value in the supported canonical subset.
#[derive(Debug, Clone, PartialEq)]
pub enum YamlValue {
    /// `null` / `~` / empty scalar.
    Null,
    /// Boolean (`true`/`false` plus YAML 1.1 `yes`/`no`/`on`/`off`).
    Bool(bool),
    /// Integer.
    Int(i128),
    /// Floating-point number.
    Float(f64),
    /// String.
    String(String),
    /// ISO date (`YYYY-MM-DD`), Psych's Date scalar.
    Date(String),
    /// Symbol (`:name`), Psych's Symbol scalar.
    Symbol(String),
    /// Sequence.
    Sequence(Vec<YamlValue>),
    /// Mapping as ordered key-value pairs.
    Mapping(Vec<(YamlValue, YamlValue)>),
}

impl YamlValue {
    /// Ruby `to_s` rendering (used for canonical key sort and diff
    /// paths).
    #[must_use]
    pub fn ruby_to_s(&self) -> String {
        match self {
            YamlValue::Null => String::new(),
            YamlValue::Bool(value) => value.to_string(),
            YamlValue::Int(value) => value.to_string(),
            YamlValue::Float(value) => ruby_float_to_s(*value),
            YamlValue::String(text) | YamlValue::Date(text) => text.clone(),
            YamlValue::Symbol(name) => name.clone(),
            YamlValue::Sequence(items) => {
                let parts: Vec<String> = items.iter().map(YamlValue::inspect_ruby).collect();
                format!("[{}]", parts.join(", "))
            }
            YamlValue::Mapping(entries) => {
                let parts: Vec<String> = entries
                    .iter()
                    .map(|(k, v)| format!("{}=>{}", k.inspect_ruby(), v.inspect_ruby()))
                    .collect();
                format!("{{{}}}", parts.join(", "))
            }
        }
    }

    /// Ruby `inspect` rendering for composite values.
    #[must_use]
    pub fn inspect_ruby(&self) -> String {
        match self {
            YamlValue::Null => "nil".to_string(),
            YamlValue::Bool(value) => value.to_string(),
            YamlValue::Int(value) => value.to_string(),
            YamlValue::Float(value) => ruby_float_to_s(*value),
            YamlValue::String(text) | YamlValue::Date(text) => format!("{text:?}"),
            YamlValue::Symbol(name) => format!(":{name}"),
            YamlValue::Sequence(items) => {
                let parts: Vec<String> = items.iter().map(YamlValue::inspect_ruby).collect();
                format!("[{}]", parts.join(", "))
            }
            YamlValue::Mapping(entries) => {
                let parts: Vec<String> = entries
                    .iter()
                    .map(|(k, v)| format!("{}=>{}", k.inspect_ruby(), v.inspect_ruby()))
                    .collect();
                format!("{{{}}}", parts.join(", "))
            }
        }
    }
}
