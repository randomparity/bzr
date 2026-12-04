# Reduce JSON formatting allocations (#1093)

## Problem

The successful JSON writers copy each serialized string while escaping bidi controls.
Projected NDJSON rebuilds a serialized value tree after applying field selection.

## Scope

Keep escaping and record writing in `src/output/formatting.rs`. Introduce a private
borrow-or-escape helper that finds the first selected bidi control before allocating.
Keep the public `escape_json_bidi(&str) -> String` as the owned wrapper. Both successful
JSON writers consume the borrowed or escaped text immediately.

Let projected NDJSON pass its already projected tree to a private NDJSON writer for values.
Generic NDJSON still serializes into one tree and delegates to that writer. Preserve the
existing record loop and serializer. Defer masking to #1075 and result ownership to #1058.

### Failure model

- Actors and deployments — CLI clients rendering Bugzilla responses to stdout and Rust
  library callers using the exported escaper.
- Invariants and assets — Output bytes, escaping of bidi controls in keys and values (ADR 0072),
  UTF-8 boundaries, newline and record boundaries, key selection, public signature.
- Accepted failure classes — Serialization and writer failures retain each existing writer's
  policy. This change introduces neither a new error nor a new write destination.
- Covered elsewhere — Table control escaping (ADR 0065) and credential masking (#1075).

## Success

Common payloads without bidi controls avoid an allocation for the second string. The
projected NDJSON writer avoids the second tree allocation. On representative inputs,
confirm lower allocation counts and requested bytes while preserving complete output bytes.

## Validation

- focused-test: `make test-one T=output::formatting::tests`. Before production edits,
  `json_formatting_preserves_exact_bytes` checks pretty JSON for a nested object with bidi
  and ordinary Unicode, and projected NDJSON for ordered rows and omitted keys.
  Temporarily bypass escaping and projection to observe failures, then restore them.
  Existing tests cover singleton, scalar and empty-array output.
- focused-test: In the same command, `public_escaper_returns_owned_json` binds the public
  re-export to `fn(&str) -> String` and asserts exact bytes. A signature change fails compilation.
- focused-test: Run a single-threaded counting-allocator probe that compiles the real
  formatter sources with `rustc -O` against the same dependencies and preallocates output.
  Compare allocation/reallocation calls, requested bytes and complete documents for
  a plain bug, a bidi-bearing bug and 96 projected product records. The baseline
  must allocate more in the plain and projected cases, with identical output.
- Run `make lint`, the full quiet test gate, and `make functional-test` using Docker.
  Compare baseline and tested release binary bytes for credentialless
  `product list --fields id,name` against the same real server in JSON and NDJSON.
