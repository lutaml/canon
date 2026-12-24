# frozen_string_literal: true

module Canon
  module Options
    # Centralized registry for all Canon options
    # This is the SINGLE SOURCE OF TRUTH for option definitions
    # All interfaces (CLI, Ruby API, RSpec) auto-generate from this registry
    class Registry
      # The Ractor-local bag slot holding the table a worker built itself
      # (see Canon::RactorSupport.local).
      ALL_OPTIONS_KEY = :options_registry_all_options
      private_constant :ALL_OPTIONS_KEY

      # The per-dimension option sources, keyed by the Registry dimension
      # set: the comparison formats the set serves (html/html4/html5 share
      # the XML set) and the per-format match defaults. Dimensions and their
      # behaviors are never hand-listed here — a dimension added to
      # Canon::Comparison::Dimensions::Registry becomes an option by itself.
      #
      # Referencing the resolvers also resolves the DimensionSets with this
      # class, on the main Ractor that loads it: a non-main Ractor cannot
      # autoload on Ruby 3.3, and workers read this table (canon#375).
      DIMENSION_SOURCES = Canon::RactorSupport.shareable_value(
        xml: {
          formats: %i[xml html],
          defaults: Canon::Comparison::MatchOptions::XmlResolver::FORMAT_DEFAULTS,
        },
        json: {
          formats: %i[json],
          defaults: Canon::Comparison::MatchOptions::JsonResolver::FORMAT_DEFAULTS,
        },
        yaml: {
          formats: %i[yaml],
          defaults: Canon::Comparison::MatchOptions::YamlResolver::FORMAT_DEFAULTS,
        },
      )
      private_constant :DIMENSION_SOURCES

      class << self
        # Get all option definitions
        #
        # The table is GLOBAL READ-ONLY content: the main Ractor builds it
        # once and publishes it deep-frozen ({shareable_value}), so every
        # Ractor reads the same object; a worker that arrives first builds
        # its own copy into its Ractor-local bag. Ruby forbids a non-main
        # Ractor from setting a module ivar, so the old `@all_options ||=
        # [...]` memo raised Ractor::IsolationError (canon#375).
        def all_options
          unless Canon::RactorSupport.main_ractor?
            return worker_options
          end

          @all_options ||= Canon::RactorSupport.shareable_value(build_all_options)
        end

        # Get options applicable to a specific format
        def options_for_format(format)
          all_options.select do |opt|
            opt[:applies_to].nil? || opt[:applies_to].include?(format)
          end
        end

        # Validate options hash against registry
        def validate_options!(opts, format)
          valid_option_names = options_for_format(format).map { |o| o[:name] }
          invalid = opts.keys - valid_option_names
          return if invalid.empty?

          raise Canon::Error,
                "Invalid options for #{format}: #{invalid.join(', ')}"
        end

        # Get CLI flag name for an option
        def cli_flag_for(option_name)
          opt = all_options.find { |o| o[:name] == option_name }
          opt&.dig(:cli_flag)
        end

        # Get default value for an option
        def default_for(option_name, format = nil)
          opt = all_options.find { |o| o[:name] == option_name }
          return nil unless opt

          # Check for format-specific default
          if format && opt[:format_defaults]&.key?(format)
            opt[:format_defaults][format]
          else
            opt[:default]
          end
        end

        private

        # A worker reads the table the main Ractor published (a shareable
        # module ivar reads fine), or builds its own copy into its bag when
        # nothing has been published yet.
        def worker_options
          published = @all_options
          return published if published

          Canon::RactorSupport.local[ALL_OPTIONS_KEY] ||=
            Canon::RactorSupport.shareable_value(build_all_options)
        end

        def build_all_options
          [
            preprocessing_option,
            diff_algorithm_option,
            diff_mode_option,
            *match_dimension_options,
            match_profile_option,
            *diff_formatting_options,
          ].freeze
        end

        # Preprocessing option
        def preprocessing_option
          {
            name: :preprocessing,
            type: :enum,
            values: %w[none c14n normalize format],
            default: :none,
            cli_flag: "--preprocessing",
            description: "Preprocessing: none, c14n, normalize, or format",
            applies_to: %i[xml html json yaml],
          }
        end

        # Diff algorithm option (NEW)
        def diff_algorithm_option
          {
            name: :diff_algorithm,
            type: :enum,
            values: %w[dom semantic],
            default: :dom,
            cli_flag: "--diff-algorithm",
            aliases: ["-a"],
            description: "Diff algorithm: dom (positional) or semantic (tree-based)",
            applies_to: %i[xml html json yaml],
          }
        end

        # Diff mode option (replaces --by-line flag)
        def diff_mode_option
          {
            name: :diff_mode,
            type: :enum,
            values: %w[by_line by_object],
            default: :by_object,
            format_defaults: {
              html: :by_line,
            },
            cli_flag: "--diff-mode",
            description: "Diff output mode: by_line or by_object",
            applies_to: %i[xml html json yaml],
          }
        end

        # Match profile option
        def match_profile_option
          {
            name: :match_profile,
            type: :enum,
            values: Canon::Comparison::MatchOptions::Xml::MATCH_PROFILES.keys
              .map(&:to_s),
            default: nil,
            cli_flag: "--match-profile",
            aliases: ["-p"],
            description: "Match profile: strict, rendered, spec_friendly, or content_only",
            applies_to: %i[xml html json yaml],
          }
        end

        # Match dimension options (generated from the DimensionSets)
        def match_dimension_options
          match_dimensions.map do |dim|
            {
              name: dim,
              type: :enum,
              values: behaviors_for_dimension(dim),
              default: nil,
              format_defaults: format_defaults_for_dimension(dim),
              cli_flag: "--#{dim.to_s.tr('_', '-')}",
              description: "#{dimension_description(dim)}: #{behaviors_for_dimension(dim).join(', ')}",
              applies_to: applicable_formats_for_dimension(dim),
            }
          end
        end

        # Diff formatting options
        def diff_formatting_options
          [
            {
              name: :color,
              type: :boolean,
              default: true,
              cli_flag: "--color",
              description: "Colorize diff output",
              applies_to: %i[xml html json yaml],
            },
            {
              name: :verbose,
              type: :boolean,
              default: false,
              cli_flag: "--verbose",
              aliases: ["-v"],
              description: "Show detailed differences",
              applies_to: %i[xml html json yaml],
            },
            {
              name: :context_lines,
              type: :numeric,
              default: 3,
              cli_flag: "--context-lines",
              description: "Number of context lines around changes",
              applies_to: %i[xml html json yaml],
            },
            {
              name: :diff_grouping_lines,
              type: :numeric,
              default: nil,
              cli_flag: "--diff-grouping-lines",
              description: "Group diffs within N lines into context blocks",
              applies_to: %i[xml html json yaml],
            },
          ]
        end

        # Every match dimension canon defines, in Registry order: the union
        # of the per-format DimensionSets (single source of truth).
        def match_dimensions
          DIMENSION_SOURCES.keys.flat_map do |set|
            Canon::Comparison::Dimensions::Registry.for(set).names
          end.uniq
        end

        # The Dimension for +name+ in a set, or nil when the format does not
        # carry that dimension.
        def dimension_in(set, name)
          Canon::Comparison::Dimensions::Registry.for(set)[name]
        end

        # Get valid behaviors for a dimension: those the DimensionSets
        # declare, as strings.
        def behaviors_for_dimension(dimension)
          DIMENSION_SOURCES.keys.flat_map do |set|
            dimension_in(set, dimension)&.valid_behaviors || []
          end.uniq.map(&:to_s)
        end

        # Get format defaults for a dimension from the per-format defaults
        def format_defaults_for_dimension(dimension)
          DIMENSION_SOURCES.values.each_with_object({}) do |source, out|
            source[:defaults].each do |format, values|
              out[format] = values[dimension] unless values[dimension].nil?
            end
          end
        end

        # Get applicable formats for a dimension
        def applicable_formats_for_dimension(dimension)
          DIMENSION_SOURCES.keys.each_with_object([]) do |set, out|
            out.concat(DIMENSION_SOURCES[set][:formats]) if dimension_in(set, dimension)
          end
        end

        # Get human-readable description for a dimension
        def dimension_description(dimension)
          case dimension
          when :text_content
            "Text content matching"
          when :structural_whitespace
            "Structural whitespace matching"
          when :attribute_whitespace
            "Attribute whitespace matching (XML/HTML only)"
          when :attribute_order
            "Attribute ordering (XML/HTML only)"
          when :attribute_values
            "Attribute value matching (XML/HTML only)"
          when :namespace_prefix
            "Namespace prefix matching (XML/HTML only)"
          when :key_order
            "Key ordering (JSON/YAML only)"
          when :comments
            "Comment matching"
          when :element_structure
            "Element type/structure matching (semantic diff)"
          when :element_position
            "Element position/order matching (semantic diff)"
          when :element_hierarchy
            "Element hierarchy/parent-child matching (semantic diff)"
          else
            dimension.to_s.tr("_", " ").capitalize
          end
        end
      end
    end
  end
end
