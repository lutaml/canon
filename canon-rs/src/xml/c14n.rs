//! Inclusive C14N 1.1 canonicalization on moxml-rs, matching Ruby
//! Canon's XML canonical form: whitespace-only character data is
//! dropped (noblanks), relative namespace URIs are refused, and the
//! moxml C14N serializer emits the canonical bytes.

use moxml::c14n::CanonicalizeOptions;
use moxml::document::{Document, Error as MoxmlError, ParserPolicy};

use crate::error::{Error, Result};

/// Canonicalizes XML with C14N 1.1 (comments dropped unless
/// `with_comments`).
///
/// # Errors
///
/// Returns parse errors, [`Error::XmlRelativeNamespaceUri`] for
/// relative namespace declarations, and [`Error::C14n`] for
/// canonicalization refusals.
pub fn canonicalize(xml: &str, with_comments: bool) -> Result<String> {
    let cleaned = strip_whitespace_only_text(xml);
    let doc = parse_document(&cleaned)?;
    validate_namespaces(&doc)?;
    let options = CanonicalizeOptions { with_comments };
    moxml::c14n::canonicalize(&doc, &options).map_err(|error| Error::C14n(error.to_string()))
}

/// Parses XML under a permissive-DOCTYPE policy (falling back to
/// stripping an external DOCTYPE declaration, which moxml never
/// resolves).
pub(crate) fn parse_document(xml: &str) -> Result<Document> {
    let policy = ParserPolicy {
        allow_doctype: true,
        ..ParserPolicy::default()
    };
    match Document::parse_with(xml.as_bytes(), &policy) {
        Ok(doc) => Ok(doc),
        Err(MoxmlError::ExternalEntity) => {
            let stripped = strip_doctype(xml).unwrap_or_else(|| xml.to_string());
            Document::parse_with(stripped.as_bytes(), &policy)
                .map_err(|error| Error::XmlParse(error.to_string()))
        }
        Err(error) => Err(Error::XmlParse(error.to_string())),
    }
}

/// Refuses relative namespace URIs (Canon's XML contract).
pub(crate) fn validate_namespaces(doc: &Document) -> Result<()> {
    for row in doc.element_rows() {
        for decl in row.namespaces {
            if decl.uri.is_empty() {
                continue;
            }
            if !has_uri_scheme(&decl.uri) {
                return Err(Error::XmlRelativeNamespaceUri(decl.uri));
            }
        }
    }
    Ok(())
}

fn has_uri_scheme(uri: &str) -> bool {
    let Some(colon) = uri.find(':') else {
        return false;
    };
    if colon == 0 {
        return false;
    }
    let mut chars = uri[..colon].chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphabetic() {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

/// Removes character-data segments that consist solely of XML
/// whitespace (Ruby Canon's `noblanks` parse policy for C14N). CDATA
/// sections, comments, processing instructions, tags, and DOCTYPE
/// internal subsets are copied verbatim.
#[must_use]
pub fn strip_whitespace_only_text(xml: &str) -> String {
    let bytes = xml.as_bytes();
    let mut out = String::with_capacity(xml.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let end = markup_end(xml, i).unwrap_or(bytes.len());
            out.push_str(&xml[i..end]);
            i = end;
        } else {
            let start = i;
            while i < bytes.len() && bytes[i] != b'<' {
                i += 1;
            }
            let segment = &xml[start..i];
            if !segment
                .chars()
                .all(|c| matches!(c, ' ' | '\t' | '\n' | '\r'))
            {
                out.push_str(segment);
            }
        }
    }
    out
}

fn strip_doctype(xml: &str) -> Option<String> {
    let bytes = xml.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'<'
            && xml[i..].starts_with("<!")
            && !xml[i..].starts_with("<!--")
            && !xml[i..].starts_with("<![CDATA[")
        {
            let end = markup_end(xml, i)?;
            if xml[i..].to_ascii_uppercase().starts_with("<!DOCTYPE") {
                return Some(format!("{}{}", &xml[..i], &xml[end..]));
            }
            i = end;
        } else {
            i += 1;
        }
    }
    None
}

/// Returns the byte offset just past the markup token beginning at
/// `start` (`<...>`, `<!--...-->`, `<![CDATA[...]]>`, `<?...?>`).
fn markup_end(xml: &str, start: usize) -> Option<usize> {
    let bytes = xml.as_bytes();
    if xml[start..].starts_with("<!--") {
        return xml[start + 4..]
            .find("-->")
            .map(|offset| start + 4 + offset + 3);
    }
    if xml[start..].starts_with("<![CDATA[") {
        return xml[start + 9..]
            .find("]]>")
            .map(|offset| start + 9 + offset + 3);
    }
    if xml[start..].starts_with("<?") {
        return xml[start + 2..]
            .find("?>")
            .map(|offset| start + 2 + offset + 2);
    }
    if xml[start..].starts_with("<!") {
        // DOCTYPE (with optional internal subset) or another
        // declaration: scan to the matching '>' outside quotes and
        // outside the bracketed internal subset.
        let mut i = start + 2;
        let mut quote: Option<u8> = None;
        let mut subset_depth = 0usize;
        while i < bytes.len() {
            let byte = bytes[i];
            if let Some(q) = quote {
                if byte == q {
                    quote = None;
                }
            } else {
                match byte {
                    b'"' | b'\'' => quote = Some(byte),
                    b'[' => subset_depth += 1,
                    b']' => subset_depth = subset_depth.saturating_sub(1),
                    b'>' if subset_depth == 0 => return Some(i + 1),
                    _ => {}
                }
            }
            i += 1;
        }
        return None;
    }
    // Ordinary start, empty-element, or end tag; respect quoted
    // attribute values.
    let mut i = start + 1;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let byte = bytes[i];
        if let Some(q) = quote {
            if byte == q {
                quote = None;
            }
        } else {
            match byte {
                b'"' | b'\'' => quote = Some(byte),
                b'>' => return Some(i + 1),
                _ => {}
            }
        }
        i += 1;
    }
    None
}
