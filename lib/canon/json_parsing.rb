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
    # @param json [String] the JSON text
    # @return [Object] the parsed Ruby document
    def parse(json)
      ::Yeptris::JSON.load(json)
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
    # @param obj [Object] the Ruby document
    # @param indent [String] the indent string
    # @return [String] the JSON text
    def pretty_generate(obj, indent: "  ")
      ::Yeptris::JSON.dump(obj, pretty: true, indent: indent)
    end
  end
end
