# frozen_string_literal: true

module Canon
  # Native XML data model, parsing, and DOM utilities.
  #
  # This namespace holds Canon's own XML representation (independent of
  # Nokogiri/Moxml), including:
  # * the XPath data model nodes (Canon::Xml::Node and Canon::Xml::Nodes::*)
  # * the SAX builder that produces them
  # * element matching, line-range mapping, xpath, C14N, processors
  # * canonicalization (C14n) and serialization helpers
  #
  # All children are autoloaded from this file. The nested Nodes namespace
  # is itself a sibling and is autoloaded on first reference to
  # Canon::Xml::Nodes.
  module Xml
    autoload :AttributeHandler, "canon/xml/attribute_handler"
    autoload :AttributeSorter, "canon/xml/attribute_sorter"
    autoload :C14n, "canon/xml/c14n"
    autoload :DigestGate, "canon/xml/digest_gate"
    autoload :CharacterEncoder, "canon/xml/character_encoder"
    autoload :Context, "canon/xml/context"
    autoload :DataModel, "canon/xml/data_model"
    autoload :ElementMatcher, "canon/xml/element_matcher"
    autoload :ExclusiveC14n, "canon/xml/exclusive_c14n"
    autoload :ExclusiveNamespaceHandler, "canon/xml/exclusive_namespace_handler"
    autoload :LineRangeMapper, "canon/xml/line_range_mapper"
    autoload :NamespaceHandler, "canon/xml/namespace_handler"
    autoload :NamespaceHelper, "canon/xml/namespace_helper"
    autoload :Node, "canon/xml/node"
    autoload :NodeSetMarker, "canon/xml/node_set_marker"
    autoload :Nodes, "canon/xml/nodes"
    autoload :Processor, "canon/xml/processor"
    autoload :Sax, "canon/xml/sax"
    autoload :SaxBuilder, "canon/xml/sax_builder"
    autoload :TreeBuilder, "canon/xml/tree_builder"
    autoload :WhitespaceNormalizer, "canon/xml/whitespace_normalizer"
    autoload :WhitespacePolicy, "canon/xml/whitespace_policy"
    autoload :XmlBaseHandler, "canon/xml/xml_base_handler"
    autoload :XPathEngine, "canon/xml/xpath_engine"
  end
end
