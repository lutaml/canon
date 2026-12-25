# frozen_string_literal: true

require "yeptris"

module Canon
  # The only place canon talks to a JSON engine: the yeptris C engine
  # (Yeptris::JSON — the strict JSON surface pinned to exact
  # JSON.parse semantics upstream). Canon does not use the stdlib
  # json gem.
  module JsonParsing
    module_function

    # Parse a JSON document.
    #
    # Duplicate object keys follow the resolved json gem's contract
    # (json >= 3 rejects, 2.x is last-wins — yeptris's parity rule).
    # Contracts that refuse duplicates in their own right (RFC 8785
    # JCS) pass `strict_duplicate_keys: true` (#389).
    #
    # @param json [String] the JSON text
    # @param strict_duplicate_keys [Boolean] refuse duplicate object
    #   keys regardless of the resolved json gem
    # @return [Object] the parsed Ruby document
    def parse(json, strict_duplicate_keys: false)
      ::Yeptris::JSON.load(json, strict_duplicate_keys: strict_duplicate_keys)
    end

    # Generate compact JSON text.
    #
    # @param obj [Object] the Ruby document
    # @return [String] the JSON text
    def generate(obj)
      ::Yeptris::JSON.dump(obj)
    end

    # Generate pretty-printed JSON text.
    #
    # The pretty serializer is a native C document serializer:
    # feeding it the compact native dump (parse_json) is ~5x faster
    # and allocates ~20x fewer objects than Yeptris::JSON.dump(pretty:
    # true), whose document is built by a per-node Ruby walk. The
    # output is byte-identical (the document writer's trailing newline
    # is stripped).
    #
    # @param obj [Object] the Ruby document
    # @param indent [String] the indent string
    # @return [String] the JSON text
    def pretty_generate(obj, indent: "  ")
      doc = ::Yeptris::Document.parse_json(generate(obj))
      out = doc.serialize_json_pretty(indent)
      out.end_with?("\n") ? out.byteslice(0, out.bytesize - 1) : out
    rescue ::Yeptris::ParseError
      # The document parser enforces a nesting-depth limit the strict
      # JSON load does not (i_structure_500_nested_arrays): fall back
      # to the per-node pretty walk, which has no such limit.
      ::Yeptris::JSON.dump(obj, pretty: true, indent: indent)
    ensure
      doc&.free
    end
  end
end
