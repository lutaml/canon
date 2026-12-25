# frozen_string_literal: true

module Canon
  module Comparison
    # Profile definition DSL with full validation
    #
    # Provides a clean, validated way to define custom comparison profiles.
    # Catches errors at definition time with clear, actionable messages.
    #
    # @example Define a custom profile
    #   Canon::Comparison.define_profile(:my_custom) do
    #     text_content :normalize
    #     comments :ignore
    #     preprocessing :rendered
    #   end
    class ProfileDefinition
      # All valid dimensions for XML/HTML comparison
      # These must match MatchOptions::Xml::MATCH_DIMENSIONS
      VALID_DIMENSIONS = %i[
        text_content
        structural_whitespace
        attribute_presence
        attribute_order
        attribute_values
        element_position
        comments
      ].freeze

      # Behaviors valid for each dimension
      # Maps dimension name to array of valid behavior symbols
      #
      # GLOBAL READ-ONLY content: published deep-frozen on the main Ractor
      # so worker Ractors read the same table (canon#366).
      DIMENSION_BEHAVIORS = Canon::RactorSupport.shareable_value(
        text_content: %i[strict normalize ignore],
        structural_whitespace: %i[strict normalize ignore],
        attribute_presence: %i[strict ignore],
        attribute_order: %i[strict ignore],
        attribute_values: %i[strict strip compact normalize ignore],
        element_position: %i[strict ignore],
        comments: %i[strict ignore],
      )

      attr_reader :name, :settings

      # Initialize a new profile definition
      #
      # @param name [Symbol] Profile name
      def initialize(name)
        @name = name
        @settings = {}
      end

      # Define a profile using DSL syntax
      #
      # @param name [Symbol] Profile name
      # @yield [ProfileDefinition] DSL block for defining profile
      # @return [Hash] Profile settings hash
      # @raise [ProfileError] if profile definition is invalid
      def self.define(name, &block)
        definition = new(name)
        definition.instance_eval(&block) if block
        definition.validate!
        definition.to_h
      end

      # The DSL's dimension setters: one per dimension in
      # VALID_DIMENSIONS, each recording the behavior the profile asks for.
      #
      # Plain +def+s, not methods generated from a block: Ruby refuses to
      # call a Proc-defined method outside the Ractor that defined it, so
      # generating the setters made a profile DSL block raise "defined
      # with an un-shareable Proc in a different Ractor" inside a worker
      # (lutaml/canon#365). VALID_DIMENSIONS stays the list the
      # validation reads; a dimension added to it adds a setter here, and
      # the profile DSL specs pin the two lists together.
      def text_content(behavior)
        @settings[:text_content] = behavior
      end

      def structural_whitespace(behavior)
        @settings[:structural_whitespace] = behavior
      end

      def attribute_presence(behavior)
        @settings[:attribute_presence] = behavior
      end

      def attribute_order(behavior)
        @settings[:attribute_order] = behavior
      end

      def attribute_values(behavior)
        @settings[:attribute_values] = behavior
      end

      def element_position(behavior)
        @settings[:element_position] = behavior
      end

      def comments(behavior)
        @settings[:comments] = behavior
      end

      # Set preprocessing mode
      #
      # @param mode [Symbol] Preprocessing mode
      # @raise [ProfileError] if mode is invalid
      def preprocessing(mode)
        unless MatchOptions::PREPROCESSING_OPTIONS.include?(mode)
          raise ProfileError,
                "Invalid preprocessing mode: #{mode}. " \
                "Valid options: #{MatchOptions::PREPROCESSING_OPTIONS.join(', ')}"
        end

        @settings[:preprocessing] = mode
      end

      # Enable/disable semantic diff
      #
      # @param enabled [Boolean] Whether to enable semantic diff (default: true)
      def semantic_diff(enabled: true)
        @settings[:semantic_diff] = enabled
      end

      # Set similarity threshold for semantic matching
      #
      # @param value [Numeric] Threshold between 0 and 1
      # @raise [ProfileError] if value is out of range
      def similarity_threshold(value)
        unless value.is_a?(Numeric) && value >= 0 && value <= 1
          raise ProfileError,
                "Similarity threshold must be between 0 and 1, got: #{value}"
        end

        @settings[:similarity_threshold] = value
      end

      # Validate the profile definition
      #
      # @raise [ProfileError] if profile definition is invalid
      def validate!
        @settings.each do |key, value|
          validate_dimension!(key, value) if VALID_DIMENSIONS.include?(key)
        end
      end

      # Convert to hash
      #
      # @return [Hash] Profile settings
      def to_h
        @settings.dup
      end

      private

      # Validate a dimension setting
      #
      # @param dimension [Symbol] Dimension name
      # @param behavior [Symbol] Behavior value
      # @raise [ProfileError] if dimension or behavior is invalid
      def validate_dimension!(dimension, behavior)
        unless DIMENSION_BEHAVIORS.key?(dimension)
          raise ProfileError,
                "Unknown dimension: #{dimension}. " \
                "Valid dimensions: #{VALID_DIMENSIONS.join(', ')}"
        end

        valid_behaviors = DIMENSION_BEHAVIORS[dimension]
        unless valid_behaviors.include?(behavior)
          raise ProfileError,
                "Invalid behavior '#{behavior}' for dimension '#{dimension}'. " \
                "Valid behaviors: #{valid_behaviors.join(', ')}"
        end
      end
    end

    # Custom error for profile definition issues
    class ProfileError < ::Canon::Error; end
  end
end
