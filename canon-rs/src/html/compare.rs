//! HTML comparison, matching Ruby Canon's `HtmlComparator` defaults: the
//! XML DOM comparator with HTML match options (normalized text, ignored
//! attribute order and element position, ignored comments) and HTML
//! whitespace-sensitivity (pre/code/textarea/script/style preserve
//! whitespace in their subtree).

use crate::compare::{
    AttributeOrder, AttributeValues, CommentsBehavior, ElementPosition, NamespacePrefix, Profile,
    TextBehavior, XmlMatchOptions,
};
use crate::error::Result;
use crate::html::formatter::parse_html_document;
use crate::xml::{canonicalize as c14n_canonicalize, compare_documents, XmlComparison};

/// The HTML match options for a preset profile (Ruby Canon
/// `MatchOptions::Xml` over the HTML format defaults).
fn match_options(profile: Profile) -> XmlMatchOptions {
    match profile {
        Profile::Default => XmlMatchOptions {
            text_content: TextBehavior::Normalize,
            attribute_values: AttributeValues::Strict,
            attribute_order: AttributeOrder::Ignore,
            element_position: ElementPosition::Ignore,
            comments: CommentsBehavior::Ignore,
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

/// Compares two HTML documents under a preset profile.
///
/// # Errors
///
/// Returns [`crate::Error::HtmlParse`] for an HTML parse failure.
pub fn compare_with(first: &str, second: &str, profile: Profile) -> Result<XmlComparison> {
    compare_with_options(first, second, &match_options(profile))
}

/// Compares two HTML documents under explicit per-dimension options.
///
/// # Errors
///
/// Returns [`crate::Error::HtmlParse`] for an HTML parse failure.
pub fn compare_with_options(
    first: &str,
    second: &str,
    options: &XmlMatchOptions,
) -> Result<XmlComparison> {
    let options = *options;
    let source_a = if options.canonicalize_first {
        c14n_canonicalize(first, false)?
    } else {
        first.to_string()
    };
    let source_b = if options.canonicalize_first {
        c14n_canonicalize(second, false)?
    } else {
        second.to_string()
    };
    let doc_a = parse_html_document(&source_a)?;
    let doc_b = parse_html_document(&source_b)?;
    compare_documents(&doc_a, &doc_b, &options, true)
}
