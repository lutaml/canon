# frozen_string_literal: true

module Canon
  # Two-tier Ractor support for canon's process-level state
  # (lutaml/canon#361):
  #
  # * GLOBAL READ-ONLY content can be shared. The character-map tables are
  #   built once on the main Ractor and published deep-frozen
  #   ({shareable_value}); every Ractor reads the same object.
  # * CONTEXT information is likely not to be shared. A memo written while
  #   the library runs (the Rebaseliner's line shifts) or probed lazily
  #   (the native C14N probe) lives per Ractor: the main Ractor keeps it
  #   in the owning module's ivar, a worker in that Ractor's local bag
  #   ({local}) — Ruby forbids a non-main Ractor from setting a class or
  #   module instance variable.
  module RactorSupport
    # The worker Ractors' memo bag.
    LOCAL_SLOT = :canon_ractor_local

    module_function

    # True in the main Ractor, and on runtimes without Ractor.
    def main_ractor?
      !defined?(::Ractor) || ::Ractor.current == ::Ractor.main
    end

    # Deep-freeze +value+ and mark it shareable — the form a table read
    # from a non-main Ractor must have.
    def shareable_value(value)
      return value unless defined?(::Ractor)

      ::Ractor.make_shareable(value)
    end

    # The current Ractor's memo bag (per Ractor: each Ractor has its own
    # threads).
    def local
      Thread.current[LOCAL_SLOT] ||= {}
    end
  end
end
