# frozen_string_literal: true

module Canon
  module Formatters
    # JSON formatter for canonicalization
    class JsonFormatter
      def self.format(json)
        parsed = parse(json)
        Canon::JsonParsing.pretty_generate(sort_json_keys(parsed))
      end

      def self.parse(json)
        # Validate before parsing
        Canon::Validators::JsonValidator.validate!(json)
        # Return as-is if already parsed
        return json if json.is_a?(Hash) || json.is_a?(Array)

        Canon::JsonParsing.parse(json)
      end

      # Build a key-sorted copy of the document and reject non-finite
      # numbers in the same walk. Overflow numbers parse to ±Infinity,
      # which JSON cannot represent: the rejection is canon's, so raise
      # own error (the i_number_real_*_overflow corpus family).
      # Yeptris::JSON.dump would otherwise serialize them as their
      # string spellings.
      def self.sort_json_keys(obj)
        case obj
        when Hash
          # Single pass: sorted keys once, one rebuilt hash. The
          # previous form (transform_values + sort.to_h) rebuilt every
          # container twice per canonicalization.
          sorted = {}
          obj.keys.sort.each { |key| sorted[key] = sort_json_keys(obj[key]) }
          sorted
        when Array
          obj.map { |item| sort_json_keys(item) }
        when Float
          return obj if obj.finite?

          raise Canon::ValidationError.new(
            "JSON cannot represent #{obj}: number out of range",
            format: :json,
          )
        else
          obj
        end
      end
    end
  end
end
