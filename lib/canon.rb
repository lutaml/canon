# frozen_string_literal: true

require "canon/version"
require "canon/errors"
require "canon/ractor_support"

# The autoloads are declared before the requires below because
# Canon::Config resolves Canon::ColorDetector while it loads, and a
# non-main Ractor cannot autoload on Ruby 3.3.
module Canon
  autoload :Cache, "canon/cache"
  autoload :Cli, "canon/cli"
  autoload :ColorDetector, "canon/color_detector"
  autoload :DiffFormatter, "canon/diff_formatter"
  autoload :Digest, "canon/digest"
  autoload :Json, "canon/json"

  SUPPORTED_FORMATS = %i[xml yaml json html html4 html5 string].freeze

  # Format content based on the specified format type
  # @param content [String] The content to format
  # @param format [Symbol] The format type (:xml, :yaml, :json)
  # @return [String] The formatted content
  def self.format(content, format = :xml)
    get_formatter(format).format(content)
  end

  # Parse content based on the specified format type
  # @param content [String] The content to parse
  # @param format [Symbol] The format type (:xml, :yaml, :json)
  # @return [Object] The parsed content
  def self.parse(content, format = :xml)
    get_formatter(format).parse(content)
  end

  # rubocop:disable-next Metrics/MethodLength
  def self.get_formatter(format)
    case format.to_sym
    when :xml
      Formatters::XmlFormatter
    when :yaml
      Formatters::YamlFormatter
    when :json
      Formatters::JsonFormatter
    when :html
      Formatters::HtmlFormatter
    when :html4
      Formatters::Html4Formatter
    when :html5
      Formatters::Html5Formatter
    else
      raise Error, "Unsupported format: #{format}"
    end
  end

  # The format shorthands: parse_{format}, format_{format} and
  # digest_{format} for every formatter-backed format in
  # SUPPORTED_FORMATS (+:string+ is comparison-only and has none).
  #
  # These are plain +def+s, not methods generated from a block: Ruby
  # refuses to call a Proc-defined method outside the Ractor that defined
  # it, so generating the family from a block made the whole shorthand API
  # raise "defined with an un-shareable Proc in a different Ractor" inside
  # a worker (lutaml/canon#365). The format list is small and closed, so
  # the methods are spelled out; SUPPORTED_FORMATS names the list and
  # {get_formatter} resolves it.
  def self.parse_xml(content)
    parse(content, :xml)
  end

  def self.parse_yaml(content)
    parse(content, :yaml)
  end

  def self.parse_json(content)
    parse(content, :json)
  end

  def self.parse_html(content)
    parse(content, :html)
  end

  def self.parse_html4(content)
    parse(content, :html4)
  end

  def self.parse_html5(content)
    parse(content, :html5)
  end

  def self.format_xml(content)
    format(content, :xml)
  end

  def self.format_yaml(content)
    format(content, :yaml)
  end

  def self.format_json(content)
    format(content, :json)
  end

  def self.format_html(content)
    format(content, :html)
  end

  def self.format_html4(content)
    format(content, :html4)
  end

  def self.format_html5(content)
    format(content, :html5)
  end

  def self.digest_xml(content, algorithm: Canon::Digest::DEFAULT_ALGORITHM)
    digest(content, :xml, algorithm: algorithm)
  end

  def self.digest_yaml(content, algorithm: Canon::Digest::DEFAULT_ALGORITHM)
    digest(content, :yaml, algorithm: algorithm)
  end

  def self.digest_json(content, algorithm: Canon::Digest::DEFAULT_ALGORITHM)
    digest(content, :json, algorithm: algorithm)
  end

  def self.digest_html(content, algorithm: Canon::Digest::DEFAULT_ALGORITHM)
    digest(content, :html, algorithm: algorithm)
  end

  def self.digest_html4(content, algorithm: Canon::Digest::DEFAULT_ALGORITHM)
    digest(content, :html4, algorithm: algorithm)
  end

  def self.digest_html5(content, algorithm: Canon::Digest::DEFAULT_ALGORITHM)
    digest(content, :html5, algorithm: algorithm)
  end

  # The canonical digest of a document (W5.3): the hash of its
  # canonical form. See Canon::Digest for the stability contract.
  def self.digest(content, format = :xml, algorithm: Canon::Digest::DEFAULT_ALGORITHM)
    Canon::Digest.digest(content, format, algorithm: algorithm)
  end
end

# Nokogiri is optional: loaded lazily by Canon::NokogiriLoader only for
# HTML support and the raw CANON_XML_BACKEND=nokogiri engine. XML runs on
# moxml's resolved adapter (leptris), which ships native gems for every
# platform nokogiri does not.
require "canon/nokogiri_loader"
require "canon/xml_backend"
require "canon/xml_parsing"
require "canon/yaml_backend"
require "canon/yaml_parsing"
require "canon/json_parsing"
require "canon/config"
require "canon/data_model"
require "canon/xml"
require "canon/html"
require "canon/formatters"
require "canon/comparison"
require "canon/diff"
require "canon/tree_diff"
require "canon/validators"
require "canon/pretty_printer"
require "canon/options"
require "canon/commands"

require "canon/rspec_matchers" if defined?(RSpec.configure)
