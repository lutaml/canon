# frozen_string_literal: true

module Canon
  module Comparison
    # JSON comparison class
    # Delegates to RubyObjectComparator for actual comparison logic
    class JsonComparator
      #
      # GLOBAL READ-ONLY content: published deep-frozen on the main Ractor
      # so worker Ractors read the same table — a shallow-frozen Hash is
      # unshareable, and matching raised Ractor::IsolationError on it
      # (canon#366).
      DEFAULT_OPTS = Canon::RactorSupport.shareable_value(
        verbose: false,
        match_profile: nil,
        match: nil,
        preprocessing: nil,
        global_profile: nil,
        global_options: nil,
        diff: nil,
      )

      class << self
        def parse(obj)
          parse_json(obj)
        end

        def equivalent?(json1, json2, opts = {})
          opts = DEFAULT_OPTS.merge(opts)

          match_opts_hash = MatchOptions::Json.resolve(
            format: :json,
            match_profile: opts[:match_profile],
            match: opts[:match],
            preprocessing: opts[:preprocessing],
            global_profile: opts[:global_profile],
            global_options: opts[:global_options],
          )

          opts[:match_opts] = match_opts_hash

          obj1 = parse_json(json1)
          obj2 = parse_json(json2)

          differences = []
          result = RubyObjectComparator.compare_objects(obj1, obj2, opts,
                                                        differences, "")

          if opts[:verbose]
            preprocessed = lambda do
              [
                obj1.is_a?(String) ? obj1 : Canon::JsonParsing.pretty_generate(obj1),
                obj2.is_a?(String) ? obj2 : Canon::JsonParsing.pretty_generate(obj2),
              ]
            end

            ComparisonResult.new(
              differences: differences,
              preprocessed_strings: preprocessed,
              format: :json,
              match_options: match_opts_hash,
            )
          else
            result == Comparison::EQUIVALENT
          end
        end

        private

        def parse_json(obj)
          return obj unless obj.is_a?(String)

          begin
            Canon::JsonParsing.parse(obj)
          rescue ::Yeptris::JSON::ParseError
            obj
          end
        end
      end
    end
  end
end
