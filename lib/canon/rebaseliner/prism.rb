# frozen_string_literal: true

module Canon
  module Rebaseliner
    # The Ruby parser behind the rebaseliner.
    #
    # Ruby 4.1 ships prism as a bundled gem: under Bundler a consumer
    # bundle without a `gem "prism"` line cannot `require "prism"`, but the
    # interpreter's own parser is exposed as Ruby::Prism. Earlier Rubies
    # ship prism as a default gem, so the require always resolves there.
    Prism = if defined?(::Ruby::Prism)
              ::Ruby::Prism
            else
              require "prism"
              ::Prism
            end
  end
end
