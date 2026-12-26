# Security Policy

canon is the canonicalization, formatting and semantic-comparison library for
the Metanorma, Lutaml and Relaton ecosystems: it produces canonical forms used
for comparison and digital signatures, and it handles untrusted XML, HTML, JSON
and YAML. Reports are welcome and are handled through the Ribose CVE Numbering
Authority.

## Supported versions

Security fixes ship in the next patch of the current `0.3.x` line and are
published as GitHub Security Advisories with the patched version. The gemspec
floor (`required_ruby_version >= 2.7.0`) is unchanged by security releases.

| Version            | Supported          |
|--------------------|--------------------|
| 0.3.143 and later  | :white_check_mark: |
| < 0.3.143          | :x:                |

## Reporting a vulnerability

Please do not open a public issue for a security problem.

1. **GitHub private vulnerability reporting** — the "Report a vulnerability"
   button on this repository's Security tab
   (<https://github.com/moxml/canon/security/advisories/new>). This is the
   fastest path: the report becomes a draft advisory only maintainers can see.
2. **Ribose Security Feedback form** — <https://www.ribose.com/security/feedback>
   if you prefer not to report through GitHub.

Include the canon version, the format and engine in use (XML: leptris or
nokogiri; YAML/JSON: yeptris, psych or stdlib), the Ruby version, and a minimal
document or script that reproduces the behaviour. We aim to acknowledge within
3 business days and to ship a fix in the next patch release; reporters are
credited in the advisory unless they prefer otherwise.

## What counts

In scope:

- Canonicalization and comparison correctness on untrusted input — cases where
  a canonical form or an equivalence verdict diverges from the specification
  (W3C XML C14N 1.1, sorted JSON/YAML keys, HTML fragment rules) in a way the
  caller did not ask for, or where formatting changes signature-relevant bytes.
- Crashes, heap corruption or aborts reachable through the public API,
  including worker threads and Ractors.
- Resource exhaustion on untrusted documents (quadratic or exponential
  parsing, canonicalization, comparison or regular-expression backtracking).
- Divergence between engines (leptris vs Nokogiri, yeptris vs Psych/stdlib)
  that a consumer relies on for signatures or canonical digests.

The engines themselves (leptris, yeptris, Nokogiri/libxml2, REXML, Psych) are
separate projects; engine-level memory-safety bugs belong upstream as well, and
we will help route them.

## Advisories

Published advisories are listed under
<https://github.com/moxml/canon/security/advisories> and cross-published
as Ribose advisories at <https://open.ribose.com/security/advisories/>.

No advisories have been published for canon.
