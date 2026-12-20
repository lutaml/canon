//! YAML parsing on the yeptris engine: the yeptris DOM supplies the
//! node kinds, styles, tags, anchors and aliases; canon-rs applies
//! Psych-compatible YAML 1.1 scalar resolution and merge-key (`<<`)
//! handling on top.

use std::collections::HashSet;

use yeptris::{Document, ErrorKind, Node, NodeKind, Style};

use crate::error::{Error, Result};
use crate::yaml::YamlValue;

/// Parses a YAML document into a [`YamlValue`] tree (first document
/// of the stream, matching Ruby `YAML.safe_load`).
///
/// # Errors
///
/// Returns [`Error::YamlParse`] for syntax errors or unknown anchors,
/// and [`Error::YamlUnsupported`] for constructs outside the supported
/// canonical subset (timestamps, custom tags).
pub fn parse(input: &str) -> Result<YamlValue> {
    let doc = match Document::parse(input.as_bytes()) {
        Ok(doc) => doc,
        Err(error) => {
            // The engine reports a document-less stream (empty,
            // whitespace-only, or comments only) as a NULL document;
            // Ruby's `YAML.safe_load` reads it as nil.
            if matches!(error.kind(), ErrorKind::Unknown(0)) {
                return Ok(YamlValue::Null);
            }
            return Err(Error::YamlParse(error.to_string()));
        }
    };
    let Some(root) = doc.first_root() else {
        return Ok(YamlValue::Null);
    };
    let mut visiting = HashSet::new();
    node_to_value(root, &mut visiting)
}

fn node_to_value(node: Node<'_>, visiting: &mut HashSet<u32>) -> Result<YamlValue> {
    match node.kind() {
        NodeKind::Alias => {
            let target = node
                .alias_target()
                .ok_or_else(|| Error::YamlParse("unknown anchor alias".to_string()))?;
            if !visiting.insert(target.id()) {
                return Err(Error::YamlParse("recursive alias".to_string()));
            }
            let value = node_to_value(target, visiting);
            visiting.remove(&target.id());
            value
        }
        NodeKind::Scalar => resolve_scalar_node(&node),
        NodeKind::Sequence => {
            check_collection_tag(&node, "seq")?;
            let mut items = Vec::new();
            for child in node.items() {
                items.push(node_to_value(child, visiting)?);
            }
            Ok(YamlValue::Sequence(items))
        }
        NodeKind::Mapping => {
            check_collection_tag(&node, "map")?;
            let mut entries: Vec<MapEntry> = Vec::new();
            for (key_node, value_node) in node.entries() {
                let key = node_to_value(key_node, visiting)?;
                let merge = key_node.style() == Style::Plain
                    && matches!(&key, YamlValue::String(text) if text == "<<");
                let value = node_to_value(value_node, visiting)?;
                push_entry(&mut entries, key, value, merge);
            }
            Ok(YamlValue::Mapping(resolve_merges(entries).entries))
        }
    }
}

struct MapEntry {
    key: YamlValue,
    value: YamlValue,
    merge: bool,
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

fn check_collection_tag(node: &Node<'_>, expected: &str) -> Result<()> {
    let Some(tag) = node.tag() else {
        return Ok(());
    };
    let tag = String::from_utf8_lossy(tag);
    if tag == format!("tag:yaml.org,2002:{expected}") {
        return Ok(());
    }
    Err(Error::YamlUnsupported(format!("tag {tag}")))
}

fn resolve_scalar_node(node: &Node<'_>) -> Result<YamlValue> {
    let raw = node.str().unwrap_or_default().to_string();
    let tag = node
        .tag()
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned());
    resolve_scalar(raw, node.style(), tag.as_deref())
}

fn resolve_scalar(raw: String, style: Style, tag: Option<&str>) -> Result<YamlValue> {
    if let Some(tag) = tag {
        return resolve_tagged_scalar(raw, tag);
    }
    match style {
        // `Any` is the synthesized empty-document root scalar.
        Style::Plain | Style::Any => resolve_plain_scalar(&raw),
        Style::SingleQuoted | Style::DoubleQuoted | Style::Literal | Style::Folded => {
            Ok(YamlValue::String(raw))
        }
    }
}

fn resolve_tagged_scalar(raw: String, tag: &str) -> Result<YamlValue> {
    if tag.starts_with('!') {
        // Non-specific ("!") or local tag: Psych's `! ''` (the
        // emitter's nil-key spelling) reloads as the empty string.
        return Ok(YamlValue::String(raw));
    }
    let Some(suffix) = tag.strip_prefix("tag:yaml.org,2002:") else {
        return Err(Error::YamlUnsupported(format!("tag {tag}")));
    };
    match suffix {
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
