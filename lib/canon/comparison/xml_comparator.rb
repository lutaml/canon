# frozen_string_literal: true

module Canon
  module Comparison
    # XML comparison class
    # Handles comparison of XML nodes with various options
    #
    # Inherits shared comparison functionality from MarkupComparator.
    class XmlComparator < MarkupComparator
      # Default comparison options for XML
      #
      # GLOBAL READ-ONLY content: published deep-frozen on the main Ractor
      # so worker Ractors read the same table — a shallow-frozen Hash is
      # unshareable, and matching raised Ractor::IsolationError on it
      # (canon#366).
      DEFAULT_OPTS = Canon::RactorSupport.shareable_value(
        # Structural filtering options
        ignore_children: false,
        ignore_text_nodes: false,
        ignore_attr_content: [],
        ignore_attrs: [],
        ignore_attrs_by_name: [],
        ignore_nodes: [],

        # Output options
        verbose: false,
        diff_children: false,

        # Match system options
        match_profile: nil,
        match: nil,
        preprocessing: nil,
        global_profile: nil,
        global_options: nil,

        # Diff display options
        diff: nil,
      )

      class << self
        # Compare two XML nodes for equivalence
        #
        # @param n1 [String, Moxml::Node] First node
        # @param n2 [String, Moxml::Node] Second node
        # @param opts [Hash] Comparison options
        # @param child_opts [Hash] Options for child comparison
        # @return [Boolean, Array] true if equivalent, or array of diffs if
        #   verbose
        def equivalent?(n1, n2, opts = {}, child_opts = {})
          # FAST PATH: Object identity - same object is always equivalent
          if n1.equal?(n2)
            return build_trivial_equivalent_result(n1, n2, opts)
          end

          # FAST PATH: String content equality - identical strings are equivalent
          # Skip in verbose mode since caller may need full metadata (e.g. tree_diff statistics)
          if !opts[:verbose] && n1.is_a?(String) && n2.is_a?(String) && n1 == n2
            return true
          end

          opts = DEFAULT_OPTS.merge(opts)

          # Resolve match options with format-specific defaults
          match_opts_hash = MatchOptions::Xml.resolve(
            format: :xml,
            match_profile: opts[:match_profile],
            match: opts[:match],
            preprocessing: opts[:preprocessing],
            global_profile: opts[:global_profile],
            global_options: opts[:global_options],
          )

          # Wrap in ResolvedMatchOptions for DiffClassifier
          match_opts = Canon::Comparison::ResolvedMatchOptions.new(
            match_opts_hash,
            format: :xml,
          )

          # Store resolved match options hash for use in comparison logic
          opts[:match_opts] = match_opts_hash

          # FAST PATH: leptris Merkle digest — equal root-subtree
          # digests plus identical document-level skeletons prove
          # content identity (modulo whitespace-only text nodes and
          # attribute order), which implies equivalence wherever
          # canon's whitespace handling is the same symmetric
          # parse-time strip. Callers whose whitespace semantics
          # differ from that skip the gate: strict attribute order
          # (invisible to the digest), user-configured whitespace
          # element lists, and xml:space documents (checked inside the
          # gate). Attribute order is invisible to the digest, so
          # :strict always falls through for the verdict itself.
          # Verbose reports additionally carry two digest-invisible
          # entries: informative attribute-order DiffNodes (emitted
          # even under :ignore for order-differing documents) and the
          # SAX lane's parse-error banner (issue #130). The verbose
          # lane therefore re-scans both sides through the SAX probe —
          # identical attribute-order signatures and no recover errors
          # prove both entries empty, and a hit returns the same shape
          # the pipeline builds for equivalent documents (empty
          # differences, deferred display strings) without the two
          # full parses and the walk.
          if !(match_opts_hash[:attribute_order] == :strict ||
                 match_opts_hash[:preserve_whitespace_elements] ||
                 match_opts_hash[:collapse_whitespace_elements] ||
                 match_opts_hash[:strip_whitespace_elements]) &&
              Xml::DigestGate.certify(n1, n2) &&
              verbose_report_proven_empty?(n1, n2, opts)
            if opts[:verbose]
              return build_digest_equivalent_result(n1, n2, match_opts_hash)
            end

            return true
          end

          # Create child_opts with resolved options
          child_opts = opts.merge(child_opts)

          # Determine if we should preserve whitespace during parsing.
          # Only structural_whitespace: :strict forces whitespace-only text
          # nodes to survive parsing.  whitespace_type is about distinguishing
          # Unicode whitespace *types* in surviving text-node content, and
          # does NOT require indent text nodes to be kept — libxml's NOBLANKS
          # only strips pure-ASCII whitespace-only nodes, so NBSP-only nodes
          # survive regardless.  Coupling whitespace_type: :strict to
          # parsing-time preservation made pretty-printed fixtures produce
          # spurious element-position diffs (issue #112).
          preserve_whitespace = match_opts_hash[:structural_whitespace] == :strict

          # Parse nodes if they are strings, applying preprocessing if needed
          node1 = parse_node(n1, match_opts_hash[:preprocessing],
                             preserve_whitespace: preserve_whitespace)
          node2 = parse_node(n2, match_opts_hash[:preprocessing],
                             preserve_whitespace: preserve_whitespace)

          # Store original strings for line diff display (before preprocessing)
          original1 = n1.is_a?(String) ? n1 : serialize_node(n1)
          original2 = n2.is_a?(String) ? n2 : serialize_node(n2)

          differences = []
          diff_children = opts[:diff_children] || false

          result = compare_nodes(node1, node2, opts, child_opts,
                                 diff_children, differences)

          # Classify DiffNodes as normative/informative if we have verbose output
          if opts[:verbose] && !differences.empty?
            classifier = Canon::Diff::DiffClassifier.new(match_opts)
            classifier.classify_all(differences.grep(Canon::Diff::DiffNode))
          end

          if opts[:verbose]
            # Serialize parsed nodes for consistent formatting
            # This ensures both sides formatted identically, showing only real
            # differences. Deferred: by_object consumers never read these.
            # node1/node2 are parsed Canon nodes, so the deferred
            # re-parse inside is a pass-through.
            preprocessed = deferred_preprocessed(
              node1, node2,
              match_opts_hash[:preprocessing], preserve_whitespace
            )

            ComparisonResult.new(
              differences: differences,
              preprocessed_strings: preprocessed,
              original_strings: [original1, original2],
              format: :xml,
              match_options: match_opts_hash,
              algorithm: :dom,
              parse_errors_expected: Comparison.parse_errors_for(node1),
              parse_errors_received: Comparison.parse_errors_for(node2),
            )
          elsif result != Comparison::EQUIVALENT && !differences.empty?
            # Non-verbose mode: check equivalence
            # If comparison found differences, classify them to determine if normative
            classifier = Canon::Diff::DiffClassifier.new(match_opts)
            classifier.classify_all(differences.grep(Canon::Diff::DiffNode))
            # Equivalent if no normative differences (matches semantic algorithm)
            differences.none?(&:normative?)
          else
            # Either equivalent or no differences tracked
            result == Comparison::EQUIVALENT
          end
        end

        private

        # Parse a node from string or return as-is
        # Applies preprocessing transformation before parsing if specified
        # Delegates to NodeParser module
        def parse_node(node, preprocessing = :none, preserve_whitespace: false)
          XmlComparatorHelpers::NodeParser.parse(node, preprocessing,
                                                 preserve_whitespace: preserve_whitespace)
        end

        # Build result for trivially equivalent inputs (same object or identical strings)
        #
        # Returns plain `true` in non-verbose mode, or a ComparisonResult in verbose mode.
        #
        # @param n1 [Object] First input
        # @param n2 [Object] Second input
        # @param opts [Hash] Raw options (before merge with DEFAULT_OPTS)
        # The verbose-report half of the gate: the digest cannot see
        # attribute order (informative DiffNodes) or SAX recover
        # errors (parse-error banner). One tree-free probe scan per
        # side answers both; any hit falls through to the pipeline.
        def verbose_report_proven_empty?(n1, n2, opts)
          return true unless opts[:verbose]

          # Identical input parses identically, and certify has
          # already declined any recover-error document through the
          # wrapper's parse_diagnostics — the banner cannot be lost.
          return true if n1 == n2
          # With order-sensitive digests (host-set flag), attribute
          # order is digest-proven as well — the signature probe has
          # nothing left to answer.
          return true if Xml::DigestGate.attr_order_digest?

          left = Xml::Sax.probe(n1)
          return false if left.saw_error?

          right = Xml::Sax.probe(n2)
          !right.saw_error? && left.signature == right.signature
        end

        # Digest-proven equivalence for verbose callers. The report is
        # indistinguishable from the full pipeline's for such inputs —
        # certify guarantees no recover errors, the digest guarantees
        # no differences — with display strings deferred exactly like
        # the pipeline's lazy lane.
        #
        # @return [ComparisonResult]
        def build_digest_equivalent_result(n1, n2, match_opts_hash)
          preserve_whitespace = match_opts_hash[:structural_whitespace] == :strict
          ComparisonResult.new(
            differences: [],
            preprocessed_strings: deferred_preprocessed(
              n1, n2,
              match_opts_hash[:preprocessing], preserve_whitespace
            ),
            original_strings: [n1, n2],
            format: :xml,
            match_options: match_opts_hash,
            algorithm: :dom,
          )
        end

        # Deferred display-string pair. Inputs may be raw strings
        # (trivial/digest paths — parsed on materialization with the
        # caller's preprocessing) or already-parsed Canon nodes
        # (compare path — NodeParser passes them through unchanged).
        #
        # @return [Proc] Array<String, String> on call
        def deferred_preprocessed(n1, n2, preprocessing, preserve_whitespace)
          lambda do
            [
              serialize_node(parse_node(n1, preprocessing,
                                        preserve_whitespace: preserve_whitespace)).gsub("><", ">\n<"),
              serialize_node(parse_node(n2, preprocessing,
                                        preserve_whitespace: preserve_whitespace)).gsub("><", ">\n<"),
            ]
          end
        end

        # @return [Boolean, ComparisonResult]
        def build_trivial_equivalent_result(n1, n2, opts)
          return true unless opts[:verbose]

          # Parse nodes for verbose display — deferred with the strings:
          # nothing but the display pair ever reads them.
          preprocessed = deferred_preprocessed(n1, n2, :none, true)
          original1 = n1.is_a?(String) ? n1 : serialize_node(n1)
          original2 = n2.is_a?(String) ? n2 : serialize_node(n2)

          ComparisonResult.new(
            differences: [],
            preprocessed_strings: preprocessed,
            original_strings: [original1, original2],
            format: :xml,
            match_options: {},
            algorithm: :dom,
          )
        end

        public

        # Public parsing API for external callers
        def parse(node, preprocessing = :none, preserve_whitespace: false)
          parse_node(node, preprocessing,
                     preserve_whitespace: preserve_whitespace)
        end

        # Main comparison dispatcher
        def compare_nodes(n1, n2, opts, child_opts, diff_children, differences)
          # FAST PATH: Object identity - same object is always equivalent
          return Comparison::EQUIVALENT if n1.equal?(n2)

          # Handle DocumentFragment nodes - compare their children instead
          if Canon::XmlParsing.document_fragment?(n1) &&
              Canon::XmlParsing.document_fragment?(n2)
            children1 = n1.children.to_a
            children2 = n2.children.to_a

            if children1.length != children2.length
              add_difference(n1, n2, Comparison::UNEQUAL_ELEMENTS,
                             Comparison::UNEQUAL_ELEMENTS, :text_content, opts,
                             differences)
              return Comparison::UNEQUAL_ELEMENTS
            elsif children1.empty?
              return Comparison::EQUIVALENT
            else
              # Compare each pair of children
              result = Comparison::EQUIVALENT
              children1.zip(children2).each do |child1, child2|
                child_result = compare_nodes(child1, child2, opts, child_opts,
                                             diff_children, differences)
                result = child_result unless child_result == Comparison::EQUIVALENT
              end
              return result
            end
          end

          # Check if nodes should be excluded
          return Comparison::EQUIVALENT if node_excluded?(n1, opts) &&
            node_excluded?(n2, opts)

          if node_excluded?(n1, opts) || node_excluded?(n2, opts)
            add_difference(n1, n2, Comparison::MISSING_NODE,
                           Comparison::MISSING_NODE, :text_content, opts, differences)
            return Comparison::MISSING_NODE
          end

          # Handle comment vs non-comment comparisons specially
          # Create :comments dimension differences instead of UNEQUAL_NODES_TYPES
          if comment_vs_non_comment_comparison?(n1, n2)
            match_opts = opts[:match_opts]
            comment_behavior = match_opts ? match_opts[:comments] : nil

            # Create a :comments dimension difference
            # The difference will be marked as normative or not based on the profile
            add_difference(n1, n2, Comparison::MISSING_NODE,
                           Comparison::MISSING_NODE, :comments, opts,
                           differences)

            # Return EQUIVALENT if comments are ignored, otherwise return UNEQUAL
            if comment_behavior == :ignore
              Comparison::EQUIVALENT
            else
              Comparison::UNEQUAL_COMMENTS
            end
          elsif !same_node_type?(n1, n2)
            # Check node types match for non-comment comparisons
            add_difference(n1, n2, Comparison::UNEQUAL_NODES_TYPES,
                           Comparison::UNEQUAL_NODES_TYPES, :text_content, opts,
                           differences)
            Comparison::UNEQUAL_NODES_TYPES
          else
            # Dispatch based on node type using NodeTypeComparator strategy
            XmlComparatorHelpers::NodeTypeComparator.compare(
              n1, n2, self, opts, child_opts, diff_children, differences
            )
          end
        end

        # Check if this is a comment vs non-comment comparison
        #
        # @param node1 [Object] First node
        # @param node2 [Object] Second node
        # @return [Boolean] true if exactly one node is a comment
        def comment_vs_non_comment_comparison?(node1, node2)
          node1_comment = XmlNodeComparison
            .comment_node?(node1, check_children: true)
          node2_comment = XmlNodeComparison
            .comment_node?(node2, check_children: true)

          # XOR: exactly one is a comment
          node1_comment ^ node2_comment
        end

        # Public comparison methods - exposed for XmlNodeComparison module

        # Compare two element nodes
        def compare_element_nodes(n1, n2, opts, child_opts, diff_children,
                                  differences)
          # Compare element names
          unless n1.name == n2.name
            add_difference(n1, n2, Comparison::UNEQUAL_ELEMENTS,
                           Comparison::UNEQUAL_ELEMENTS, :element_structure, opts,
                           differences)
            return Comparison::UNEQUAL_ELEMENTS
          end

          # Compare namespace URIs - elements with different namespaces are different elements
          ns1 = Canon::XmlParsing.namespace_uri(n1)
          ns2 = Canon::XmlParsing.namespace_uri(n2)

          unless ns1 == ns2
            # The DiffNode is only ever appended in verbose mode — skip
            # building it entirely otherwise.
            if opts[:verbose]
              differences << Canon::Comparison::DiffNodeBuilder.build(
                node1: n1,
                node2: n2,
                diff1: Comparison::UNEQUAL_ELEMENTS,
                diff2: Comparison::UNEQUAL_ELEMENTS,
                dimension: :namespace_uri,
                verbose: true,
              )
            end
            return Comparison::UNEQUAL_ELEMENTS
          end

          # Track the worst result across namespace, attribute, and children
          # comparisons. Do NOT return early on attribute/namespace mismatches —
          # children must still be compared so structural differences in the
          # subtree are reported. Early returns caused the comparator to skip
          # entire subtrees when a root or intermediate element had different
          # attributes, missing all nested structural changes.
          worst_result = Comparison::EQUIVALENT

          # Compare namespace declarations (xmlns and xmlns:* attributes)
          ns_result = compare_namespace_declarations(n1, n2, opts, differences)
          worst_result = ns_result unless ns_result == Comparison::EQUIVALENT

          # Compare attributes
          attr_result = compare_attribute_sets(n1, n2, opts, differences)
          worst_result = attr_result unless attr_result == Comparison::EQUIVALENT

          # Compare children if not ignored
          unless opts[:ignore_children]
            child_result = compare_children(n1, n2, opts, child_opts,
                                            diff_children, differences)
            worst_result = child_result unless child_result == Comparison::EQUIVALENT
          end

          worst_result
        end

        # Compare attribute sets
        # Delegates to XmlComparatorHelpers::AttributeComparator
        def compare_attribute_sets(n1, n2, opts, differences)
          XmlComparatorHelpers::AttributeComparator.compare(n1, n2, opts,
                                                            differences)
        end

        # Compare text nodes
        def compare_text_nodes(n1, n2, opts, differences)
          return Comparison::EQUIVALENT if opts[:ignore_text_nodes]

          text1 = node_text(n1)
          text2 = node_text(n2)

          # Use match options
          match_opts = opts[:match_opts]
          behavior = match_opts[:text_content]

          # For HTML, check if text node is inside whitespace-preserving element
          # If so, always use strict comparison regardless of text_content setting
          sensitive_element = should_preserve_whitespace_strictly?(n1, n2, opts)
          if sensitive_element
            behavior = :strict
          end

          # Check if raw content differs
          raw_differs = text1 != text2

          # Check if matches according to behavior
          whitespace_type = match_opts[:whitespace_type] || :strict
          matches_per_behavior = MatchOptions.match_text?(text1, text2,
                                                          behavior,
                                                          whitespace_type: whitespace_type)

          # Determine the correct dimension for this difference
          # - If text_content is :strict, ALL differences use :text_content dimension
          # - If text_content is :normalize, whitespace-only diffs could use :structural_whitespace
          #   but we keep :text_content to ensure correct classification behavior
          # - Otherwise use :text_content
          # However, if element is whitespace-sensitive (like <pre> in HTML),
          # always use :text_content dimension regardless of behavior
          #
          # NOTE: We keep the dimension as :text_content even for whitespace-only diffs
          # when text_content: :normalize. This ensures that the classification uses
          # the text_content behavior (:normalize) instead of structural_whitespace
          # behavior (:strict for XML), which would incorrectly mark the diff as normative.
          if sensitive_element
          # Whitespace-sensitive element: always use :text_content dimension
          else
            # Always use :text_content for text differences
            # This ensures correct classification based on text_content behavior
          end
          dimension = :text_content

          # Create DiffNode in verbose mode when raw content differs
          # This ensures informative diffs are created even for :ignore/:normalize
          if raw_differs && opts[:verbose]
            add_difference(n1, n2, Comparison::UNEQUAL_TEXT_CONTENTS,
                           Comparison::UNEQUAL_TEXT_CONTENTS, dimension,
                           opts, differences)
          end

          # Return based on whether behavior makes difference acceptable
          matches_per_behavior ? Comparison::EQUIVALENT : Comparison::UNEQUAL_TEXT_CONTENTS
        end

        # Check if whitespace should be preserved strictly for these text nodes
        # This applies to HTML elements like pre, code, textarea, script, style
        # and elements with xml:space="preserve" or in user-configured preserve list.
        #
        # IMPORTANT: This returns true ONLY for :preserve classification.
        # For :collapse classification, whitespace differences ARE acceptable
        # (they are detected as formatting-only by DiffClassifier).
        def should_preserve_whitespace_strictly?(n1, n2, opts)
          # Check both n1 and n2 - if either is in a preserve whitespace element, preserve strictly
          [n1, n2].each do |node|
            next unless Canon::XmlParsing.xml_node?(node) || node.is_a?(Canon::Xml::Node)

            parent = node.parent
            next unless parent

            classification = WhitespaceSensitivity.classify_element(parent,
                                                                    opts[:match_opts])
            return true if classification == :preserve
          end

          false
        end

        # Check if a node is inside a whitespace-preserving element
        def in_preserve_element?(node, preserve_list)
          current = node.parent
          while Canon::XmlParsing.xml_node?(current) || current.is_a?(Canon::Xml::Node)
            return true if preserve_list.include?(current.name.downcase)

            break if Canon::XmlParsing.document?(current)

            current = current.parent
            break unless current
          end
          false
        end

        # Compare comment nodes
        def compare_comment_nodes(n1, n2, opts, differences)
          match_opts = opts[:match_opts]
          behavior = match_opts[:comments]

          # Line ends normalized per XML 1.0 §2.11 in NodeInspector —
          # engines disagree on \r inside comment data (canon#310).
          content1 = NodeInspector.text_content(n1)
          content2 = NodeInspector.text_content(n2)

          # Check if content differs
          contents_differ = content1 != content2

          # Create DiffNode in verbose mode when content differs
          # This ensures informative diffs are created even for :ignore behavior
          if contents_differ && opts[:verbose]
            add_difference(n1, n2, Comparison::UNEQUAL_COMMENTS,
                           Comparison::UNEQUAL_COMMENTS, :comments, opts,
                           differences)
          end

          # Return based on behavior and whether content matches
          if behavior == :ignore || !contents_differ
            Comparison::EQUIVALENT
          else
            Comparison::UNEQUAL_COMMENTS
          end
        end

        # Compare processing instruction nodes
        def compare_processing_instruction_nodes(n1, n2, opts, differences)
          unless n1.target == n2.target
            add_difference(n1, n2, Comparison::UNEQUAL_NODES_TYPES,
                           Comparison::UNEQUAL_NODES_TYPES, :text_content, opts,
                           differences)
            return Comparison::UNEQUAL_NODES_TYPES
          end

          content1 = pi_content(n1)
          content2 = pi_content(n2)

          if content1 == content2
            Comparison::EQUIVALENT
          else
            add_difference(n1, n2, Comparison::UNEQUAL_TEXT_CONTENTS,
                           Comparison::UNEQUAL_TEXT_CONTENTS, :text_content,
                           opts, differences)
            Comparison::UNEQUAL_TEXT_CONTENTS
          end
        end

        # Compare document nodes
        def compare_document_nodes(n1, n2, opts, child_opts, diff_children,
                                   differences)
          # Compare root elements
          root1 = n1.root
          root2 = n2.root

          if root1.nil? || root2.nil?
            add_difference(n1, n2, Comparison::MISSING_NODE,
                           Comparison::MISSING_NODE, :text_content, opts, differences)
            return Comparison::MISSING_NODE
          end

          status = compare_nodes(root1, root2, opts, child_opts, diff_children,
                                 differences)
          compare_document_siblings(n1, n2, root1, root2, opts, differences)
          status
        end

        # Document-level processing instructions and comments (the XML
        # declaration never appears here - it is stripped at parse time
        # by policy) participate in the comparison as an ordered sibling
        # sequence around the root element.
        def compare_document_siblings(n1, n2, root1, root2, opts, differences)
          sibs1 = document_siblings(n1, root1)
          sibs2 = document_siblings(n2, root2)

          if sibs1.length != sibs2.length
            add_difference(n1, n2, Comparison::MISSING_NODE,
                           Comparison::MISSING_NODE, :text_content, opts,
                           differences)
            return
          end

          sibs1.zip(sibs2).each do |a, b|
            next unless a.class != b.class ||
              (a.is_a?(Canon::Xml::Nodes::ProcessingInstructionNode) &&
               compare_processing_instruction_nodes(a, b, opts,
                                                    differences) ==
               Comparison::UNEQUAL_TEXT_CONTENTS) ||
              (a.is_a?(Canon::Xml::Nodes::CommentNode) &&
               compare_comment_nodes(a, b, opts, differences) ==
               Comparison::UNEQUAL_COMMENTS)

            add_difference(a, b, Comparison::UNEQUAL_NODES_TYPES,
                           Comparison::UNEQUAL_NODES_TYPES, :text_content,
                           opts, differences)
          end
        end

        def document_siblings(doc, root)
          return [] unless doc.respond_to?(:children)

          doc.children.reject do |child|
            child.equal?(root) || child.is_a?(Canon::Xml::Nodes::TextNode) ||
              child.is_a?(Canon::Xml::Nodes::ElementNode)
          end
        end

        # PI content lives in different accessors per node flavour:
        # Canon::Xml::Nodes::ProcessingInstructionNode#data, engine
        # processing instructions expose #content.
        def pi_content(node)
          return node.data.to_s if node.is_a?(Canon::Xml::Nodes::ProcessingInstructionNode)
          return node.content.to_s if Canon::XmlParsing.xml_node?(node)

          node.respond_to?(:data) ? node.data.to_s : ""
        end

        # Compare children of two nodes using semantic matching
        #
        # Delegates to ChildComparison module which handles both ElementMatcher
        # (semantic matching) and simple positional comparison.
        def compare_children(n1, n2, opts, child_opts, diff_children,
differences)
          XmlComparatorHelpers::ChildComparison.compare(
            n1, n2, self, opts, child_opts, diff_children, differences
          )
        end

        # Extract element path for context (best effort)
        # @param node [Object] Node to extract path from
        # @return [Array<String>] Path components
        def extract_element_path(node)
          path = []
          current = node
          max_depth = 20
          depth = 0

          while current && depth < max_depth
            n = if current.is_a?(Canon::Xml::Node)
                  current.name
                elsif Canon::XmlParsing.xml_node?(current)
                  current.name
                end
            path.unshift(n) if n

            break unless Canon::XmlParsing.xml_node?(current) || current.is_a?(Canon::Xml::Node)

            current = current.parent
            depth += 1

            break if Canon::XmlParsing.document?(current)
          end

          path
        end

        # Compare namespace declarations (xmlns and xmlns:* attributes)
        # Delegates to XmlComparatorHelpers::NamespaceComparator
        def compare_namespace_declarations(n1, n2, opts, differences)
          XmlComparatorHelpers::NamespaceComparator.compare(n1, n2, opts,
                                                            differences)
        end
      end
    end
  end
end
