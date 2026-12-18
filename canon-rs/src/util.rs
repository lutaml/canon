//! Shared formatting helpers matching Ruby's scalar rendering.

use crate::error::{Error, Result};

/// Returns the shortest round-trip significant digits (no leading or
/// trailing zeroes) and the base-10 exponent of the first digit.
#[must_use]
pub fn shortest_digits(value: f64) -> (String, i32) {
    let scientific = format!("{value:e}");
    let (mantissa, exponent) = scientific
        .split_once('e')
        .expect("Rust LowerExp always emits an exponent");
    let mut digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    while digits.len() > 1 && digits.ends_with('0') {
        digits.pop();
    }
    (digits, exponent.parse().expect("exponent is an integer"))
}

/// Ruby `Float#to_s` / Psych float rendering (`1.0e+20`, `1.0e-07`,
/// `1.0`, `-0.0`). Finite non-zero values use the shortest
/// round-trip digits with Ruby's scientific threshold
/// (`exp < -4` or `exp >= 15`) and a two-digit minimum exponent.
#[must_use]
pub fn ruby_float_to_s(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "-Infinity".to_string()
        } else {
            "Infinity".to_string()
        };
    }
    if value == 0.0 {
        return if value.is_sign_negative() {
            "-0.0".to_string()
        } else {
            "0.0".to_string()
        };
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    let (digits, exponent) = shortest_digits(value.abs());
    let n = digits.len() as i32;
    if !(-4..15).contains(&exponent) {
        let mantissa = if n == 1 {
            format!("{digits}.0")
        } else {
            let (head, tail) = digits.split_at(1);
            format!("{head}.{tail}")
        };
        let exp_sign = if exponent < 0 { '-' } else { '+' };
        let exp_abs = exponent.unsigned_abs();
        format!("{sign}{mantissa}e{exp_sign}{exp_abs:02}")
    } else if exponent >= 0 {
        let int_len = exponent + 1;
        if int_len >= n {
            let mut out = digits;
            for _ in 0..(int_len - n) {
                out.push('0');
            }
            out.push_str(".0");
            format!("{sign}{out}")
        } else {
            let (head, tail) = digits.split_at(int_len as usize);
            format!("{sign}{head}.{tail}")
        }
    } else {
        let zeros = (-exponent - 1) as usize;
        format!("{sign}0.{}{digits}", "0".repeat(zeros))
    }
}

/// Ruby JSON generator float rendering (matching `JSON.generate` /
/// `JSON.pretty_generate`). Scientific when the first-digit exponent
/// is `>= 15` or `<= -10`; fixed otherwise (integral fixed values get
/// a trailing `.0`).
///
/// # Errors
///
/// Returns [`Error::JsonNumberOutOfRange`] for NaN/infinities, which
/// JSON cannot represent.
pub fn ruby_json_float(value: f64) -> Result<String> {
    if value.is_nan() || value.is_infinite() {
        return Err(Error::JsonNumberOutOfRange(
            "NaN/Infinity: number out of range".to_string(),
        ));
    }
    if value == 0.0 {
        return Ok(if value.is_sign_negative() {
            "-0.0".to_string()
        } else {
            "0.0".to_string()
        });
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    let (digits, exponent) = shortest_digits(value.abs());
    let n = digits.len() as i32;
    if exponent >= 15 || exponent <= -10 {
        let mantissa = if n == 1 {
            digits
        } else {
            let (head, tail) = digits.split_at(1);
            format!("{head}.{tail}")
        };
        let exp_sign = if exponent < 0 { '-' } else { '+' };
        let exp_abs = exponent.unsigned_abs();
        Ok(format!("{sign}{mantissa}e{exp_sign}{exp_abs}"))
    } else if exponent >= 0 {
        let int_len = exponent + 1;
        if int_len >= n {
            let mut out = digits;
            for _ in 0..(int_len - n) {
                out.push('0');
            }
            out.push_str(".0");
            Ok(format!("{sign}{out}"))
        } else {
            let (head, tail) = digits.split_at(int_len as usize);
            Ok(format!("{sign}{head}.{tail}"))
        }
    } else {
        let zeros = (-exponent - 1) as usize;
        Ok(format!("{sign}0.{}{digits}", "0".repeat(zeros)))
    }
}

/// Normalizes CRLF and lone CR to LF (XML 1.0 §2.11 line-end
/// normalization, Canon's cross-engine comparison seam).
#[must_use]
pub fn normalize_line_endings(text: &str) -> String {
    if !text.contains('\r') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(c);
        }
    }
    out
}

/// Ruby Canon `MatchOptions.normalize_text`: collapse all Unicode
/// whitespace (including NBSP) runs to a single space and trim.
#[must_use]
pub fn normalize_text_unicode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pending_space = false;
    for c in text.chars() {
        if c.is_whitespace() || c == '\u{00a0}' {
            pending_space = true;
        } else {
            if pending_space && !out.is_empty() {
                out.push(' ');
            }
            pending_space = false;
            out.push(c);
        }
    }
    out
}

/// Ruby Canon `MatchOptions.normalize_text_preserving_type` (the
/// whitespace_type: :strict normalization used by XML profiles):
/// collapse ASCII whitespace runs to a single space and trim.
#[must_use]
pub fn normalize_text_ascii(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pending_space = false;
    for c in text.chars() {
        if matches!(c, ' ' | '\t' | '\r' | '\n' | '\u{000b}' | '\u{000c}') {
            pending_space = true;
        } else {
            if pending_space && !out.is_empty() {
                out.push(' ');
            }
            pending_space = false;
            out.push(c);
        }
    }
    out
}

/// True when the text consists only of characters Ruby's `String#strip`
/// removes (the Canon whitespace-only node heuristic).
#[must_use]
pub fn is_ascii_whitespace_only(text: &str) -> bool {
    text.chars()
        .all(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{000b}' | '\u{000c}' | '\0'))
}

/// Lowercase SHA-256 hex digest of `bytes`.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = sha2::Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}
