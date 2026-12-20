//! Typed error enum for every canon-rs failure.

use std::fmt;

use crate::format::Format;

/// Every failure mode of the canon-rs contract is explicit and typed;
/// nothing degrades silently.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Malformed XML input (parse failure or unsupported XML construct).
    XmlParse(String),
    /// Malformed HTML input (HTML/XHTML parse failure).
    HtmlParse(String),
    /// XML canonicalization (C14N) refused the document.
    C14n(String),
    /// A namespace declaration carries a relative URI; canon's XML
    /// contract refuses relative namespace URIs.
    XmlRelativeNamespaceUri(String),
    /// Malformed JSON input.
    JsonParse(String),
    /// A JSON object repeats a key. Canon's strict JSON surface
    /// refuses duplicate object keys.
    JsonDuplicateKey(String),
    /// A JSON number could not be represented (integer beyond the
    /// supported `i128` range).
    JsonNumberOutOfRange(String),
    /// RFC 8785 JCS refuses non-finite numbers (NaN, infinities).
    JcsNonFiniteNumber,
    /// RFC 8785 JCS I-JSON refusal: an integer exceeds the IEEE 754
    /// double exact-integer range (abs > 2^53).
    JcsIntegerOutOfRange(String),
    /// RFC 8785 JCS refuses strings with lone surrogates (for keys).
    JcsInvalidUtf16(String),
    /// Malformed YAML input.
    YamlParse(String),
    /// YAML construct outside the supported canonical subset (see the
    /// README for the exact matched subset).
    YamlUnsupported(String),
    /// An unsupported format name was requested.
    UnsupportedFormat(String),
    /// An unsupported format/profile combination was requested.
    UnsupportedProfile {
        /// Requested format.
        format: Format,
        /// Requested profile name.
        profile: String,
    },
    /// The two compared inputs declared incompatible formats.
    CompareFormatMismatch {
        /// First format.
        first: Format,
        /// Second format.
        second: Format,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::XmlParse(message) => write!(f, "XML parse error: {message}"),
            Error::HtmlParse(message) => write!(f, "HTML parse error: {message}"),
            Error::C14n(message) => write!(f, "XML canonicalization error: {message}"),
            Error::XmlRelativeNamespaceUri(uri) => {
                write!(f, "Relative namespace URI not allowed: {uri}")
            }
            Error::JsonParse(message) => write!(f, "JSON parse error: {message}"),
            Error::JsonDuplicateKey(key) => write!(f, "duplicate key \"{key}\""),
            Error::JsonNumberOutOfRange(number) => {
                write!(f, "JSON number out of supported range: {number}")
            }
            Error::JcsNonFiniteNumber => {
                write!(f, "JCS input must be finite numbers")
            }
            Error::JcsIntegerOutOfRange(value) => write!(
                f,
                "JCS input must be I-JSON: {value} exceeds the IEEE 754 double range for exact integers"
            ),
            Error::JcsInvalidUtf16(key) => write!(
                f,
                "JCS keys must be valid UTF-16 (no lone surrogates): {key:?}"
            ),
            Error::YamlParse(message) => write!(f, "YAML parse error: {message}"),
            Error::YamlUnsupported(message) => {
                write!(f, "unsupported YAML construct: {message}")
            }
            Error::UnsupportedFormat(name) => write!(f, "Unsupported format: {name}"),
            Error::UnsupportedProfile { format, profile } => write!(
                f,
                "unsupported match profile for {format}: {profile}"
            ),
            Error::CompareFormatMismatch { first, second } => {
                write!(f, "Cannot compare different formats: {first} vs {second}")
            }
        }
    }
}

impl std::error::Error for Error {}

/// Convenience result alias.
pub type Result<T> = std::result::Result<T, Error>;
