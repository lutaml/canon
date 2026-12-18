//! Comparison oracle types shared by all formats.

use std::fmt;

use crate::format::Format;

/// Comparison profiles mirroring Ruby Canon's preset match profiles.
///
/// XML supports all profiles (`Default`, `Strict`, `Rendered`,
/// `SpecFriendly`, `ContentOnly`). JSON and YAML support `Default`,
/// `Strict`, `SpecFriendly`, and `ContentOnly`; `Rendered` is rejected
/// with [`crate::Error::UnsupportedProfile`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Profile {
    /// The format's default match options (Ruby Canon format defaults).
    #[default]
    Default,
    /// `:strict` — attribute/key order and every dimension significant.
    Strict,
    /// `:rendered` — XML only (text normalized, structural whitespace
    /// normalized, comments ignored, prefix spelling significant).
    Rendered,
    /// `:spec_friendly` — text/attributes normalized, structural
    /// whitespace and element position ignored, comments and prefix
    /// spelling ignored.
    SpecFriendly,
    /// `:content_only` — XML is canonicalized (C14N) before parsing;
    /// normalized text/attributes; structural whitespace, element
    /// position, comments, and prefix spelling ignored.
    ContentOnly,
}

impl Profile {
    /// Ruby Canon profile name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Profile::Default => "default",
            Profile::Strict => "strict",
            Profile::Rendered => "rendered",
            Profile::SpecFriendly => "spec_friendly",
            Profile::ContentOnly => "content_only",
        }
    }
}

impl fmt::Display for Profile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The match dimension a difference belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dimension {
    /// Element name or structure difference.
    ElementStructure,
    /// Text content difference.
    TextContent,
    /// Structural whitespace difference.
    StructuralWhitespace,
    /// Attribute presence difference.
    AttributePresence,
    /// Attribute order difference.
    AttributeOrder,
    /// Attribute value difference.
    AttributeValues,
    /// Element position/order difference.
    ElementPosition,
    /// Comment difference.
    Comments,
    /// Namespace declaration difference.
    NamespaceDeclarations,
    /// Namespace URI difference on an element.
    NamespaceUri,
    /// Processing instruction difference.
    ProcessingInstructions,
    /// Hash/mapping key order difference.
    KeyOrder,
    /// Structured value difference (JSON/YAML value tree).
    Value,
    /// Whitespace adjacency difference (report-only).
    WhitespaceAdjacency,
}

impl Dimension {
    /// Ruby Canon dimension symbol name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Dimension::ElementStructure => "element_structure",
            Dimension::TextContent => "text_content",
            Dimension::StructuralWhitespace => "structural_whitespace",
            Dimension::AttributePresence => "attribute_presence",
            Dimension::AttributeOrder => "attribute_order",
            Dimension::AttributeValues => "attribute_values",
            Dimension::ElementPosition => "element_position",
            Dimension::Comments => "comments",
            Dimension::NamespaceDeclarations => "namespace_declarations",
            Dimension::NamespaceUri => "namespace_uri",
            Dimension::ProcessingInstructions => "processing_instructions",
            Dimension::KeyOrder => "key_order",
            Dimension::Value => "value",
            Dimension::WhitespaceAdjacency => "whitespace_adjacency",
        }
    }
}

/// The Ruby Canon comparison-result code for a difference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DiffCode {
    /// `MISSING_ATTRIBUTE` (2).
    MissingAttribute,
    /// `MISSING_NODE` (3).
    MissingNode,
    /// `UNEQUAL_ATTRIBUTES` (4).
    UnequalAttributes,
    /// `UNEQUAL_COMMENTS` (5).
    UnequalComments,
    /// `UNEQUAL_DOCUMENTS` (6).
    UnequalDocuments,
    /// `UNEQUAL_ELEMENTS` (7).
    UnequalElements,
    /// `UNEQUAL_NODES_TYPES` (8).
    UnequalNodeTypes,
    /// `UNEQUAL_TEXT_CONTENTS` (9).
    UnequalTextContents,
    /// `MISSING_HASH_KEY` (10).
    MissingHashKey,
    /// `UNEQUAL_HASH_VALUES` (11).
    UnequalHashValues,
    /// `UNEQUAL_HASH_KEY_ORDER` (12).
    UnequalHashKeyOrder,
    /// `UNEQUAL_ARRAY_LENGTHS` (13).
    UnequalArrayLengths,
    /// `UNEQUAL_ARRAY_ELEMENTS` (14).
    UnequalArrayElements,
    /// `UNEQUAL_TYPES` (15).
    UnequalTypes,
    /// `UNEQUAL_PRIMITIVES` (16).
    UnequalPrimitives,
}

impl DiffCode {
    /// Ruby Canon snake_case diff code name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            DiffCode::MissingAttribute => "missing_attribute",
            DiffCode::MissingNode => "missing_node",
            DiffCode::UnequalAttributes => "unequal_attributes",
            DiffCode::UnequalComments => "unequal_comments",
            DiffCode::UnequalDocuments => "unequal_documents",
            DiffCode::UnequalElements => "unequal_elements",
            DiffCode::UnequalNodeTypes => "unequal_node_types",
            DiffCode::UnequalTextContents => "unequal_text_contents",
            DiffCode::MissingHashKey => "missing_hash_key",
            DiffCode::UnequalHashValues => "unequal_hash_values",
            DiffCode::UnequalHashKeyOrder => "unequal_hash_key_order",
            DiffCode::UnequalArrayLengths => "unequal_array_lengths",
            DiffCode::UnequalArrayElements => "unequal_array_elements",
            DiffCode::UnequalTypes => "unequal_types",
            DiffCode::UnequalPrimitives => "unequal_primitives",
        }
    }
}

/// Structured value carried by a JSON/YAML difference.
#[derive(Debug, Clone, PartialEq)]
pub enum DiffValue {
    /// JSON/YAML null.
    Null,
    /// Boolean.
    Bool(bool),
    /// Integer.
    Int(i128),
    /// Floating-point number.
    Float(f64),
    /// String.
    String(String),
    /// Array / YAML sequence.
    Sequence(Vec<DiffValue>),
    /// Object / YAML mapping (ordered key-value pairs).
    Mapping(Vec<(DiffValue, DiffValue)>),
}

impl DiffValue {
    /// Convert a JSON value tree into its diff form.
    #[must_use]
    pub fn from_json(value: &crate::json::JsonValue) -> DiffValue {
        use crate::json::{JsonNumber, JsonValue};
        match value {
            JsonValue::Null => DiffValue::Null,
            JsonValue::Bool(b) => DiffValue::Bool(*b),
            JsonValue::Number(JsonNumber::Int(i)) => DiffValue::Int(*i),
            JsonValue::Number(JsonNumber::Float(f)) => DiffValue::Float(*f),
            JsonValue::String(s) => DiffValue::String(s.clone()),
            JsonValue::Array(items) => {
                DiffValue::Sequence(items.iter().map(DiffValue::from_json).collect())
            }
            JsonValue::Object(entries) => DiffValue::Mapping(
                entries
                    .iter()
                    .map(|(k, v)| (DiffValue::String(k.clone()), DiffValue::from_json(v)))
                    .collect(),
            ),
        }
    }

    /// Convert a YAML value tree into its diff form.
    #[must_use]
    pub fn from_yaml(value: &crate::yaml::YamlValue) -> DiffValue {
        use crate::yaml::YamlValue;
        match value {
            YamlValue::Null => DiffValue::Null,
            YamlValue::Bool(b) => DiffValue::Bool(*b),
            YamlValue::Int(i) => DiffValue::Int(*i),
            YamlValue::Float(f) => DiffValue::Float(*f),
            YamlValue::String(s) => DiffValue::String(s.clone()),
            YamlValue::Date(s) => DiffValue::String(s.clone()),
            YamlValue::Symbol(s) => DiffValue::String(format!(":{s}")),
            YamlValue::Sequence(items) => {
                DiffValue::Sequence(items.iter().map(DiffValue::from_yaml).collect())
            }
            YamlValue::Mapping(entries) => DiffValue::Mapping(
                entries
                    .iter()
                    .map(|(k, v)| (DiffValue::from_yaml(k), DiffValue::from_yaml(v)))
                    .collect(),
            ),
        }
    }
}

/// One structured difference between two documents.
#[derive(Debug, Clone, PartialEq)]
pub struct Difference {
    /// Path to the difference. For JSON/YAML this is Ruby Canon's path
    /// shape (`outer.inner`, `items[1]`, `(key order)`); for XML it is
    /// an element path (`/root[1]/item[1]`) or empty at document root.
    pub path: String,
    /// Match dimension the difference belongs to.
    pub dimension: Dimension,
    /// Comparison-result code.
    pub code: DiffCode,
    /// Human-readable reason.
    pub reason: String,
    /// Value on the first side (when meaningful).
    pub value_a: Option<DiffValue>,
    /// Value on the second side (when meaningful).
    pub value_b: Option<DiffValue>,
    /// Whether the difference is normative (affects equivalence).
    pub normative: bool,
}

/// Result of a comparison (`diff` / `equivalent_with_diff`).
#[derive(Debug, Clone, PartialEq)]
pub struct ComparisonResult {
    /// Compared format.
    pub format: Format,
    /// Profile used for the comparison.
    pub profile: Profile,
    /// Structured differences (empty when equivalent).
    pub differences: Vec<Difference>,
    /// True when no normative difference exists.
    pub equivalent: bool,
}

impl ComparisonResult {
    /// True when the documents are canonically equivalent.
    #[must_use]
    pub fn is_equivalent(&self) -> bool {
        self.equivalent
    }

    /// Iterator over normative differences.
    pub fn normative_differences(&self) -> impl Iterator<Item = &Difference> {
        self.differences.iter().filter(|d| d.normative)
    }

    /// Iterator over informative (non-normative) differences.
    pub fn informative_differences(&self) -> impl Iterator<Item = &Difference> {
        self.differences.iter().filter(|d| !d.normative)
    }

    /// A one-line summary mirroring Ruby Canon's
    /// `ComparisonResult#summary` shape for the first difference.
    #[must_use]
    pub fn summary(&self) -> String {
        if self.equivalent {
            return "Equivalent".to_string();
        }
        let Some(diff) = self
            .normative_differences()
            .next()
            .or_else(|| self.differences.first())
        else {
            return "Not equivalent".to_string();
        };
        if diff.path.is_empty() {
            format!("Not equivalent: {}", diff.reason)
        } else {
            format!("Not equivalent: {} at {}", diff.reason, diff.path)
        }
    }
}

/// Options for comparison calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CompareOptions {
    /// Match profile to use.
    pub profile: Profile,
}

impl CompareOptions {
    /// Options with the given profile.
    #[must_use]
    pub const fn new(profile: Profile) -> Self {
        CompareOptions { profile }
    }
}
