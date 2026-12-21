# ADR 0231: Shared Bugzilla request URL construction

## Status

Accepted (2026-12-21), issue #1426, operator D195.

## Context

REST, XML-RPC, auth probes and version discovery extend installation bases separately.
The existing url 2.5.9 library can own path operations, but segment appending uses a
different escape set and parsing a base before adding its separator loses trailing spaces.

## Decision

Use one private server_url module for request endpoints and existing identifier encoding.
For HTTP(S) bases without query or fragment, trim trailing literal slashes from the
original base, add the installation separator, parse, then use Url::set_path to append
the already encoded operation path without trimming the parsed path.
Keep one fallback returning the existing request string for invalid prepared URLs,
non-HTTP(S) URLs and query/fragment-bearing bases. Errors still arise from reqwest at
the existing request boundary. D195 explicitly authorizes this compatibility branch.
Keep the existing percent-encoding escape set and invalid-identifier errors.
D196 extends the diagnostic checker to src/server_url.rs, retaining existing roots
and moving only the unchanged reviewed validation-expression classification.
Hostname matching, endpoint identity and origin checks keep their separate owners.

## Consequences

No dependency, public interface, persisted representation or request-policy change.
Base strings used for discovery and TLS binding retain their current spelling.
Shared cases and received-request tests protect ports, IPv6, encoded-looking raw
identifiers, installation paths and normalization-sensitive bases.
The campaign owns the uncoupled ADR index row.

## Considered & rejected

- **Append raw segments.** verified: the bounded Rust 1.89.0 / url 2.5.9 experiment for
  #1426 shows -_.~ escaping and whole-dot handling differ from existing identifiers.
- **Parse before adding the separator.** verified: the same experiment changes
  /bz%20/rest/bug into /bz/rest/bug for a base ending in a space. Adding the separator
  first matches legacy parsing in 186 base/suffix comparisons.
- **Reject unusual bases.** judgment: changes accepted network behavior outside this
  refactor and conflicts with ADR0230's preserved network semantics.
