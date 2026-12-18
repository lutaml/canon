//! Input formats supported by the Canon contract.

use std::fmt;
use std::str::FromStr;

use crate::error::Error;

/// A canonicalizable / comparable document format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    /// XML — Inclusive Canonical XML 1.1 (C14N) canonical form.
    Xml,
    /// JSON — RFC 8785 JSON Canonicalization Scheme (JCS).
    Json,
    /// YAML — Canon's deterministic key-sorted YAML form.
    Yaml,
}

impl Format {
    /// Lowercase format name (`"xml"`, `"json"`, `"yaml"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Format::Xml => "xml",
            Format::Json => "json",
            Format::Yaml => "yaml",
        }
    }
}

impl fmt::Display for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Format {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "xml" => Ok(Format::Xml),
            "json" => Ok(Format::Json),
            "yaml" | "yml" => Ok(Format::Yaml),
            other => Err(Error::UnsupportedFormat(other.to_string())),
        }
    }
}
