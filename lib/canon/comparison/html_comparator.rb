# frozen_string_literal: true

require "set"

module Canon
  module Comparison
    # HTML comparison class
    # Handles comparison of HTML nodes with various options
    #
    # Inherits shared comparison functionality from MarkupComparator.
    class HtmlComparator < MarkupComparator
      # Default comparison options for HTML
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
        # Compare two HTML nodes for equivalence
        #
        # @param html1 [String, Nokogiri::HTML::Document] First HTML
        # @param html2 [String, Nokogiri::HTML::Document] Second HTML
        # @param opts [Hash] Comparison options
        # @param child_opts [Hash] Options for child comparison
        # @return [Boolean, Array] true if equivalent, or array of diffs if
        #   verbose
        def equivalent?(html1, html2, opts = {}, child_opts = {})
          # FAST PATH: identical inputs never differ under any profile —
          # byte-identical HTML parses to identical DOMs. Comparison's
          # entry point already catches this; it is repeated here for
          # callers invoking the comparator directly. Verbose callers
          # need full metadata, so they take the whole pipeline.
          if !opts[:verbose] && (html1.equal?(html2) ||
              (html1.is_a?(String) && html2.is_a?(String) && html1 == html2))
            return true
          end

          opts = DEFAULT_OPTS.merge(opts)

          # Capture original HTML strings for display.
          # Prefer the true originals preserved by dom_diff (before
          # HtmlParser.parse mutated the DOM), falling back to
          # extract_original_string for callers that bypass dom_diff.
          original_str1 = opts.delete(:_original_str1) ||
            extract_original_string(html1)
          original_str2 = opts.delete(:_original_str2) ||
            extract_original_string(html2)

          # Resolve match options with format-specific defaults
          match_opts_hash = MatchOptions::Xml.resolve(
            format: :html,
            match_profile: opts[:match_profile],
            match: opts[:match],
            preprocessing: opts[:preprocessing],
            global_profile: opts[:global_profile],
            global_options: opts[:global_options],
          )

          # Parse nodes to detect HTML version before creating profile
          # We need to parse early to know if we're dealing with HTML4 or HTML5
          node1 = parse_node(html1, match_opts_hash[:preprocessing],
                             match_opts_hash)
          node2 = parse_node(html2, match_opts_hash[:preprocessing],
                             match_opts_hash)

          # Detect HTML version from parsed nodes
          html_version = detect_html_version_from_node(node1)

          # Create HTML-specific compare profile
          compare_profile = HtmlCompareProfile.new(
            match_opts_hash,
            html_version: html_version,
          )

          # Wrap in ResolvedMatchOptions for DiffClassifier
          match_opts = Canon::Comparison::ResolvedMatchOptions.new(
            match_opts_hash,
            format: :html,
            compare_profile: compare_profile,
          )

          # Store resolved match options hash for use in comparison logic
          opts[:match_opts] = match_opts_hash

          # Create child_opts with resolved options
          child_opts = opts.merge(child_opts)

          differences = []
          diff_children = opts[:diff_children] || false

          # DocumentFragment nodes need special handling - compare their children
          # instead of the fragment nodes themselves
          # This is a SAFETY CHECK for legacy cases where Nokogiri nodes might still be used
          # The main path (parse_node) now returns Canon::Xml::Nodes::RootNode, so this
          # check should rarely trigger, but we keep it for robustness
          result = if fragment_nodes?(node1, node2)
                     compare_fragment_children(node1, node2, opts, child_opts,
                                               diff_children, differences)
                   else
                     XmlNodeComparison.compare_nodes(node1, node2, opts,
                                                     child_opts, diff_children,
                                                     differences)
                   end

          # Classify DiffNodes as normative/informative if we have verbose output
          if opts[:verbose] && !differences.empty?
            classifier = Canon::Diff::DiffClassifier.new(match_opts)
            classifier.classify_all(differences.grep(Canon::Diff::DiffNode))
          end

          if opts[:verbose]
            ComparisonResult.new(
              differences: differences,
              preprocessed_strings: lambda do
                [serialize_for_display(node1),
                 serialize_for_display(node2)]
              end,
              original_strings: [original_str1, original_str2],
              format: :html,
              html_version: html_version,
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

        # Public parsing API for external callers
        def parse(html, preprocessing = :none)
          parse_node_for_semantic(html, preprocessing)
        end

        private

        # Check if both nodes are document fragments
        #
        # @param node1 [Object] First node
        # @param node2 [Object] Second node
        # @return [Boolean] true if both are document fragments
        def fragment_nodes?(node1, node2)
          fragment_node?(node1) && fragment_node?(node2)
        end

        # Check if a single node is a recognised document fragment.
        # All three Nokogiri fragment types (XML, HTML4, HTML5) must be
        # accepted: dom_diff routes html/html4/html5 input through
        # Nokogiri::HTML5.fragment per #118.
        def fragment_node?(node)
          Html::NokogiriSupport.document_fragment?(node)
        end

        # Compare children of document fragments using the shared
        # +ChildRealignment+ walk.  Structural orphans are emitted here
        # (the HTML fragment path has no separate length-mismatch step).
        #
        # @param node1 [Nokogiri::DocumentFragment] First fragment
        # @param node2 [Nokogiri::DocumentFragment] Second fragment
        # @param opts [Hash] Comparison options
        # @param child_opts [Hash] Child comparison options
        # @param diff_children [Boolean] Whether to diff children
        # @param differences [Array] Array to append differences to
        # @return [Symbol] Comparison result constant
        def compare_fragment_children(node1, node2, opts, child_opts,
                                      diff_children, differences)
          all_children1 = node1.children.to_a
          all_children2 = node2.children.to_a

          children1 = XmlNodeComparison.filter_children(all_children1, opts)
          children2 = XmlNodeComparison.filter_children(all_children2, opts)

          return Comparison::EQUIVALENT if children1.empty? && children2.empty?

          emitter = html_diff_emitter(differences, opts)
          ChildRealignment.walk(children1, children2, emitter,
                                emit_structural_orphans: true) do |c1, c2|
            XmlNodeComparison.compare_nodes(c1, c2, opts, child_opts,
                                            diff_children, differences)
          end
        end

        # Build a diff emitter for the HTML comparator path that
        # creates DiffNode objects via DiffNodeBuilder.
        def html_diff_emitter(differences, opts)
          verbose = opts[:verbose]
          proc do |n1, n2, d1, d2, dim|
            differences << Canon::Comparison::DiffNodeBuilder.build(
              node1: n1, node2: n2, diff1: d1, diff2: d2, dimension: dim,
              verbose: verbose
            )
          end
        end

        # Parse node as fragment to preserve actual content
        # Uses HTML4.fragment or HTML5.fragment based on content detection
        #
        # @param node [String, Nokogiri node] Node to parse
        # @param preprocessing [Symbol] Preprocessing mode
        # @param match_opts [Hash] Match options
        # @return [Nokogiri::HTML::DocumentFragment] Parsed fragment
        def parse_node_as_fragment(node, preprocessing = :none, match_opts = {})
          if Html::NokogiriSupport.document_fragment?(node)
            return node
          end

          html_string = if Html::NokogiriSupport.document_fragment?(node)
                          node.to_s # Use to_s to avoid re-inserting meta tags
                        elsif node.is_a?(String)
                          node
                        else
                          node.to_html
                        end

          frag = Html::NokogiriSupport.xml_fragment(
            decode_html_named_entities(html_string),
          )

          # Apply preprocessing if needed
          if preprocessing == :rendered
            normalize_html_style_script_comments(frag)
            normalize_rendered_whitespace(frag, match_opts)
            remove_whitespace_only_text_nodes(frag)
          end

          frag
        end

        # Parse HTML for semantic tree diff using Canon::Html::DataModel
        # Returns Canon::Xml::Node for preprocessing preservation
        #
        # @param html [String, Object] HTML to parse
        # @param preprocessing [Symbol] Preprocessing mode
        # @return [Canon::Xml::Node] Parsed Canon node
        def parse_node_for_semantic(html, preprocessing = :none)
          # If already a Canon::Xml::Node, return as-is
          return html if html.is_a?(Canon::Xml::Node)

          # Convert to string if needed
          html_string = if html.is_a?(String)
                          html
                        elsif Canon::XmlParsing.xml_node?(html)
                          html.to_html
                        else
                          html.to_s
                        end

          # Strip DOCTYPE for consistent parsing
          # Use non-regex approach to avoid ReDoS vulnerability
          # DOCTYPE declarations end with first > character
          doctype_start = html_string =~ /<!DOCTYPE/i
          if doctype_start
            doctype_end = html_string.index(">", doctype_start)
            html_string = html_string[0...doctype_start] + html_string[(doctype_end + 1)..] if doctype_end
            html_string.strip!
          else
            html_string = html_string.strip
          end

          # Apply preprocessing to HTML string before parsing
          processed_html = case preprocessing
                           when :normalize
                             # Normalize whitespace
                             html_string.lines.map(&:strip).reject(&:empty?).join("\n")
                           when :c14n
                             # Canonicalize
                             Canon::Xml::C14n.canonicalize(html_string,
                                                           with_comments: false)
                           when :format
                             # Engine single-line structural normalizer
                             Canon::Html::DataModel.engine_html_format(html_string)
                           else
                             # :none or unrecognized
                             html_string
                           end

          # Parse using Canon::Html::DataModel to get Canon::Xml::Node
          # HTML parsing with proper HTML-specific handling
          Canon::Html::DataModel.from_html(processed_html)
        end

        # Parse a node from string or return as-is
        # Applies preprocessing transformation before parsing if specified
        # Canon trees walk directly (engine HTML lane, semantic handoff);
        # Nokogiri nodes and strings keep their existing paths.
        def parse_node(node, preprocessing = :none, match_opts = {})
          if node.is_a?(Canon::Xml::Node)
            apply_datamodel_preprocessing!(node, preprocessing, match_opts)
            return node
          end

          # If already a Nokogiri node, check for incompatible XML documents
          unless node.is_a?(String)
            # Detect if this is an XML document (not HTML)
            if xml_document?(node)
              raise Canon::CompareFormatMismatchError.new(:xml, :html)
            end

            # Normalize HTML documents to fragments to avoid DTD differences
            # This ensures comparing string with document works correctly
            if Html::NokogiriSupport.html_document?(node)
              root = node.at_css("html") || node.root
              if root
                node = Html::NokogiriSupport.xml_fragment(root.to_html)
              end
            end

            if %i[normalize format rendered].include?(preprocessing)
              frag = Html::NokogiriSupport.document_fragment?(node) ? node : Html::NokogiriSupport.xml_fragment(node.to_html)
              normalize_html_style_script_comments(frag)
              if preprocessing == :rendered
                normalize_rendered_whitespace(frag, match_opts)
              end
              remove_whitespace_only_text_nodes(frag)
              return frag
            end

            # Return Nokogiri node (now normalized if it was a document)
            return node
          end

          # Check if string contains XML declaration but is actually HTML
          if node.strip.start_with?("<?xml") && !node.match?(/<html[\s>]/i)
            # No <html> tag, this is likely pure XML
            raise Canon::CompareFormatMismatchError.new(:xml, :html)
          end

          # Strip DOCTYPE declarations from HTML strings
          # This normalizes parsed HTML (which includes DOCTYPE) with raw HTML strings
          # Use non-regex approach to avoid ReDoS vulnerability
          doctype_start = node =~ /<!DOCTYPE/i
          if doctype_start
            doctype_end = node.index(">", doctype_start)
            node = node[0...doctype_start] + node[(doctype_end + 1)..] if doctype_end
            node.strip!
          else
            node = node.strip
          end

          # Apply preprocessing to HTML string before parsing
          html_string = case preprocessing
                        when :normalize
                          # Normalize whitespace: collapse runs, trim lines
                          node.lines.map(&:strip).reject(&:empty?).join("\n")
                        when :c14n
                          # Canonicalize the HTML (use XML canonicalization)
                          Canon::Xml::C14n.canonicalize(node,
                                                        with_comments: false)
                        when :format
                          # Engine single-line structural normalizer
                          Canon::Html::DataModel.engine_html_format(node)
                        else
                          # :none, :rendered or unrecognized - use as-is
                          node
                        end

          # Direct comparator calls parse through the legacy XML-fragment
          # lane: both sides of a comparison must land on the SAME tree
          # shape, and a string paired with a user-supplied Nokogiri node
          # must take the Nokogiri path. The pipeline preparse converts
          # string PAIRS through the engine lane (HtmlParser.parse), so
          # user-facing comparisons run engine-served either way.
          # NOTE: the engine fragment parse currently drops comments
          # that follow ignored <html>/<body> start tags (filed
          # upstream — moxml#389) — the pipeline lane's comment
          # handling for strict comments rides that fix.
          Canon::NokogiriLoader.require!("the HTML comparison legacy lane")

          frag = Html::NokogiriSupport.xml_fragment(
            decode_html_named_entities(html_string),
          )

          # Apply post-parsing filtering for :normalize, :format, and :rendered preprocessing
          if %i[normalize format rendered].include?(preprocessing)
            normalize_html_style_script_comments(frag)
            if preprocessing == :rendered
              normalize_rendered_whitespace(frag, match_opts)
            end
            remove_whitespace_only_text_nodes(frag)
          end

          frag
        end

        # Normalize HTML comments within style and script tags for DataModel nodes
        def normalize_html_style_script_comments_datamodel(root)
          # Walk the tree to find style/script elements
          find_and_normalize_style_script(root)
        end

        # Post-parse preprocessing for Canon trees (engine HTML lane,
        # semantic handoff) — the canon-tree mirror of the Nokogiri
        # fragment normalizers at the bottom of this module, applied at
        # the same preprocessing points (:normalize/:format get the
        # style/script pass and whitespace-only removal; :rendered adds
        # whitespace collapsing).
        def apply_datamodel_preprocessing!(root, preprocessing, match_opts)
          return root unless %i[normalize format rendered].include?(preprocessing)

          normalize_html_style_script_comments_datamodel(root)
          if preprocessing == :rendered
            normalize_rendered_whitespace_datamodel(root, match_opts)
          end
          remove_whitespace_only_text_nodes_datamodel(root)
          root
        end

        # Canon-tree mirror of normalize_rendered_whitespace: collapse
        # whitespace runs in text nodes under non-preserving ancestors
        # and trim edge-child text. Mutates TextNode#value in place.
        def normalize_rendered_whitespace_datamodel(root, match_opts = {})
          return if match_opts[:text_content] == :strict

          preserve_set = WhitespaceSensitivity
            .format_default_preserve_elements(match_opts)
            .to_set(&:to_s)
          name_cache = {}
          whitespace_result_cache = {}

          each_datamodel_text_node(root) do |text|
            next if ancestor_preserves_whitespace?(text.parent, preserve_set,
                                                   name_cache,
                                                   whitespace_result_cache)

            content = text.value
            normalized = if content.match?(/[\t\n\r\f\v]/) || content.include?(" ")
                           content.tr("\t\n\r\f\v", " ").squeeze(" ")
                         else
                           content
                         end

            siblings = text.parent.children
            if siblings.first.equal?(text) || siblings.last.equal?(text)
              normalized = normalized.strip
            end
            text.value = normalized
          end
        end

        # Canon-tree mirror of remove_whitespace_only_text_nodes:
        # drop whitespace-only text under non-preserving ancestors,
        # keeping NBSP-bearing and inline-significant nodes. Removals
        # are batched per parent (writers go through children=).
        def remove_whitespace_only_text_nodes_datamodel(root)
          preserve_set = WhitespaceSensitivity
            .format_default_preserve_elements(format: :html)
            .to_set(&:to_s)
          name_cache = {}
          whitespace_result_cache = {}
          to_remove = []

          each_datamodel_text_node(root) do |text|
            next if ancestor_preserves_whitespace?(text.parent, preserve_set,
                                                   name_cache,
                                                   whitespace_result_cache)

            content = text.value
            next if content.include?("\u00A0")
            next if WhitespaceSensitivity.inline_whitespace_significant?(text)

            to_remove << text if content.strip.empty?
          end

          to_remove.each do |text|
            parent = text.parent
            parent.children = parent.children.reject { |c| c.equal?(text) }
          end
        end

        # Yield every TextNode in the tree in document order
        # (pre-order walk — mirrors xpath(".//text()") order).
        def each_datamodel_text_node(root)
          stack = [root]
          until stack.empty?
            node = stack.pop
            yield node if node.is_a?(Canon::Xml::Nodes::TextNode)

            children = node.children
            i = children.size
            while i.positive?
              i -= 1
              stack.push(children[i])
            end
          end
        end

        def find_and_normalize_style_script(node)
          return unless node.is_a?(Canon::Xml::Node)

          node.children.each do |child|
            next unless child.is_a?(Canon::Xml::Nodes::ElementNode)

            # If this is a style or script element, normalize its text content
            if %w[style script].include?(child.name.downcase)
              child.children.each do |text_child|
                next unless text_child.is_a?(Canon::Xml::Nodes::TextNode)

                normalized = remove_html_comments(text_child.value)
                text_child.value = normalized
              end
            end

            # Recursively process children
            find_and_normalize_style_script(child)
          end
        end

        # Detect HTML version from content
        #
        # Decode HTML named entities to their UTF-8 character equivalents.
        # This is a targeted replacement that only changes entity references,
        # preserving all tag structure. Needed because Nokogiri::XML.fragment
        # only understands the five XML entities (&amp; &lt; &gt; &quot; &apos;).
        #
        # @param str [String] HTML string possibly containing named entities
        # @return [String] String with named entities replaced by UTF-8 chars
        def decode_html_named_entities(str)
          return str unless str.include?("&")

          str.gsub(/&nbsp;/i, "\u00A0")
            .gsub(/&ensp;/i, "\u2002")
            .gsub(/&emsp;/i, "\u2003")
            .gsub(/&thinsp;/i, "\u2009")
            .gsub(/&copy;/i, "\u00A9")
            .gsub(/&reg;/i, "\u00AE")
            .gsub(/&trade;/i, "\u2122")
            .gsub(/&mdash;/i, "\u2014")
            .gsub(/&ndash;/i, "\u2013")
            .gsub(/&lsquo;/i, "\u2018")
            .gsub(/&rsquo;/i, "\u2019")
            .gsub(/&ldquo;/i, "\u201C")
            .gsub(/&rdquo;/i, "\u201D")
            .gsub(/&bull;/i, "\u2022")
            .gsub(/&hellip;/i, "\u2026")
        end

        # @param content [String] HTML content
        # @return [Symbol] :html5 or :html4
        def detect_html_version(content)
          # Check for HTML5 doctype (case-insensitive)
          if content.match?(/<!DOCTYPE\s+html>/i)
            :html5
          # Check for HTML4 doctype patterns
          elsif content.match?(/<!DOCTYPE\s+HTML\s+PUBLIC/i)
            :html4
          else
            # Default to HTML5 for modern usage
            :html5
          end
        end

        public :detect_html_version

        # Detect HTML version from node
        #
        # @param node [Canon::Xml::Node, Nokogiri::XML::Node] HTML node
        # @return [Symbol] :html5 or :html4
        def detect_html_version_from_node(node)
          Html::NokogiriSupport.html_version_from_node(node)
        end

        # Serialize node to string for diff display
        # This ensures the displayed diff matches what was compared
        #
        # @param node [Canon::Xml::Node, Nokogiri::HTML::Document] Parsed node
        # @return [String] Serialized HTML string
        def serialize_for_display(node)
          if node.is_a?(Canon::Xml::Node)
            Canon::Diff::NodeSerializer.serialize(node)
          elsif Canon::XmlParsing.xml_node?(node)
            defined?(Nokogiri) && node.is_a?(Nokogiri::XML::Node) ? node.to_html : Canon::XmlParsing.serialize(node)
          else
            node.to_s
          end
        end

        # Extract original HTML string from various input types
        # This preserves the original formatting without minification
        #
        # @param html [String, Nokogiri::Node, Canon::Xml::Node] Input HTML
        # @return [String] Original HTML string
        def extract_original_string(html)
          if html.is_a?(String)
            html
          elsif html.is_a?(Canon::Xml::Node)
            Canon::Xml::DataModel.serialize(html)
          elsif Canon::XmlParsing.xml_node?(html)
            defined?(Nokogiri) && html.is_a?(Nokogiri::XML::Node) ? html.to_html : html.to_s
          else
            html.to_s
          end
        end

        # Normalize HTML comments within style and script tags
        # Also removes whitespace-only CDATA children that Nokogiri creates
        def normalize_html_style_script_comments(doc)
          doc.css("style, script").each do |element|
            # Remove HTML comments from style/script content without using regex
            # to avoid ReDoS/incomplete sanitization vulnerabilities
            normalized = remove_html_comments(element.content)

            if normalized.empty?
              # Remove all children (including whitespace-only CDATA nodes)
              element.children.remove
            else
              element.content = normalized
            end
          end
        end

        # Remove HTML comments from a string without using regex
        # This avoids ReDoS and incomplete sanitization vulnerabilities
        #
        # @param text [String] Text potentially containing HTML comments
        # @return [String] Text with HTML comments removed
        def remove_html_comments(text)
          return "" if text.nil?

          result = +""
          pos = 0

          while pos < text.length
            # Look for comment start
            comment_start = text.index("<!--", pos)
            if comment_start.nil?
              # No more comments, append rest of text
              result << text[pos..]
              break
            end

            # Append text before comment
            result << text[pos...comment_start]

            # Look for comment end
            comment_end = text.index("-->", comment_start + 4)
            if comment_end.nil?
              # Unclosed comment, skip the rest
              break
            end

            # Move past the comment
            pos = comment_end + 3
          end

          result.strip
        end

        # Normalize whitespace in text nodes according to HTML rendering rules
        # In HTML rendering, sequences of whitespace (spaces, tabs, newlines)
        # collapse to a single space, except in elements where whitespace is
        # significant (pre, code, textarea, script, style)
        #
        # @param doc [Nokogiri::HTML::Document] Document to normalize
        # @param match_opts [Hash] Match options to respect during normalization
        # @param compare_profile [HtmlCompareProfile] Optional profile for whitespace rules
        def normalize_rendered_whitespace(doc, match_opts = {},
compare_profile = nil)
          # If text_content is :strict, don't normalize ANY text content
          # This allows users to explicitly request strict text matching
          return if match_opts[:text_content] == :strict

          # Elements where whitespace is significant - don't normalize
          # SINGLE SOURCE OF TRUTH: WhitespaceSensitivity.format_default_preserve_elements
          # This ensures consistency between preprocessing and comparison logic
          # SINGLE SOURCE OF TRUTH: WhitespaceSensitivity.format_default_preserve_elements
          # This ensures consistency between preprocessing and comparison logic
          preserve_whitespace = if compare_profile.is_a?(HtmlCompareProfile)
                                  # Profile handles HTML-specific whitespace rules
                                  # Get default list and filter by profile
                                  WhitespaceSensitivity
                                    .format_default_preserve_elements(match_opts)
                                    .select do |elem|
                                      compare_profile.preserve_whitespace?(elem.to_s)
                                    end
                                    .map(&:to_s)
                                else
                                  # Use default list from WhitespaceSensitivity (single source of truth)
                                  WhitespaceSensitivity.format_default_preserve_elements(match_opts).map(&:to_s)
                                end
          preserve_set = preserve_whitespace.to_set
          # Element names arrive lowercased from the HTML parser but the
          # ancestor walk would still allocate a downcase copy per visit;
          # memoize per unique name instead (bounded by the tag vocabulary).
          name_cache = {}
          whitespace_result_cache = {}

          # Walk all text nodes
          doc.xpath(".//text()").each do |text_node|
            # Skip if this text node is inside a whitespace-preserving element
            # Check all ancestors, not just immediate parent
            # Whitespace preservation happens REGARDLESS of text_content setting
            parent = text_node.parent
            next if ancestor_preserves_whitespace?(parent, preserve_set,
                                                   name_cache,
                                                   whitespace_result_cache)

            # Collapse whitespace sequences (spaces, tabs, newlines) to single
            # space - use tr/squeeze to avoid ReDoS vulnerability from gsub(/\s+/)
            # Content with no tab-class char and no space run is already
            # collapsed — skip the copies entirely.
            content = text_node.content
            normalized = if content.match?(/[\t\n\r\f\v]/) || content.include?(" ")
                           content.tr("\t\n\r\f\v", " ").squeeze(" ")
                         else
                           content
                         end

            # Trim leading/trailing whitespace if appropriate
            normalized = normalized.strip if should_trim_text_node?(text_node)

            text_node.content = normalized
          end
        end

        # Check if any ancestor of the given node preserves whitespace.
        # +name_cache+ memoizes downcased names per unique element name
        # (one downcase per tag vocabulary entry), and +result_cache+
        # memoizes the verdict per element — engine node names allocate
        # a fresh String per call, so sibling text nodes must not
        # re-walk shared ancestors.
        def ancestor_preserves_whitespace?(node, preserve_set, name_cache,
                                          result_cache)
          return false unless node.is_a?(Canon::Xml::Node) ||
            Canon::XmlParsing.xml_node?(node)

          cached = result_cache[node]
          return cached unless cached.nil?

          name = node.name
          name = (name_cache[name] ||= name.downcase)
          result_cache[node] = preserve_set.include?(name) ||
            ancestor_preserves_whitespace?(
              node.parent, preserve_set, name_cache,
              result_cache
            )
        end

        # Determine if a text node should have leading/trailing whitespace
        # trimmed Text nodes at the start or end of their parent element should
        # be trimmed. Only/first/last child ⟺ a missing sibling pointer —
        # checked without allocating the parent's children NodeSet.
        # (The walk runs on Nokogiri fragments only — see the callers.)
        def should_trim_text_node?(text_node)
          text_node.previous_sibling.nil? || text_node.next_sibling.nil?
        end

        # Remove whitespace-only text nodes from the document
        # These are typically insignificant in HTML rendering (e.g., between
        # block elements)
        #
        # CRITICAL: Do NOT remove whitespace-only text nodes from whitespace-sensitive
        # elements like <pre>, <code>, <textarea>, <script>, <style>
        #
        # SINGLE SOURCE OF TRUTH: Uses WhitespaceSensitivity.format_default_preserve_elements
        def remove_whitespace_only_text_nodes(doc)
          # Elements where whitespace is significant - don't remove whitespace-only nodes
          # SINGLE SOURCE OF TRUTH: WhitespaceSensitivity.format_default_preserve_elements
          preserve_whitespace = WhitespaceSensitivity.format_default_preserve_elements(format: :html).to_set(&:to_s)
          name_cache = {}
          whitespace_result_cache = {}

          doc.xpath(".//text()").each do |text_node|
            # CRITICAL: Skip if this text node is inside a whitespace-preserving element
            parent = text_node.parent
            next if ancestor_preserves_whitespace?(parent, preserve_whitespace,
                                                   name_cache,
                                                   whitespace_result_cache)

            content = text_node.content

            # NBSP (U+00A0) is never insignificant — don't remove
            next if content.include?("\u00A0")

            # Whitespace between inline siblings is significant — don't remove
            next if WhitespaceSensitivity.inline_whitespace_significant?(text_node)

            # Remove if the text is only whitespace (after normalization)
            if content.strip.empty?
              text_node.remove
            end
          end
        end

        # Check if a node is an XML document (not HTML)
        # XML documents typically have XML processing instructions or are
        # instances of Nokogiri::XML::Document (not HTML variants)
        def xml_document?(node)
          return false if Html::NokogiriSupport.html_document?(node) || Html::NokogiriSupport.document_fragment?(node)

          if defined?(Nokogiri) && node.is_a?(Nokogiri::XML::Document) && node.children.any? do |child|
            child.is_a?(Nokogiri::XML::ProcessingInstruction) && child.name == "xml"
          end
            return true
          end

          if (node.is_a?(Canon::Xml::Node) || Canon::XmlParsing.xml_node?(node)) &&
              defined?(Nokogiri) && node.children.any? do |child|
                child.is_a?(Nokogiri::XML::ProcessingInstruction) && child.name == "xml"
              end
            return true
          end

          false
        end
      end
    end
  end
end
