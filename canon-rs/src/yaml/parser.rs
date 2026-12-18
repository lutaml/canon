//! YAML parsing with Psych-compatible YAML 1.1 scalar resolution,
//! anchor/alias resolution, and merge-key (`<<`) handling.

use std::collections::HashMap;

use yaml_rust2::parser::{Event, Parser, Tag};
use yaml_rust2::scanner::TScalarStyle;

use crate::error::{Error, Result};
use crate::yaml::YamlValue;

/// Parses a YAML document into a [`YamlValue`] tree (first document
/// of the stream, matching Ruby `YAML.safe_load`).
///
/// # Errors
///
/// Returns [`Error::YamlParse`] for syntax errors Unknown anchors, and
/// [`Error::YamlUnsupported`] for constructs outside the supported
/// canonical subset (timestamps, custom tags).
pub fn parse(input: &str) -> Result<YamlValue> {
    let mut receiver = Receiver::default();
    let mut parser = Parser::new_from_str(input);
    if let Err(error) = parser.load(&mut receiver, false) {
        return Err(Error::YamlParse(error.to_string()));
    }
    if let Some(error) = receiver.error {
        return Err(error);
    }
    Ok(receiver.docs.into_iter().next().unwrap_or(YamlValue::Null))
}

struct MapEntry {
    key: YamlValue,
    value: YamlValue,
    merge: bool,
}

enum Frame {
    Seq {
        items: Vec<YamlValue>,
        anchor: usize,
    },
    Map {
        entries: Vec<MapEntry>,
        key: Option<(YamlValue, bool)>,
        anchor: usize,
    },
}

#[derive(Default)]
struct Receiver {
    frames: Vec<Frame>,
    anchors: HashMap<usize, YamlValue>,
    docs: Vec<YamlValue>,
    current: Option<YamlValue>,
    error: Option<Error>,
}

impl Receiver {
    fn insert_value(&mut self, value: YamlValue, merge_key: bool) {
        if self.error.is_some() {
            return;
        }
        match self.frames.last_mut() {
            None => {
                if self.current.is_none() {
                    self.current = Some(value);
                }
            }
            Some(Frame::Seq { items, .. }) => items.push(value),
            Some(Frame::Map { entries, key, .. }) => {
                if key.is_none() {
                    *key = Some((value, merge_key));
                } else {
                    let (stored_key, stored_merge) = key.take().expect("key present");
                    push_entry(entries, stored_key, value, stored_merge);
                }
            }
        }
    }

    fn register_anchor(&mut self, anchor: usize, value: &YamlValue) {
        if anchor > 0 {
            self.anchors.insert(anchor, value.clone());
        }
    }
}

impl yaml_rust2::parser::EventReceiver for Receiver {
    fn on_event(&mut self, event: Event) {
        if self.error.is_some() {
            return;
        }
        match event {
            Event::Nothing | Event::StreamStart | Event::StreamEnd => {}
            Event::DocumentStart => {
                self.anchors.clear();
                self.current = None;
            }
            Event::DocumentEnd => {
                let doc = self.current.take().unwrap_or(YamlValue::Null);
                self.docs.push(doc);
            }
            Event::Alias(id) => match self.anchors.get(&id).cloned() {
                Some(value) => self.insert_value(value, false),
                None => {
                    self.error = Some(Error::YamlParse(format!("unknown anchor id {id}")));
                }
            },
            Event::Scalar(raw, style, anchor, tag) => match resolve_scalar(raw, style, tag) {
                Ok(value) => {
                    let merge_key = style == TScalarStyle::Plain
                        && matches!(&value, YamlValue::String(s) if s == "<<");
                    self.register_anchor(anchor, &value);
                    self.insert_value(value, merge_key);
                }
                Err(error) => self.error = Some(error),
            },
            Event::SequenceStart(anchor, tag) => {
                if let Some(error) = check_collection_tag(tag.as_ref(), "seq") {
                    self.error = Some(error);
                    return;
                }
                self.frames.push(Frame::Seq {
                    items: Vec::new(),
                    anchor,
                });
            }
            Event::SequenceEnd => {
                let Some(Frame::Seq { items, anchor }) = self.frames.pop() else {
                    self.error = Some(Error::YamlParse("unexpected sequence end".to_string()));
                    return;
                };
                let value = YamlValue::Sequence(items);
                self.register_anchor(anchor, &value);
                self.insert_value(value, false);
            }
            Event::MappingStart(anchor, tag) => {
                if let Some(error) = check_collection_tag(tag.as_ref(), "map") {
                    self.error = Some(error);
                    return;
                }
                self.frames.push(Frame::Map {
                    entries: Vec::new(),
                    key: None,
                    anchor,
                });
            }
            Event::MappingEnd => {
                let Some(Frame::Map {
                    entries,
                    key: _,
                    anchor,
                }) = self.frames.pop()
                else {
                    self.error = Some(Error::YamlParse("unexpected mapping end".to_string()));
                    return;
                };
                let resolved = resolve_merges(entries);
                let value = YamlValue::Mapping(resolved.entries);
                self.register_anchor(anchor, &value);
                self.insert_value(value, false);
            }
        }
    }
}

struct ResolvedMapping {
    entries: Vec<(YamlValue, YamlValue)>,
}

fn keys_equal(a: &YamlValue, b: &YamlValue) -> bool {
    a == b
}

fn push_entry(entries: &mut Vec<MapEntry>, key: YamlValue, value: YamlValue, merge: bool) {
    if merge {
        entries.push(MapEntry { key, value, merge });
        return;
    }
    for entry in entries.iter_mut().rev() {
        if !entry.merge && keys_equal(&entry.key, &key) {
            entry.value = value;
            return;
        }
    }
    entries.push(MapEntry { key, value, merge });
}

fn resolve_merges(entries: Vec<MapEntry>) -> ResolvedMapping {
    let mut resolved: Vec<(YamlValue, YamlValue)> = Vec::new();
    let mut merges: Vec<YamlValue> = Vec::new();
    let mut push_explicit = |key: YamlValue, value: YamlValue| {
        if let Some(existing) = resolved
            .iter_mut()
            .find(|(existing_key, _)| keys_equal(existing_key, &key))
        {
            existing.1 = value;
        } else {
            resolved.push((key, value));
        }
    };
    // Explicit keys first, in source order (duplicates last-wins in
    // place), so explicit keys always take precedence over merges.
    for entry in &entries {
        if entry.merge {
            merges.push(entry.value.clone());
        } else {
            push_explicit(entry.key.clone(), entry.value.clone());
        }
    }
    for merge_value in merges {
        match merge_value {
            YamlValue::Mapping(pairs) => {
                add_merged(&mut resolved, &pairs);
            }
            YamlValue::Sequence(items) => {
                for item in items {
                    if let YamlValue::Mapping(pairs) = item {
                        add_merged(&mut resolved, &pairs);
                    }
                }
            }
            _ => {}
        }
    }
    ResolvedMapping { entries: resolved }
}

fn add_merged(resolved: &mut Vec<(YamlValue, YamlValue)>, pairs: &[(YamlValue, YamlValue)]) {
    for (key, value) in pairs {
        if !resolved
            .iter()
            .any(|(existing_key, _)| keys_equal(existing_key, key))
        {
            resolved.push((key.clone(), value.clone()));
        }
    }
}

fn check_collection_tag(tag: Option<&Tag>, expected: &str) -> Option<Error> {
    let tag = tag?;
    if tag.handle == "tag:yaml.org,2002:" && tag.suffix == expected {
        return None;
    }
    Some(Error::YamlUnsupported(format!(
        "tag {}{}",
        tag.handle, tag.suffix
    )))
}

fn resolve_scalar(raw: String, style: TScalarStyle, tag: Option<Tag>) -> Result<YamlValue> {
    if let Some(tag) = tag {
        return resolve_tagged_scalar(raw, style, &tag);
    }
    if style != TScalarStyle::Plain {
        return Ok(YamlValue::String(raw));
    }
    resolve_plain_scalar(&raw)
}

fn resolve_tagged_scalar(raw: String, _style: TScalarStyle, tag: &Tag) -> Result<YamlValue> {
    if tag.handle == "!" {
        // Non-specific tag: Psych's `! ''` (the emitter's nil-key
        // spelling) reloads as the empty string.
        return Ok(YamlValue::String(raw));
    }
    if tag.handle != "tag:yaml.org,2002:" {
        return Err(Error::YamlUnsupported(format!(
            "tag {}{}",
            tag.handle, tag.suffix
        )));
    }
    match tag.suffix.as_str() {
        "str" => Ok(YamlValue::String(raw)),
        "int" => parse_int(&raw)
            .map(YamlValue::Int)
            .ok_or_else(|| Error::YamlUnsupported(format!("invalid !!int scalar: {raw:?}"))),
        "float" => parse_float(&raw)
            .map(YamlValue::Float)
            .ok_or_else(|| Error::YamlUnsupported(format!("invalid !!float scalar: {raw:?}"))),
        "bool" => match raw.as_str() {
            "true" | "True" | "TRUE" | "yes" | "Yes" | "YES" | "on" | "On" | "ON" => {
                Ok(YamlValue::Bool(true))
            }
            "false" | "False" | "FALSE" | "no" | "No" | "NO" | "off" | "Off" | "OFF" => {
                Ok(YamlValue::Bool(false))
            }
            _ => Err(Error::YamlUnsupported(format!(
                "invalid !!bool scalar: {raw:?}"
            ))),
        },
        "null" => Ok(YamlValue::Null),
        other => Err(Error::YamlUnsupported(format!("tag !!{other}"))),
    }
}

/// Psych-compatible YAML 1.1 plain scalar resolution.
pub(crate) fn resolve_plain_scalar(raw: &str) -> Result<YamlValue> {
    if raw.is_empty() || raw == "~" || matches!(raw, "null" | "Null" | "NULL") {
        return Ok(YamlValue::Null);
    }
    match raw {
        "true" | "True" | "TRUE" | "yes" | "Yes" | "YES" | "on" | "On" | "ON" => {
            return Ok(YamlValue::Bool(true));
        }
        "false" | "False" | "FALSE" | "no" | "No" | "NO" | "off" | "Off" | "OFF" => {
            return Ok(YamlValue::Bool(false));
        }
        _ => {}
    }
    if looks_like_timestamp(raw) {
        return Err(Error::YamlUnsupported(format!(
            "timestamp scalar {raw:?} is outside the supported YAML subset"
        )));
    }
    if let Some(date) = parse_date(raw) {
        return Ok(YamlValue::Date(date));
    }
    if let Some(symbol) = parse_symbol(raw) {
        return Ok(YamlValue::Symbol(symbol));
    }
    if let Some(value) = parse_int(raw) {
        return Ok(YamlValue::Int(value));
    }
    if let Some(value) = parse_float(raw) {
        return Ok(YamlValue::Float(value));
    }
    Ok(YamlValue::String(raw.to_string()))
}

fn parse_symbol(raw: &str) -> Option<String> {
    let rest = raw.strip_prefix(':')?;
    let mut chars = rest.chars();
    let first = chars.next()?;
    if !(first.is_alphabetic() || first == '_') {
        return None;
    }
    if chars.all(|c| c.is_alphanumeric() || matches!(c, '_' | '!' | '?' | '=')) {
        Some(rest.to_string())
    } else {
        None
    }
}

fn looks_like_timestamp(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    if bytes.len() < 12 {
        return false;
    }
    let year_ok = bytes[..4].iter().all(u8::is_ascii_digit);
    let sep = bytes[4] == b'-';
    if !(year_ok && sep) {
        return false;
    }
    let rest = &raw[5..];
    // YYYY-MM-DDT... is a timestamp (capital T only, as in Psych);
    // a date prefix followed by a space and time digits is a
    // timestamp too.
    if let Some((_, after_t)) = rest.split_once('T') {
        return !after_t.is_empty();
    }
    if let Some((_, after_space)) = raw.split_once(' ') {
        return after_space
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit());
    }
    false
}

fn parse_date(raw: &str) -> Option<String> {
    let mut parts = raw.split('-');
    let year = parts.next()?;
    let month = parts.next()?;
    let day = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    if year.len() != 4
        || !year.chars().all(|c| c.is_ascii_digit())
        || month.is_empty()
        || month.len() > 2
        || !month.chars().all(|c| c.is_ascii_digit())
        || day.is_empty()
        || day.len() > 2
        || !day.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let year: u32 = year.parse().ok()?;
    let month: u32 = month.parse().ok()?;
    let day: u32 = day.parse().ok()?;
    if !(1..=12).contains(&month) {
        return None;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if day < 1 || day > max_day {
        return None;
    }
    Some(format!("{year:04}-{month:02}-{day:02}"))
}

fn strip_underscores(s: &str) -> Option<String> {
    if s.is_empty() || !s.chars().all(|c| c.is_ascii_digit() || c == '_') {
        return None;
    }
    let cleaned: String = s.chars().filter(|c| *c != '_').collect();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

fn parse_int(raw: &str) -> Option<i128> {
    let (sign, body) = match raw.as_bytes().first() {
        Some(b'+') => (1i128, &raw[1..]),
        Some(b'-') => (-1i128, &raw[1..]),
        _ => (1i128, raw),
    };
    if body.is_empty() {
        return None;
    }
    // Sexagesimal: [sign]A:B or [sign]A:B:C (B, C < 60). Two-part
    // values are hours:minutes and yield seconds (Ruby Psych's YAML 1.1
    // behavior).
    if body.contains(':') {
        let parts: Vec<&str> = body.split(':').collect();
        if !(2..=3).contains(&parts.len()) {
            return None;
        }
        let mut total: i128 = 0;
        for (index, part) in parts.iter().enumerate() {
            let digits = strip_underscores(part)?;
            let value: i128 = digits.parse().ok()?;
            if index > 0 && value >= 60 {
                return None;
            }
            total = total.checked_mul(60)?.checked_add(value)?;
        }
        if parts.len() == 2 {
            total = total.checked_mul(60)?;
        }
        return Some(sign * total);
    }
    // Hexadecimal: [sign]0x[hex_]+
    if let Some(hex) = body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
        let cleaned: String = hex.chars().filter(|c| *c != '_').collect::<String>();
        if cleaned.is_empty() || !cleaned.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let value = i128::from_str_radix(&cleaned, 16).ok()?;
        return Some(sign * value);
    }
    // Octal (YAML 1.1 leading zero): 0[0-7_]+
    if let Some(rest) = body.strip_prefix('0') {
        if !rest.is_empty() && rest.chars().all(|c| matches!(c, '0'..='7' | '_')) {
            let cleaned: String = rest.chars().filter(|c| *c != '_').collect();
            if cleaned.is_empty() {
                return None;
            }
            let value = i128::from_str_radix(&cleaned, 8).ok()?;
            return Some(sign * value);
        }
        if !rest.is_empty() {
            // Leading zero with non-octal digits ("08", "0o10") is a
            // string in Psych, not a decimal integer.
            return None;
        }
        return Some(0);
    }
    // Decimal: [sign][1-9]digit*(with underscores)
    if !body.as_bytes()[0].is_ascii_digit() {
        return None;
    }
    let cleaned = strip_underscores(body)?;
    if cleaned.len() > 1 && cleaned.starts_with('0') {
        return None;
    }
    let value: i128 = cleaned.parse().ok()?;
    Some(sign * value)
}

fn parse_float(raw: &str) -> Option<f64> {
    match raw {
        ".inf" | ".Inf" | ".INF" | "+.inf" | "+.Inf" | "+.INF" => {
            return Some(f64::INFINITY);
        }
        "-.inf" | "-.Inf" | "-.INF" => return Some(f64::NEG_INFINITY),
        ".nan" | ".NaN" | ".NAN" | "-.nan" | "-.NaN" | "-.NAN" | "+.nan" | "+.NaN" | "+.NAN" => {
            return Some(f64::NAN);
        }
        _ => {}
    }
    let body = raw
        .strip_prefix('+')
        .or_else(|| raw.strip_prefix('-'))
        .unwrap_or(raw);
    let (mantissa, exponent) = match body.find(['e', 'E']) {
        Some(index) => (&body[..index], Some(&body[index + 1..])),
        None => (body, None),
    };
    let (int_part, frac_part) = mantissa.split_once('.')?;
    let int_digits = if int_part.is_empty() {
        String::new()
    } else {
        strip_underscores(int_part)?
    };
    let frac_digits = if frac_part.is_empty() {
        String::new()
    } else {
        strip_underscores(frac_part)?
    };
    if int_digits.is_empty() && frac_digits.is_empty() {
        return None;
    }
    let mut normalized = String::new();
    if int_digits.is_empty() {
        normalized.push('0');
    } else {
        normalized.push_str(&int_digits);
    }
    normalized.push('.');
    if frac_digits.is_empty() {
        normalized.push('0');
    } else {
        normalized.push_str(&frac_digits);
    }
    if let Some(exponent) = exponent {
        // Psych requires an explicit sign on the YAML 1.1 float
        // exponent ("1.0e+3" is a float, "1.0e3" is a string).
        let exp_sign = exponent.chars().next()?;
        if !matches!(exp_sign, '+' | '-') {
            return None;
        }
        let exp_digits = strip_underscores(&exponent[1..])?;
        normalized.push('e');
        normalized.push(exp_sign);
        normalized.push_str(&exp_digits);
    }
    let sign = if raw.starts_with('-') { "-" } else { "" };
    format!("{sign}{normalized}").parse::<f64>().ok()
}
