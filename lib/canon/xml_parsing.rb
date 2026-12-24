# frozen_string_literal: true

module Canon
  # Backend-agnostic XML parsing, serialization, and type dispatch.
  #
  # Responsibilities (MECE):
  # - Engine actions: `parse` selects the XML engine chosen by
  #   Canon::XmlBackend (raw Nokogiri or moxml with its resolved adapter —
  #   leptris when installed, nokogiri otherwise).
  # - Node type dispatch: type queries and traversal answer for ANY
  #   recognized node (Nokogiri or moxml) regardless of the active engine —
  #   callers may hand us nodes from either library (user input, format
  #   detection). Dispatch is by node type, never by backend.
  #
  # `defined?(Nokogiri)` guards keep Nokogiri constants unresolved when
  # the nokogiri gem is not loaded (no NameError at runtime).
  #
  # OCP: adding a new engine means extending Canon::XmlBackend detection
  # plus the node-type union here; all comparator/formatter code stays
  # untouched because it goes through this module.
  module XmlParsing
    class << self
      # The Moxml engine context of the CURRENT Ractor — never a shared
      # memo: a Moxml context is unshareable, and Ruby forbids a worker
      # Ractor from writing a module ivar, so `@moxml_context ||=` made
      # every XML lane unusable off the main Ractor (canon#362). The
      # per-Ractor Context owns it (Canon::Xml::Context.local).
      def moxml_context
        Canon::Xml::Context.local.moxml_context
      end

      # The adapter moxml resolved on this runtime. This is the single
      # source of truth for engine capability: moxml owns the preference
      # order, canon never probes gems itself.
      def moxml_adapter_name
        moxml_context.config.adapter_name
      end

      # --- Parsing ---

      def parse(xml_string, options = {})
        if XmlBackend.nokogiri?
          nokogiri_parse(xml_string, options)
        else
          moxml_parse(xml_string, options)
        end
      end

      # Recovery records across both engine surfaces: `parse_errors`
      # (the legacy surface) and `parse_diagnostics` (moxml#271).
      # leptris 1.9.362 moved recovery recording entirely to the
      # diagnostics surface — `parse_errors` comes back empty on
      # recovered parses — so the loudness contract and the banner
      # carry-through must read both. Deduped by message: stacks that
      # record on both surfaces would otherwise double-report.
      def recover_records(doc)
        (doc.parse_errors + doc.parse_diagnostics.map { |d| d[:message].to_s }).uniq
      end

      # leptris#1564: HTML producers' output (void elements, unclosed
      # tags, inline JS with bare <) is not well-formed XML, but the
      # comparison pretty-printer still needs a tree. HTML-SHAPED
      # content — a <!DOCTYPE html> declaration or an <html> root —
      # parses through the engine's tolerant HTML mode (moxml
      # Context#parse_html; adapters with an engine HTML mode, leptris
      # >= 1.9.80 and nokogiri alike). Anything else re-raises:
      # malformed XML stays loud.
      def parse_with_html_fallback(xml_string, options = {})
        doc = moxml_context.parse(xml_string, options)

        # Engines differ in how strict:false treats malformed input —
        # some raise, some recover and record. The loud/tolerant
        # contract keys off the RECORD, not the raise: non-HTML
        # malformed input stays loud; HTML-shaped input falls back to
        # the HTML parser. Engine-independent by construction.
        recorded = recover_records(doc)
        if recorded.any?
          raise Moxml::ParseError, recorded.join("; ") unless html_shaped?(xml_string)

          return moxml_context.parse_html(xml_string)
        end

        doc
      rescue Moxml::ParseError
        raise unless html_shaped?(xml_string)

        moxml_context.parse_html(xml_string)
      end

      def parse_fragment(xml_string)
        if XmlBackend.nokogiri?
          Nokogiri::XML.fragment(xml_string).children.to_a
        else
          doc = moxml_context.parse("<__frag__>#{xml_string}</__frag__>", readonly: true)
          doc.root.children.to_a
        end
      end

      # Conservative HTML sniff on the document head: the fallback
      # must never swallow a genuinely malformed XML comparison —
      # only content that declares itself HTML. Index-based scan,
      # no regex: the previous regex form was polynomial on
      # uncontrolled data (CodeQL).
      def html_shaped?(xml_string)
        head = xml_string.to_s.slice(0, 2048).downcase
        return true if head.include?("<!doctype html")

        root = head.lstrip
        return false unless root.start_with?("<?xml")

        close = root.index("?>")
        return false unless close

        root = root[(close + 2)..].lstrip
        delimiter = root[5]
        root.start_with?("<html") &&
          (delimiter.nil? || " \t\n\r\f>/'\"".include?(delimiter))
      end

      # --- Serialization ---

      def serialize(node)
        if defined?(Nokogiri) && node.is_a?(Nokogiri::XML::Document)
          node.to_xml(encoding: "UTF-8")
        else
          node.to_xml
        end
      end

      # Same underlying engine node? Wrappers are unified on every
      # moxml the gemspec floor allows (moxml#219 landed in 0.5.40), so
      # object identity is the whole answer.
      def same_engine_node?(left, right)
        left.equal?(right)
      end

      # --- Type checks (any recognized engine node) ---

      def document?(obj)
        return true if defined?(Nokogiri) && obj.is_a?(Nokogiri::XML::Document)

        obj.is_a?(Moxml::Document)
      end

      def xml_node?(obj)
        return true if defined?(Nokogiri) && obj.is_a?(Nokogiri::XML::Node)

        obj.is_a?(Moxml::Node)
      end

      def element?(node)
        return true if defined?(Nokogiri) && node.is_a?(Nokogiri::XML::Element)

        node.is_a?(Moxml::Element)
      end

      def text_node?(node)
        return true if defined?(Nokogiri) && node.is_a?(Nokogiri::XML::Text)

        node.is_a?(Moxml::Text)
      end

      def comment?(node)
        return true if defined?(Nokogiri) && node.is_a?(Nokogiri::XML::Comment)

        node.is_a?(Moxml::Comment)
      end

      def cdata?(node)
        return true if defined?(Nokogiri) && node.is_a?(Nokogiri::XML::CDATA)

        node.is_a?(Moxml::Cdata)
      end

      def processing_instruction?(node)
        return true if defined?(Nokogiri) && node.is_a?(Nokogiri::XML::ProcessingInstruction)

        node.is_a?(Moxml::ProcessingInstruction)
      end

      # The PI target ("rfc" in <?rfc strict="yes"?>) — the node name
      # on every backend (Nokogiri PIs carry no #target accessor).
      def processing_instruction_target(node)
        name(node).to_s
      end

      # The PI data ('strict="yes"' in <?rfc strict="yes"?>) — the
      # node content on every backend (moxml #text is empty for PIs).
      def processing_instruction_data(node)
        node.content.to_s
      end

      def document_fragment?(obj)
        defined?(Nokogiri) && obj.is_a?(Nokogiri::XML::DocumentFragment)
      end

      def dtd?(node)
        defined?(Nokogiri) && node.is_a?(Nokogiri::XML::DTD)
      end

      # --- Node traversal ---

      def children(node)
        if defined?(Nokogiri) && node.is_a?(Nokogiri::XML::Node)
          node.children.to_a
        elsif node.is_a?(Moxml::Node)
          node.children.to_a
        else
          []
        end
      end

      def name(node)
        if defined?(Nokogiri) && node.is_a?(Nokogiri::XML::Node)
          node.name
        elsif node.is_a?(Moxml::Node)
          node.name
        end
      end

      def text_content(node)
        if defined?(Nokogiri) && node.is_a?(Nokogiri::XML::Node)
          node.content
        else
          case node
          when Moxml::Text, Moxml::Cdata, Moxml::Comment
            node.content.to_s
          when Moxml::Node
            node.text.to_s
          else
            node.to_s
          end
        end
      end

      def attributes(node)
        if defined?(Nokogiri) && node.is_a?(Nokogiri::XML::Element)
          node.attributes.values
        elsif node.is_a?(Moxml::Element)
          node.attributes
        else
          []
        end
      end

      def attribute_value(node, attr_name)
        if defined?(Nokogiri) && node.is_a?(Nokogiri::XML::Element)
          node[attr_name.to_s]
        elsif node.is_a?(Moxml::Element)
          node[attr_name.to_s]
        end
      end

      def namespace_definitions(node)
        if defined?(Nokogiri) && node.is_a?(Nokogiri::XML::Element)
          node.namespace_definitions
        elsif node.is_a?(Moxml::Element)
          node.namespace_definitions
        else
          []
        end
      end

      def parent(node)
        return nil unless xml_node?(node)
        # Document nodes have no parent
        return nil if document?(node)

        node.parent
      end

      def namespace_uri(node)
        if defined?(Nokogiri) && node.is_a?(Nokogiri::XML::Element)
          node.namespace&.href
        elsif node.is_a?(Moxml::Element)
          node.namespace_uri
        end
      end

      # Returns a symbol for all engines (:element, :text, :comment, etc.)
      # or nil for unrecognised nodes.
      def node_type(node)
        if defined?(Nokogiri) && node.is_a?(Nokogiri::XML::Node)
          nokogiri_node_type(node)
        elsif node.is_a?(Moxml::Node)
          moxml_node_type(node)
        end
      end

      private

      # --- Nokogiri engine ---

      # Integer node type → canon's node-type Symbol. A case expression
      # rather than a memoized Hash: the map needs the Nokogiri constants
      # (absent until NokogiriLoader loads the gem), and a module-ivar
      # memo is unwritable from a worker Ractor (canon#362) — a lookup
      # table built per process buys nothing over branching on an
      # Integer, which allocates nothing at all.
      def nokogiri_node_type(node)
        case node.node_type
        when Nokogiri::XML::Node::ELEMENT_NODE then :element
        when Nokogiri::XML::Node::TEXT_NODE then :text
        when Nokogiri::XML::Node::CDATA_SECTION_NODE then :cdata
        when Nokogiri::XML::Node::COMMENT_NODE then :comment
        when Nokogiri::XML::Node::PI_NODE then :processing_instruction
        when Nokogiri::XML::Node::DOCUMENT_NODE then :document
        when Nokogiri::XML::Node::DOCUMENT_FRAG_NODE then :document_fragment
        when Nokogiri::XML::Node::DTD_NODE then :dtd
        when Nokogiri::XML::Node::ATTRIBUTE_NODE then :attribute
        end
      end

      def nokogiri_parse(xml_string, options)
        doc = Nokogiri::XML.parse(xml_string)
        doc = doc.remove_namespaces! if options[:remove_namespaces]
        doc
      end

      # --- Moxml engine ---

      # Readonly by default: canon reads engine documents (conversion,
      # serialization) — leptris memoizes reads on readonly documents,
      # and mutation is refused loudly rather than silently corrupting.
      # Mutating lanes (the attribute sorter, TODO.sota/03) opt out
      # explicitly with readonly: false.
      def moxml_parse(xml_string, options)
        readonly = options.fetch(:readonly, true)
        moxml_context.parse(xml_string, readonly: readonly)
      end

      def moxml_node_type(node)
        return :element if node.element?
        return :text if node.text?
        return :comment if node.comment?
        return :cdata if node.cdata?
        return :document if node.document?
        return :processing_instruction if node.processing_instruction?

        nil
      end
    end
  end
end
