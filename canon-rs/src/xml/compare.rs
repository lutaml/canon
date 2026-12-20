//! XML comparison oracle and structured diff matching Ruby Canon's
//! DOM comparator semantics (XML/YAML/JSON-equivalent profiles).

use std::collections::BTreeMap;

use leptris::{Document, Element as LeptrisElement, NodeKind};

use crate::compare::{DiffCode, DiffValue, Difference, Dimension, Profile};
use crate::error::{Error, Result};
use crate::util::{
    is_ascii_whitespace_only, normalize_line_endings, normalize_text_ascii, normalize_text_unicode,
};
use crate::xml::c14n;

const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

/// Outcome of comparing two XML documents.
#[derive(Debug, Clone, PartialEq)]
pub struct XmlComparison {
    /// Structured differences.
    pub differences: Vec<Difference>,
    /// True when no normative difference exists.
    pub equivalent: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TextBehavior {
    Strict,
    Normalize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AttributeValues {
    Strict,
    Normalize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AttributeOrder {
    Strict,
    Ignore,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ElementPosition {
    Strict,
    Ignore,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CommentsBehavior {
    Strict,
    Ignore,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NamespacePrefix {
    Significant,
    Ignore,
}

#[derive(Clone, Copy)]
struct XmlCompareOptions {
    text_content: TextBehavior,
    attribute_values: AttributeValues,
    attribute_order: AttributeOrder,
    element_position: ElementPosition,
    comments: CommentsBehavior,
    namespace_prefix: NamespacePrefix,
    canonicalize_first: bool,
}

impl XmlCompareOptions {
    fn resolve(profile: Profile) -> XmlCompareOptions {
        match profile {
            Profile::Default => XmlCompareOptions {
                text_content: TextBehavior::Strict,
                attribute_values: AttributeValues::Strict,
                attribute_order: AttributeOrder::Ignore,
                element_position: ElementPosition::Strict,
                comments: CommentsBehavior::Strict,
                namespace_prefix: NamespacePrefix::Significant,
                canonicalize_first: false,
            },
            Profile::Strict => XmlCompareOptions {
                text_content: TextBehavior::Strict,
                attribute_values: AttributeValues::Strict,
                attribute_order: AttributeOrder::Strict,
                element_position: ElementPosition::Strict,
                comments: CommentsBehavior::Strict,
                namespace_prefix: NamespacePrefix::Significant,
                canonicalize_first: false,
            },
            Profile::Rendered => XmlCompareOptions {
                text_content: TextBehavior::Normalize,
                attribute_values: AttributeValues::Strict,
                attribute_order: AttributeOrder::Ignore,
                element_position: ElementPosition::Strict,
                comments: CommentsBehavior::Ignore,
                namespace_prefix: NamespacePrefix::Significant,
                canonicalize_first: false,
            },
            Profile::SpecFriendly => XmlCompareOptions {
                text_content: TextBehavior::Normalize,
                attribute_values: AttributeValues::Normalize,
                attribute_order: AttributeOrder::Ignore,
                element_position: ElementPosition::Ignore,
                comments: CommentsBehavior::Ignore,
                namespace_prefix: NamespacePrefix::Ignore,
                canonicalize_first: false,
            },
            Profile::ContentOnly => XmlCompareOptions {
                text_content: TextBehavior::Normalize,
                attribute_values: AttributeValues::Normalize,
                attribute_order: AttributeOrder::Ignore,
                element_position: ElementPosition::Ignore,
                comments: CommentsBehavior::Ignore,
                namespace_prefix: NamespacePrefix::Ignore,
                canonicalize_first: true,
            },
        }
    }
}

/// Compares two XML documents under a Ruby Canon profile.
///
/// # Errors
///
/// Returns parse/canonicalization errors for malformed XML or relative
/// namespace URIs.
pub fn compare_with(first: &str, second: &str, profile: Profile) -> Result<XmlComparison> {
    let options = XmlCompareOptions::resolve(profile);
    let source_a = if options.canonicalize_first {
        c14n::canonicalize(first, false)?
    } else {
        first.to_string()
    };
    let source_b = if options.canonicalize_first {
        c14n::canonicalize(second, false)?
    } else {
        second.to_string()
    };
    let doc_a = c14n::parse_document(&source_a)?;
    let doc_b = c14n::parse_document(&source_b)?;
    c14n::validate_namespaces(&doc_a)?;
    c14n::validate_namespaces(&doc_b)?;
    let element_a = doc_a
        .root()
        .ok_or_else(|| Error::XmlParse("document has no root element".to_string()))?;
    let element_b = doc_b
        .root()
        .ok_or_else(|| Error::XmlParse("document has no root element".to_string()))?;
    let root_a = build_element(&element_a, &BTreeMap::new())?;
    let root_b = build_element(&element_b, &BTreeMap::new())?;
    let mut differences = Vec::new();
    let root_path = format!("/{}[1]", root_a.local);
    let mut equivalent = compare_elements(&root_a, &root_b, &root_path, &options, &mut differences);
    if !compare_document_siblings(&doc_a, &doc_b, &options, &mut differences) {
        equivalent = false;
    }
    Ok(XmlComparison {
        differences,
        equivalent,
    })
}

#[derive(Debug, Clone)]
struct XmlAttribute {
    local: String,
    namespace: Option<String>,
    value: String,
}

impl XmlAttribute {
    fn expanded_name(&self) -> String {
        match &self.namespace {
            Some(uri) if !uri.is_empty() => format!("{{{uri}}}{}", self.local),
            _ => self.local.clone(),
        }
    }
}

#[derive(Debug, Clone)]
struct XmlElement {
    local: String,
    namespace: Option<String>,
    attributes: Vec<XmlAttribute>,
    /// In-scope namespace bindings: `""` is the default namespace.
    scope: BTreeMap<String, String>,
    children: Vec<XmlNode>,
}

#[derive(Debug, Clone)]
enum XmlNode {
    Element(XmlElement),
    Text(String),
    Comment(String),
    ProcessingInstruction { target: String, data: String },
}

impl XmlNode {
    fn kind_name(&self) -> &'static str {
        match self {
            XmlNode::Element(_) => "element",
            XmlNode::Text(_) => "text",
            XmlNode::Comment(_) => "comment",
            XmlNode::ProcessingInstruction { .. } => "processing instruction",
        }
    }
}

fn build_element(
    element: &LeptrisElement<'_>,
    parent_scope: &BTreeMap<String, String>,
) -> Result<XmlElement> {
    let local = element.name().to_string();
    let namespace = element.namespace_uri().map(str::to_string);
    let mut scope = parent_scope.clone();
    for decl in element.namespace_declarations() {
        let prefix = decl.prefix.unwrap_or_default();
        if prefix == "xml" && decl.uri == XML_NS {
            continue;
        }
        scope.insert(prefix.to_string(), decl.uri.to_string());
    }
    let mut attributes = Vec::new();
    let rows = element
        .attribute_rows()
        .map_err(|error| Error::XmlParse(error.to_string()))?;
    for row in rows {
        let local = match row.prefix.as_deref() {
            Some(prefix) => row
                .name
                .strip_prefix(prefix)
                .and_then(|rest| rest.strip_prefix(':'))
                .unwrap_or(&row.name)
                .to_string(),
            None => row.name.clone(),
        };
        attributes.push(XmlAttribute {
            local,
            namespace: row.namespace,
            value: row.value,
        });
    }
    let mut children: Vec<XmlNode> = Vec::new();
    for child in element.child_nodes() {
        match child.kind() {
            NodeKind::Element => {
                let child_element = child.element().ok_or_else(|| {
                    Error::XmlParse("element node without an element".to_string())
                })?;
                let element = build_element(&child_element, &scope)?;
                children.push(XmlNode::Element(element));
            }
            NodeKind::Text | NodeKind::CData => {
                if let Some(text) = child.text() {
                    push_text(&mut children, text);
                }
            }
            NodeKind::Comment => {
                if let Some(text) = child.text() {
                    children.push(XmlNode::Comment(text.to_string()));
                }
            }
            NodeKind::Pi => {
                let target = child.pi_target().unwrap_or_default().to_string();
                let data = child.text().unwrap_or_default().to_string();
                children.push(XmlNode::ProcessingInstruction { target, data });
            }
            _ => {}
        }
    }
    Ok(XmlElement {
        local,
        namespace,
        attributes,
        scope,
        children,
    })
}

#[derive(Debug, Clone, PartialEq)]
enum DocumentSibling {
    Comment(String),
    ProcessingInstruction { target: String, data: String },
}

fn document_siblings(doc: &Document) -> Vec<DocumentSibling> {
    let mut siblings = Vec::new();
    for node in doc.children() {
        match node.kind() {
            NodeKind::Comment => {
                if let Some(text) = node.text() {
                    siblings.push(DocumentSibling::Comment(text.to_string()));
                }
            }
            NodeKind::Pi => siblings.push(DocumentSibling::ProcessingInstruction {
                target: node.pi_target().unwrap_or_default().to_string(),
                data: node.text().unwrap_or_default().to_string(),
            }),
            _ => {}
        }
    }
    siblings
}

fn document_sibling_value(siblings: &[DocumentSibling]) -> DiffValue {
    DiffValue::Sequence(
        siblings
            .iter()
            .map(|sibling| match sibling {
                DocumentSibling::Comment(text) => DiffValue::String(format!("<!--{text}-->")),
                DocumentSibling::ProcessingInstruction { target, data } => {
                    DiffValue::String(format!("<?{target} {data}?>"))
                }
            })
            .collect(),
    )
}

fn push_document_sibling_diff(
    differences: &mut Vec<Difference>,
    code: DiffCode,
    reason: &str,
    a: &DocumentSibling,
    b: &DocumentSibling,
) {
    push_diff(
        differences,
        "",
        Dimension::TextContent,
        code,
        reason.to_string(),
        Some(document_sibling_value(std::slice::from_ref(a))),
        Some(document_sibling_value(std::slice::from_ref(b))),
        true,
    );
}

/// Compares document-level comments and processing instructions
/// around the root element (Ruby Canon's `compare_document_siblings`).
fn compare_document_siblings(
    doc_a: &Document,
    doc_b: &Document,
    options: &XmlCompareOptions,
    differences: &mut Vec<Difference>,
) -> bool {
    let siblings_a = document_siblings(doc_a);
    let siblings_b = document_siblings(doc_b);
    if siblings_a.len() != siblings_b.len() {
        push_diff(
            differences,
            "",
            Dimension::TextContent,
            DiffCode::MissingNode,
            "document-level comments/processing instructions differ".to_string(),
            Some(document_sibling_value(&siblings_a)),
            Some(document_sibling_value(&siblings_b)),
            true,
        );
        return false;
    }
    let mut result = true;
    for (a, b) in siblings_a.iter().zip(&siblings_b) {
        match (a, b) {
            (DocumentSibling::Comment(text_a), DocumentSibling::Comment(text_b)) => {
                if options.comments == CommentsBehavior::Strict && text_a != text_b {
                    push_document_sibling_diff(
                        differences,
                        DiffCode::UnequalNodeTypes,
                        "document-level comments differ",
                        a,
                        b,
                    );
                    result = false;
                }
            }
            (
                DocumentSibling::ProcessingInstruction {
                    target: target_a,
                    data: data_a,
                },
                DocumentSibling::ProcessingInstruction {
                    target: target_b,
                    data: data_b,
                },
            ) => {
                if target_a != target_b {
                    push_document_sibling_diff(
                        differences,
                        DiffCode::UnequalNodeTypes,
                        "document-level processing instructions differ",
                        a,
                        b,
                    );
                    result = false;
                } else if data_a != data_b {
                    push_document_sibling_diff(
                        differences,
                        DiffCode::UnequalTextContents,
                        "document-level processing instruction content differs",
                        a,
                        b,
                    );
                    result = false;
                }
            }
            _ => {
                push_document_sibling_diff(
                    differences,
                    DiffCode::UnequalNodeTypes,
                    "document-level node types differ",
                    a,
                    b,
                );
                result = false;
            }
        }
    }
    result
}

fn push_text(children: &mut Vec<XmlNode>, text: &str) {
    if let Some(XmlNode::Text(existing)) = children.last_mut() {
        existing.push_str(text);
    } else {
        children.push(XmlNode::Text(text.to_string()));
    }
}

fn whitespace_preserved(element: &XmlElement) -> bool {
    for attr in &element.attributes {
        if attr.local == "space" && attr.namespace.as_deref() == Some(XML_NS) {
            if attr.value == "preserve" {
                return true;
            }
            if attr.value == "default" {
                return false;
            }
        }
    }
    false
}

fn is_whitespace_only_for_exclusion(text: &str) -> bool {
    if text.is_empty() || is_ascii_whitespace_only(text) {
        return true;
    }
    if text.contains('\u{00a0}') {
        return false;
    }
    normalize_text_unicode(text).is_empty()
}

fn visible_children<'a>(element: &'a XmlElement, options: &XmlCompareOptions) -> Vec<&'a XmlNode> {
    let preserve = whitespace_preserved(element) && options.text_content == TextBehavior::Strict;
    element
        .children
        .iter()
        .filter(|child| match child {
            XmlNode::Text(text) => !(is_whitespace_only_for_exclusion(text) && !preserve),
            XmlNode::Comment(_) => options.comments == CommentsBehavior::Strict,
            XmlNode::Element(_) | XmlNode::ProcessingInstruction { .. } => true,
        })
        .collect()
}

fn element_label(element: &XmlElement) -> String {
    match &element.namespace {
        Some(uri) if !uri.is_empty() => format!("{{{uri}}}{}", element.local),
        _ => element.local.clone(),
    }
}

fn extra_child_dimension(node: &XmlNode) -> Dimension {
    match node {
        XmlNode::Element(_) => Dimension::ElementStructure,
        XmlNode::Text(_) => Dimension::TextContent,
        XmlNode::Comment(_) => Dimension::Comments,
        XmlNode::ProcessingInstruction { .. } => Dimension::ProcessingInstructions,
    }
}

fn extra_child_code(node: &XmlNode) -> DiffCode {
    match node {
        XmlNode::Comment(_) => DiffCode::UnequalComments,
        XmlNode::Text(_) => DiffCode::UnequalTextContents,
        XmlNode::Element(_) | XmlNode::ProcessingInstruction { .. } => DiffCode::MissingNode,
    }
}

#[allow(clippy::too_many_arguments)]
fn push_diff(
    differences: &mut Vec<Difference>,
    path: &str,
    dimension: Dimension,
    code: DiffCode,
    reason: String,
    value_a: Option<DiffValue>,
    value_b: Option<DiffValue>,
    normative: bool,
) {
    differences.push(Difference {
        path: path.to_string(),
        dimension,
        code,
        reason,
        value_a,
        value_b,
        normative,
    });
}

fn node_summary(node: &XmlNode) -> DiffValue {
    match node {
        XmlNode::Element(element) => DiffValue::String(element_label(element)),
        XmlNode::Text(text) => DiffValue::String(text.clone()),
        XmlNode::Comment(text) => DiffValue::String(text.clone()),
        XmlNode::ProcessingInstruction { target, data } => {
            DiffValue::String(format!("{target} {data}"))
        }
    }
}

fn compare_elements(
    a: &XmlElement,
    b: &XmlElement,
    path: &str,
    options: &XmlCompareOptions,
    differences: &mut Vec<Difference>,
) -> bool {
    if a.local != b.local {
        push_diff(
            differences,
            path,
            Dimension::ElementStructure,
            DiffCode::UnequalElements,
            format!("elements differ: {} vs {}", a.local, b.local),
            Some(DiffValue::String(a.local.clone())),
            Some(DiffValue::String(b.local.clone())),
            true,
        );
        return false;
    }
    if a.namespace != b.namespace {
        push_diff(
            differences,
            path,
            Dimension::NamespaceUri,
            DiffCode::UnequalElements,
            format!(
                "namespace URIs differ: {:?} vs {:?}",
                a.namespace, b.namespace
            ),
            Some(DiffValue::String(element_label(a))),
            Some(DiffValue::String(element_label(b))),
            true,
        );
        return false;
    }
    let mut result = true;
    if !compare_namespaces(a, b, path, options, differences) {
        result = false;
    }
    if !compare_attributes(a, b, path, options, differences) {
        result = false;
    }
    if !compare_children(a, b, path, options, differences) {
        result = false;
    }
    result
}

fn compare_namespaces(
    a: &XmlElement,
    b: &XmlElement,
    path: &str,
    options: &XmlCompareOptions,
    differences: &mut Vec<Difference>,
) -> bool {
    match options.namespace_prefix {
        NamespacePrefix::Significant => {
            if a.scope == b.scope {
                true
            } else {
                push_diff(
                    differences,
                    path,
                    Dimension::NamespaceDeclarations,
                    DiffCode::UnequalAttributes,
                    "namespace declarations differ".to_string(),
                    Some(DiffValue::Sequence(
                        a.scope
                            .iter()
                            .map(|(k, v)| {
                                DiffValue::String(format!("xmlns{}={v}", prefix_suffix(k)))
                            })
                            .collect(),
                    )),
                    Some(DiffValue::Sequence(
                        b.scope
                            .iter()
                            .map(|(k, v)| {
                                DiffValue::String(format!("xmlns{}={v}", prefix_suffix(k)))
                            })
                            .collect(),
                    )),
                    true,
                );
                false
            }
        }
        NamespacePrefix::Ignore => {
            let mut uris_a: Vec<&String> = a.scope.values().collect();
            let mut uris_b: Vec<&String> = b.scope.values().collect();
            uris_a.sort();
            uris_a.dedup();
            uris_b.sort();
            uris_b.dedup();
            if uris_a == uris_b {
                true
            } else {
                let missing: Vec<String> = uris_a
                    .iter()
                    .filter(|uri| !uris_b.contains(uri))
                    .map(|uri| (*uri).clone())
                    .collect();
                let extra: Vec<String> = uris_b
                    .iter()
                    .filter(|uri| !uris_a.contains(uri))
                    .map(|uri| (*uri).clone())
                    .collect();
                let mut reason = String::new();
                if !missing.is_empty() {
                    reason.push_str(&format!("removed URIs: {}", missing.join(", ")));
                }
                if !extra.is_empty() {
                    if !reason.is_empty() {
                        reason.push_str("; ");
                    }
                    reason.push_str(&format!("added URIs: {}", extra.join(", ")));
                }
                push_diff(
                    differences,
                    path,
                    Dimension::NamespaceDeclarations,
                    DiffCode::UnequalAttributes,
                    reason,
                    None,
                    None,
                    true,
                );
                false
            }
        }
    }
}

fn prefix_suffix(prefix: &str) -> String {
    if prefix.is_empty() {
        String::new()
    } else {
        format!(":{prefix}")
    }
}

fn processed_attributes(
    element: &XmlElement,
    options: &XmlCompareOptions,
) -> Vec<(String, String)> {
    element
        .attributes
        .iter()
        .map(|attr| {
            let value = match options.attribute_values {
                AttributeValues::Strict => attr.value.clone(),
                AttributeValues::Normalize => normalize_text_unicode(&attr.value),
            };
            (attr.expanded_name(), value)
        })
        .collect()
}

fn compare_attributes(
    a: &XmlElement,
    b: &XmlElement,
    path: &str,
    options: &XmlCompareOptions,
    differences: &mut Vec<Difference>,
) -> bool {
    let attrs_a = processed_attributes(a, options);
    let attrs_b = processed_attributes(b, options);

    let keys_a: Vec<&str> = attrs_a.iter().map(|(k, _)| k.as_str()).collect();
    let keys_b: Vec<&str> = attrs_b.iter().map(|(k, _)| k.as_str()).collect();

    let mut sorted_a = keys_a.clone();
    let mut sorted_b = keys_b.clone();
    sorted_a.sort_unstable();
    sorted_b.sort_unstable();

    match options.attribute_order {
        AttributeOrder::Strict => {
            if keys_a != keys_b {
                if sorted_a == sorted_b {
                    push_diff(
                        differences,
                        path,
                        Dimension::AttributeOrder,
                        DiffCode::UnequalAttributes,
                        "attribute order differs".to_string(),
                        attr_names_value(&keys_a),
                        attr_names_value(&keys_b),
                        true,
                    );
                    return false;
                }
                push_diff(
                    differences,
                    path,
                    Dimension::AttributePresence,
                    DiffCode::MissingAttribute,
                    "attributes differ: missing or extra attributes".to_string(),
                    attr_names_value(&keys_a),
                    attr_names_value(&keys_b),
                    true,
                );
                return false;
            }
            compare_attribute_values(&attrs_a, &attrs_b, path, differences)
        }
        AttributeOrder::Ignore => {
            if sorted_a != sorted_b {
                push_diff(
                    differences,
                    path,
                    Dimension::AttributePresence,
                    DiffCode::MissingAttribute,
                    "attributes differ: missing or extra attributes".to_string(),
                    attr_names_value(&keys_a),
                    attr_names_value(&keys_b),
                    true,
                );
                return false;
            }
            if keys_a != keys_b {
                push_diff(
                    differences,
                    path,
                    Dimension::AttributeOrder,
                    DiffCode::UnequalAttributes,
                    "attribute order differs".to_string(),
                    attr_names_value(&keys_a),
                    attr_names_value(&keys_b),
                    false,
                );
            }
            let mut sorted_attrs_a = attrs_a.clone();
            let mut sorted_attrs_b = attrs_b.clone();
            sorted_attrs_a.sort_by(|x, y| x.0.cmp(&y.0));
            sorted_attrs_b.sort_by(|x, y| x.0.cmp(&y.0));
            compare_attribute_values(&sorted_attrs_a, &sorted_attrs_b, path, differences)
        }
    }
}

fn attr_names_value(keys: &[&str]) -> Option<DiffValue> {
    Some(DiffValue::Sequence(
        keys.iter()
            .map(|k| DiffValue::String((*k).to_string()))
            .collect(),
    ))
}

fn compare_attribute_values(
    attrs_a: &[(String, String)],
    attrs_b: &[(String, String)],
    path: &str,
    differences: &mut Vec<Difference>,
) -> bool {
    for (name, value) in attrs_a {
        let Some((_, other)) = attrs_b.iter().find(|(key, _)| key == name) else {
            push_diff(
                differences,
                path,
                Dimension::AttributePresence,
                DiffCode::MissingAttribute,
                format!("missing attribute: {name}"),
                Some(DiffValue::String(value.clone())),
                None,
                true,
            );
            return false;
        };
        if other != value {
            push_diff(
                differences,
                path,
                Dimension::AttributeValues,
                DiffCode::UnequalAttributes,
                format!("attribute values differ: {name}: {value:?} vs {other:?}"),
                Some(DiffValue::String(value.clone())),
                Some(DiffValue::String(other.clone())),
                true,
            );
            return false;
        }
    }
    true
}

fn compare_children(
    a: &XmlElement,
    b: &XmlElement,
    path: &str,
    options: &XmlCompareOptions,
    differences: &mut Vec<Difference>,
) -> bool {
    if options.comments == CommentsBehavior::Ignore {
        let comments_a = collect_comments(&a.children);
        let comments_b = collect_comments(&b.children);
        if comments_a != comments_b {
            push_diff(
                differences,
                path,
                Dimension::Comments,
                DiffCode::UnequalComments,
                "comments differ".to_string(),
                Some(DiffValue::Sequence(
                    comments_a.into_iter().map(DiffValue::String).collect(),
                )),
                Some(DiffValue::Sequence(
                    comments_b.into_iter().map(DiffValue::String).collect(),
                )),
                false,
            );
        }
    }

    let children_a = visible_children(a, options);
    let children_b = visible_children(b, options);

    if children_a.is_empty() && children_b.is_empty() {
        return true;
    }

    let all_elements_a = children_a
        .iter()
        .all(|node| matches!(node, XmlNode::Element(_)));
    let all_elements_b = children_b
        .iter()
        .all(|node| matches!(node, XmlNode::Element(_)));

    if !children_a.is_empty() && !children_b.is_empty() && all_elements_a && all_elements_b {
        compare_element_children(&children_a, &children_b, path, options, differences)
    } else {
        compare_positional_children(&children_a, &children_b, path, options, differences)
    }
}

fn collect_comments(children: &[XmlNode]) -> Vec<String> {
    children
        .iter()
        .filter_map(|node| match node {
            XmlNode::Comment(text) => Some(normalize_line_endings(text)),
            _ => None,
        })
        .collect()
}

fn element_position_path(parent_path: &str, element: &XmlElement, ordinal: usize) -> String {
    format!("{parent_path}/{}[{}]", element.local, ordinal + 1)
}

#[derive(Clone, Copy)]
enum MatchEntry {
    Matched {
        idx1: usize,
        idx2: usize,
        pos1: usize,
        pos2: usize,
        ordinal: usize,
    },
    Deleted {
        idx1: usize,
        ordinal: usize,
    },
    Inserted {
        idx2: usize,
        ordinal: usize,
    },
}

fn identity_value(element: &XmlElement) -> Option<String> {
    for attr_name in ["id", "ref", "name", "key", "class"] {
        if let Some(attr) = element
            .attributes
            .iter()
            .find(|attr| attr.local == attr_name)
        {
            return Some(attr.value.clone());
        }
    }
    None
}

fn compare_element_children(
    children_a: &[&XmlNode],
    children_b: &[&XmlNode],
    path: &str,
    options: &XmlCompareOptions,
    differences: &mut Vec<Difference>,
) -> bool {
    let elems_a: Vec<(usize, &XmlElement)> = children_a
        .iter()
        .enumerate()
        .filter_map(|(index, node)| match node {
            XmlNode::Element(element) => Some((index, element)),
            _ => None,
        })
        .collect();
    let elems_b: Vec<(usize, &XmlElement)> = children_b
        .iter()
        .enumerate()
        .filter_map(|(index, node)| match node {
            XmlNode::Element(element) => Some((index, element)),
            _ => None,
        })
        .collect();

    let mut matched_a = vec![false; elems_a.len()];
    let mut matched_b = vec![false; elems_b.len()];
    let mut entries: Vec<MatchEntry> = Vec::new();

    // Pass 1: identity attributes (name#identity, last duplicate wins).
    let mut map_a: Vec<(String, usize)> = Vec::new();
    for (index, (_, element)) in elems_a.iter().enumerate() {
        if let Some(identity) = identity_value(element) {
            let key = format!("{}#{identity}", element.local);
            if let Some(existing) = map_a.iter_mut().find(|(k, _)| *k == key) {
                existing.1 = index;
            } else {
                map_a.push((key, index));
            }
        }
    }
    let mut map_b: Vec<(String, usize)> = Vec::new();
    for (index, (_, element)) in elems_b.iter().enumerate() {
        if let Some(identity) = identity_value(element) {
            let key = format!("{}#{identity}", element.local);
            if let Some(existing) = map_b.iter_mut().find(|(k, _)| *k == key) {
                existing.1 = index;
            } else {
                map_b.push((key, index));
            }
        }
    }
    for (key, idx_a) in &map_a {
        if let Some((_, idx_b)) = map_b.iter().find(|(k, _)| k == key) {
            if !matched_a[*idx_a] && !matched_b[*idx_b] {
                matched_a[*idx_a] = true;
                matched_b[*idx_b] = true;
                entries.push(MatchEntry::Matched {
                    idx1: *idx_a,
                    idx2: *idx_b,
                    pos1: elems_a[*idx_a].0,
                    pos2: elems_b[*idx_b].0,
                    ordinal: elems_a[*idx_a].0,
                });
            }
        }
    }

    // Pass 2: unmatched elements grouped by (local name, namespace)
    // and paired by order.
    let unmatched_a: Vec<usize> = (0..elems_a.len())
        .filter(|index| !matched_a[*index])
        .collect();
    let unmatched_b: Vec<usize> = (0..elems_b.len())
        .filter(|index| !matched_b[*index])
        .collect();
    match_grouped(
        &elems_a,
        &elems_b,
        &unmatched_a,
        &unmatched_b,
        &mut matched_a,
        &mut matched_b,
        &mut entries,
        |element| (element.local.clone(), element.namespace.clone()),
        false,
    );

    // Pass 3: class-attribute matching for elements still unmatched.
    let still_a: Vec<usize> = (0..elems_a.len())
        .filter(|index| !matched_a[*index])
        .collect();
    let still_b: Vec<usize> = (0..elems_b.len())
        .filter(|index| !matched_b[*index])
        .collect();
    match_grouped(
        &elems_a,
        &elems_b,
        &still_a,
        &still_b,
        &mut matched_a,
        &mut matched_b,
        &mut entries,
        |element| {
            (
                element.local.clone(),
                element
                    .attributes
                    .iter()
                    .find(|attr| attr.local == "class")
                    .map(|attr| attr.value.clone()),
            )
        },
        true,
    );

    // Unmatched become deleted/inserted.
    for (index, (orig_pos, _)) in elems_a.iter().enumerate() {
        if !matched_a[index] {
            entries.push(MatchEntry::Deleted {
                idx1: index,
                ordinal: *orig_pos,
            });
        }
    }
    for (index, (orig_pos, _)) in elems_b.iter().enumerate() {
        if !matched_b[index] {
            entries.push(MatchEntry::Inserted {
                idx2: index,
                ordinal: *orig_pos,
            });
        }
    }

    let mut result = true;
    for entry in entries {
        match entry {
            MatchEntry::Matched {
                idx1,
                idx2,
                pos1,
                pos2,
                ordinal,
            } => {
                let (_, element_a) = elems_a[idx1];
                let (_, element_b) = elems_b[idx2];
                let child_path = element_position_path(path, element_a, ordinal);
                if pos1 != pos2 && options.element_position == ElementPosition::Strict {
                    push_diff(
                        differences,
                        &child_path,
                        Dimension::ElementPosition,
                        DiffCode::UnequalElements,
                        format!("element position changed: {pos1} vs {pos2}"),
                        Some(DiffValue::String(element_label(element_a))),
                        Some(DiffValue::String(element_label(element_b))),
                        true,
                    );
                    result = false;
                }
                if !compare_elements(element_a, element_b, &child_path, options, differences) {
                    result = false;
                }
            }
            MatchEntry::Deleted { idx1, ordinal } => {
                let (_, element) = elems_a[idx1];
                let child_path = element_position_path(path, element, ordinal);
                push_diff(
                    differences,
                    &child_path,
                    Dimension::ElementStructure,
                    DiffCode::MissingNode,
                    format!("missing element: {}", element_label(element)),
                    Some(DiffValue::String(element_label(element))),
                    None,
                    true,
                );
                result = false;
            }
            MatchEntry::Inserted { idx2, ordinal } => {
                let (_, element) = elems_b[idx2];
                let child_path = element_position_path(path, element, ordinal);
                push_diff(
                    differences,
                    &child_path,
                    Dimension::ElementStructure,
                    DiffCode::MissingNode,
                    format!("unexpected element: {}", element_label(element)),
                    None,
                    Some(DiffValue::String(element_label(element))),
                    true,
                );
                result = false;
            }
        }
    }
    result
}

#[allow(clippy::too_many_arguments)]
fn match_grouped<F>(
    elems_a: &[(usize, &XmlElement)],
    elems_b: &[(usize, &XmlElement)],
    indices_a: &[usize],
    indices_b: &[usize],
    matched_a: &mut [bool],
    matched_b: &mut [bool],
    entries: &mut Vec<MatchEntry>,
    key_fn: F,
    require_namespace_equal: bool,
) where
    F: Fn(&XmlElement) -> (String, Option<String>),
{
    type GroupList = Vec<((String, Option<String>), Vec<usize>)>;
    let mut groups_a: GroupList = Vec::new();
    for &index in indices_a {
        let key = key_fn(elems_a[index].1);
        if let Some((_, list)) = groups_a.iter_mut().find(|(k, _)| *k == key) {
            list.push(index);
        } else {
            groups_a.push((key, vec![index]));
        }
    }
    let mut groups_b: GroupList = Vec::new();
    for &index in indices_b {
        let key = key_fn(elems_b[index].1);
        if let Some((_, list)) = groups_b.iter_mut().find(|(k, _)| *k == key) {
            list.push(index);
        } else {
            groups_b.push((key, vec![index]));
        }
    }
    for (key, list_a) in &groups_a {
        if require_namespace_equal {
            // Namespace is already part of the class key only when
            // present; enforce equality explicitly as ElementMatcher
            // does.
            let Some((_, list_b)) = groups_b.iter().find(|(k, _)| k == key) else {
                continue;
            };
            for (position, (idx_a, idx_b)) in list_a.iter().zip(list_b.iter()).enumerate() {
                if matched_a[*idx_a] || matched_b[*idx_b] {
                    continue;
                }
                let element_a = elems_a[*idx_a].1;
                let element_b = elems_b[*idx_b].1;
                if element_a.namespace != element_b.namespace {
                    continue;
                }
                matched_a[*idx_a] = true;
                matched_b[*idx_b] = true;
                entries.push(MatchEntry::Matched {
                    idx1: *idx_a,
                    idx2: *idx_b,
                    pos1: indices_a
                        .iter()
                        .position(|index| index == idx_a)
                        .unwrap_or(position),
                    pos2: indices_b
                        .iter()
                        .position(|index| index == idx_b)
                        .unwrap_or(position),
                    ordinal: elems_a[*idx_a].0,
                });
            }
        } else {
            let Some((_, list_b)) = groups_b.iter().find(|(k, _)| k == key) else {
                continue;
            };
            for (position, (idx_a, idx_b)) in list_a.iter().zip(list_b.iter()).enumerate() {
                if matched_a[*idx_a] || matched_b[*idx_b] {
                    continue;
                }
                matched_a[*idx_a] = true;
                matched_b[*idx_b] = true;
                entries.push(MatchEntry::Matched {
                    idx1: *idx_a,
                    idx2: *idx_b,
                    pos1: indices_a
                        .iter()
                        .position(|index| index == idx_a)
                        .unwrap_or(position),
                    pos2: indices_b
                        .iter()
                        .position(|index| index == idx_b)
                        .unwrap_or(position),
                    ordinal: elems_a[*idx_a].0,
                });
            }
        }
    }
}

fn compare_positional_children(
    children_a: &[&XmlNode],
    children_b: &[&XmlNode],
    path: &str,
    options: &XmlCompareOptions,
    differences: &mut Vec<Difference>,
) -> bool {
    let mut result = true;
    let min_len = children_a.len().min(children_b.len());
    if children_a.len() != children_b.len() {
        result = false;
        if children_a.len() > children_b.len() {
            for node in &children_a[min_len..] {
                push_diff(
                    differences,
                    path,
                    extra_child_dimension(node),
                    extra_child_code(node),
                    format!("missing {}", node.kind_name()),
                    Some(node_summary(node)),
                    None,
                    true,
                );
            }
        } else {
            for node in &children_b[min_len..] {
                push_diff(
                    differences,
                    path,
                    extra_child_dimension(node),
                    extra_child_code(node),
                    format!("unexpected {}", node.kind_name()),
                    None,
                    Some(node_summary(node)),
                    true,
                );
            }
        }
    }
    for index in 0..min_len {
        if !compare_node_pair(
            children_a[index],
            children_b[index],
            path,
            options,
            differences,
        ) {
            result = false;
        }
    }
    result
}

fn compare_node_pair(
    a: &XmlNode,
    b: &XmlNode,
    path: &str,
    options: &XmlCompareOptions,
    differences: &mut Vec<Difference>,
) -> bool {
    match (a, b) {
        (XmlNode::Element(element_a), XmlNode::Element(element_b)) => {
            let child_path = element_position_path(path, element_a, 0);
            compare_elements(element_a, element_b, &child_path, options, differences)
        }
        (XmlNode::Text(text_a), XmlNode::Text(text_b)) => {
            compare_text(text_a, text_b, path, options, differences)
        }
        (XmlNode::Comment(text_a), XmlNode::Comment(text_b)) => {
            if options.comments == CommentsBehavior::Ignore {
                return true;
            }
            let text_a = normalize_line_endings(text_a);
            let text_b = normalize_line_endings(text_b);
            if text_a == text_b {
                true
            } else {
                push_diff(
                    differences,
                    path,
                    Dimension::Comments,
                    DiffCode::UnequalComments,
                    format!("comments differ: {text_a:?} vs {text_b:?}"),
                    Some(DiffValue::String(text_a)),
                    Some(DiffValue::String(text_b)),
                    true,
                );
                false
            }
        }
        (
            XmlNode::ProcessingInstruction {
                target: target_a,
                data: data_a,
            },
            XmlNode::ProcessingInstruction {
                target: target_b,
                data: data_b,
            },
        ) => {
            if target_a != target_b {
                push_diff(
                    differences,
                    path,
                    Dimension::TextContent,
                    DiffCode::UnequalNodeTypes,
                    format!("processing instruction targets differ: {target_a} vs {target_b}"),
                    Some(DiffValue::String(target_a.clone())),
                    Some(DiffValue::String(target_b.clone())),
                    true,
                );
                return false;
            }
            let data_a = normalize_line_endings(data_a);
            let data_b = normalize_line_endings(data_b);
            if data_a == data_b {
                true
            } else {
                push_diff(
                    differences,
                    path,
                    Dimension::TextContent,
                    DiffCode::UnequalTextContents,
                    format!("processing instruction content differs: {data_a:?} vs {data_b:?}"),
                    Some(DiffValue::String(data_a)),
                    Some(DiffValue::String(data_b)),
                    true,
                );
                false
            }
        }
        (XmlNode::Comment(text), _) | (_, XmlNode::Comment(text)) => {
            if options.comments == CommentsBehavior::Ignore {
                return true;
            }
            let value_a = if matches!(a, XmlNode::Comment(_)) {
                Some(DiffValue::String(text.clone()))
            } else {
                Some(node_summary(a))
            };
            let value_b = if matches!(b, XmlNode::Comment(_)) {
                Some(DiffValue::String(text.clone()))
            } else {
                Some(node_summary(b))
            };
            push_diff(
                differences,
                path,
                Dimension::Comments,
                DiffCode::UnequalComments,
                "comment compared with non-comment node".to_string(),
                value_a,
                value_b,
                true,
            );
            false
        }
        _ => {
            push_diff(
                differences,
                path,
                Dimension::TextContent,
                DiffCode::UnequalNodeTypes,
                format!("node types differ: {} vs {}", a.kind_name(), b.kind_name()),
                Some(node_summary(a)),
                Some(node_summary(b)),
                true,
            );
            false
        }
    }
}

fn compare_text(
    text_a: &str,
    text_b: &str,
    path: &str,
    options: &XmlCompareOptions,
    differences: &mut Vec<Difference>,
) -> bool {
    let text_a = normalize_line_endings(text_a);
    let text_b = normalize_line_endings(text_b);
    let raw_differs = text_a != text_b;
    match options.text_content {
        TextBehavior::Strict => {
            if !raw_differs {
                true
            } else {
                push_diff(
                    differences,
                    path,
                    Dimension::TextContent,
                    DiffCode::UnequalTextContents,
                    format!("text content differs: {text_a:?} vs {text_b:?}"),
                    Some(DiffValue::String(text_a)),
                    Some(DiffValue::String(text_b)),
                    true,
                );
                false
            }
        }
        TextBehavior::Normalize => {
            let normalized_a = normalize_text_ascii(&text_a);
            let normalized_b = normalize_text_ascii(&text_b);
            if normalized_a == normalized_b {
                if raw_differs {
                    push_diff(
                        differences,
                        path,
                        Dimension::TextContent,
                        DiffCode::UnequalTextContents,
                        "text content formatting differs".to_string(),
                        Some(DiffValue::String(text_a)),
                        Some(DiffValue::String(text_b)),
                        false,
                    );
                }
                true
            } else {
                push_diff(
                    differences,
                    path,
                    Dimension::TextContent,
                    DiffCode::UnequalTextContents,
                    format!("text content differs: {normalized_a:?} vs {normalized_b:?}"),
                    Some(DiffValue::String(text_a)),
                    Some(DiffValue::String(text_b)),
                    true,
                );
                false
            }
        }
    }
}
