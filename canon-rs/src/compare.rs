//! Comparison oracle types shared by all formats.

use std::fmt;

use crate::error::{Error, Result};
use crate::format::Format;

/// Comparison profiles mirroring Ruby Canon's preset match profiles.
///
/// XML supports all profiles (`Default`, `Strict`, `Rendered`,
/// `SpecFriendly`, `ContentOnly`, `Html4`, `Html5`). HTML supports all
/// of them. JSON and YAML support `Default`, `Strict`, `SpecFriendly`,
/// and `ContentOnly`; `Rendered`, `Html4`, and `Html5` are rejected
/// with [`crate::Error::UnsupportedProfile`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Profile {
    /// The format's default match options (Ruby Canon format defaults).
    #[default]
    Default,
    /// `:strict` — attribute/key order and every dimension significant.
    Strict,
    /// `:rendered` — text normalized, structural whitespace
    /// normalized, comments ignored, prefix spelling significant.
    Rendered,
    /// `:spec_friendly` — text/attributes normalized, structural
    /// whitespace and element position ignored, comments and prefix
    /// spelling ignored.
    SpecFriendly,
    /// `:content_only` — XML is canonicalized (C14N) before parsing;
    /// normalized text/attributes; structural whitespace, element
    /// position, comments, and prefix spelling ignored.
    ContentOnly,
    /// `:html4` — HTML4 profile: normalized attribute values, strict
    /// attribute order, element position ignored, comments ignored.
    Html4,
    /// `:html5` — HTML5 profile: strict attribute values and order,
    /// element position ignored, comments ignored.
    Html5,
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
            Profile::Html4 => "html4",
            Profile::Html5 => "html5",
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
    /// Name of the custom profile definition used, when the
    /// comparison ran under a [`ProfileDefinition`].
    pub profile_definition: Option<String>,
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
    /// Custom per-dimension match options; when set for the compared
    /// format they take precedence over the preset profile.
    pub custom: Option<CustomMatchOptions>,
}

impl CompareOptions {
    /// Options with the given profile.
    #[must_use]
    pub const fn new(profile: Profile) -> Self {
        CompareOptions {
            profile,
            custom: None,
        }
    }

    /// Options with custom per-dimension match options.
    #[must_use]
    pub const fn with_custom(mut self, custom: CustomMatchOptions) -> Self {
        self.custom = Some(custom);
        self
    }
}

/// Text-content match behavior for XML comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextBehavior {
    /// Exact text comparison.
    Strict,
    /// Whitespace-normalized text comparison.
    Normalize,
}

/// Attribute-value match behavior for XML comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AttributeValues {
    /// Exact attribute values.
    Strict,
    /// Whitespace-normalized attribute values.
    Normalize,
}

/// Attribute-order match behavior for XML comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AttributeOrder {
    /// Attribute order is significant.
    Strict,
    /// Attribute order is ignored.
    Ignore,
}

/// Element-position match behavior for XML comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ElementPosition {
    /// Element position is significant.
    Strict,
    /// Element position is ignored.
    Ignore,
}

/// Comment match behavior for XML comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommentsBehavior {
    /// Comment nodes are compared.
    Strict,
    /// Comment nodes are ignored.
    Ignore,
}

/// Namespace-prefix match behavior for XML comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NamespacePrefix {
    /// Namespace prefix spellings are significant.
    Significant,
    /// Namespace prefix spellings are ignored (URI sets compared).
    Ignore,
}

/// Key-order match behavior for JSON/YAML comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum KeyOrderBehavior {
    /// Mapping key order is significant.
    Strict,
    /// Mapping key order is ignored.
    #[default]
    Ignore,
}

/// Per-dimension XML match options — the custom match-option hash
/// (Ruby Canon's `match:` hash).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XmlMatchOptions {
    /// Text content behavior.
    pub text_content: TextBehavior,
    /// Attribute value behavior.
    pub attribute_values: AttributeValues,
    /// Attribute order behavior.
    pub attribute_order: AttributeOrder,
    /// Element position behavior.
    pub element_position: ElementPosition,
    /// Comment behavior.
    pub comments: CommentsBehavior,
    /// Namespace prefix behavior.
    pub namespace_prefix: NamespacePrefix,
    /// Canonicalize both inputs (C14N) before comparison.
    pub canonicalize_first: bool,
}

impl XmlMatchOptions {
    /// Expands a preset profile into its XML match options.
    #[must_use]
    pub fn from_profile(profile: Profile) -> Self {
        match profile {
            Profile::Default => XmlMatchOptions {
                text_content: TextBehavior::Strict,
                attribute_values: AttributeValues::Strict,
                attribute_order: AttributeOrder::Ignore,
                element_position: ElementPosition::Strict,
                comments: CommentsBehavior::Strict,
                namespace_prefix: NamespacePrefix::Significant,
                canonicalize_first: false,
            },
            Profile::Strict => XmlMatchOptions {
                text_content: TextBehavior::Strict,
                attribute_values: AttributeValues::Strict,
                attribute_order: AttributeOrder::Strict,
                element_position: ElementPosition::Strict,
                comments: CommentsBehavior::Strict,
                namespace_prefix: NamespacePrefix::Significant,
                canonicalize_first: false,
            },
            Profile::Rendered => XmlMatchOptions {
                text_content: TextBehavior::Normalize,
                attribute_values: AttributeValues::Strict,
                attribute_order: AttributeOrder::Ignore,
                element_position: ElementPosition::Strict,
                comments: CommentsBehavior::Ignore,
                namespace_prefix: NamespacePrefix::Significant,
                canonicalize_first: false,
            },
            Profile::SpecFriendly => XmlMatchOptions {
                text_content: TextBehavior::Normalize,
                attribute_values: AttributeValues::Normalize,
                attribute_order: AttributeOrder::Ignore,
                element_position: ElementPosition::Ignore,
                comments: CommentsBehavior::Ignore,
                namespace_prefix: NamespacePrefix::Ignore,
                canonicalize_first: false,
            },
            Profile::ContentOnly => XmlMatchOptions {
                text_content: TextBehavior::Normalize,
                attribute_values: AttributeValues::Normalize,
                attribute_order: AttributeOrder::Ignore,
                element_position: ElementPosition::Ignore,
                comments: CommentsBehavior::Ignore,
                namespace_prefix: NamespacePrefix::Ignore,
                canonicalize_first: true,
            },
            Profile::Html4 => XmlMatchOptions {
                text_content: TextBehavior::Normalize,
                attribute_values: AttributeValues::Normalize,
                attribute_order: AttributeOrder::Strict,
                element_position: ElementPosition::Ignore,
                comments: CommentsBehavior::Ignore,
                namespace_prefix: NamespacePrefix::Significant,
                canonicalize_first: false,
            },
            Profile::Html5 => XmlMatchOptions {
                text_content: TextBehavior::Normalize,
                attribute_values: AttributeValues::Strict,
                attribute_order: AttributeOrder::Strict,
                element_position: ElementPosition::Ignore,
                comments: CommentsBehavior::Ignore,
                namespace_prefix: NamespacePrefix::Significant,
                canonicalize_first: false,
            },
        }
    }
}

impl Default for XmlMatchOptions {
    fn default() -> Self {
        XmlMatchOptions::from_profile(Profile::Default)
    }
}

/// Per-dimension JSON match options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct JsonMatchOptions {
    /// Key order behavior.
    pub key_order: KeyOrderBehavior,
}

impl JsonMatchOptions {
    /// Expands a preset profile into its JSON match options.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnsupportedProfile`] for profiles JSON does
    /// not define (`Rendered`, `Html4`, `Html5`).
    pub fn from_profile(profile: Profile) -> Result<Self> {
        match profile {
            Profile::Strict => Ok(JsonMatchOptions {
                key_order: KeyOrderBehavior::Strict,
            }),
            Profile::Default | Profile::SpecFriendly | Profile::ContentOnly => {
                Ok(JsonMatchOptions::default())
            }
            Profile::Rendered | Profile::Html4 | Profile::Html5 => Err(Error::UnsupportedProfile {
                format: Format::Json,
                profile: profile.to_string(),
            }),
        }
    }
}

/// Per-dimension YAML match options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct YamlMatchOptions {
    /// Key order behavior.
    pub key_order: KeyOrderBehavior,
}

impl YamlMatchOptions {
    /// Expands a preset profile into its YAML match options.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnsupportedProfile`] for profiles YAML does
    /// not define (`Rendered`, `Html4`, `Html5`).
    pub fn from_profile(profile: Profile) -> Result<Self> {
        match profile {
            Profile::Strict => Ok(YamlMatchOptions {
                key_order: KeyOrderBehavior::Strict,
            }),
            Profile::Default | Profile::SpecFriendly | Profile::ContentOnly => {
                Ok(YamlMatchOptions::default())
            }
            Profile::Rendered | Profile::Html4 | Profile::Html5 => Err(Error::UnsupportedProfile {
                format: Format::Yaml,
                profile: profile.to_string(),
            }),
        }
    }
}

/// Custom per-dimension match options for the compared format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomMatchOptions {
    /// XML match options.
    Xml(XmlMatchOptions),
    /// JSON match options.
    Json(JsonMatchOptions),
    /// YAML match options.
    Yaml(YamlMatchOptions),
}

impl CustomMatchOptions {
    /// Expands a preset profile into custom options for `format`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnsupportedProfile`] for a format/profile
    /// combination the format does not define (`Rendered` for JSON and
    /// YAML; every profile for the comparison-only `String` format).
    pub fn from_profile(format: Format, profile: Profile) -> Result<Self> {
        match format {
            Format::Xml => Ok(CustomMatchOptions::Xml(XmlMatchOptions::from_profile(
                profile,
            ))),
            Format::Json => Ok(CustomMatchOptions::Json(JsonMatchOptions::from_profile(
                profile,
            )?)),
            Format::Yaml => Ok(CustomMatchOptions::Yaml(YamlMatchOptions::from_profile(
                profile,
            )?)),
            Format::Html | Format::Html4 | Format::Html5 => Ok(CustomMatchOptions::Xml(
                XmlMatchOptions::from_profile(profile),
            )),
            Format::String => Err(Error::UnsupportedProfile {
                format,
                profile: profile.to_string(),
            }),
        }
    }
}

/// A named custom match profile: a name plus the match options it
/// resolves to (Ruby Canon's `define_profile`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileDefinition {
    name: String,
    options: CustomMatchOptions,
}

impl ProfileDefinition {
    /// Defines a custom profile named `name` with `options`.
    #[must_use]
    pub fn new(name: impl Into<String>, options: CustomMatchOptions) -> Self {
        ProfileDefinition {
            name: name.into(),
            options,
        }
    }

    /// The profile's name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The profile's match options.
    #[must_use]
    pub fn options(&self) -> CustomMatchOptions {
        self.options
    }

    /// Compares two documents under this profile definition.
    ///
    /// # Errors
    ///
    /// Returns a typed [`Error`] for malformed input.
    pub fn diff(&self, format: Format, first: &str, second: &str) -> Result<ComparisonResult> {
        let mut result = crate::diff_with_match_options(format, first, second, &self.options)?;
        result.profile_definition = Some(self.name.clone());
        Ok(result)
    }

    /// True when the two documents are equivalent under this profile
    /// definition.
    ///
    /// # Errors
    ///
    /// Returns a typed [`Error`] for malformed input.
    pub fn equivalent(&self, format: Format, first: &str, second: &str) -> Result<bool> {
        Ok(self.diff(format, first, second)?.equivalent)
    }
}
