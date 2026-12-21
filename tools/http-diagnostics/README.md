# HTTP diagnostic conformance

Run `make check-http-diagnostics` before submitting request-field or diagnostic edits.
`make lint` and CI's Test Layout job invoke that same target, including this isolated,
locked Rust 1.89 tool's format, Clippy, synthetic fixtures and live source check.

The checker recursively reads production Rust in `src/client/` and `src/xmlrpc/`,
plus `src/bugzilla_auth.rs`, `src/http.rs` and `src/server_url.rs`. It excludes sibling
`*_tests.rs` and `test_helpers.rs`. The direct read dependencies are `CreateUserParams` in
`src/types/user.rs` and the existing `HttpStatus` Display attribute in `src/error.rs`.
It changes no runtime policy or CLI output.

Every two-element Rust tuple is a candidate key/value pair, regardless of whether
it comes from a direct query, `vec!`, `push`, a mapped iterator or another producer.
Header/map keys are classified too. Whole query arguments passed to `query` and
`get_json_query` require source review, including explicit, opaque or mixed arrays.
At `extend_pairs`, only visible pair keys are classified, not the iterator argument.
Visible pairs remain independently classified; checked query argument/value changes require
source review. Some tuples represent
version, authentication context or download results; their explicit `non-key` reasons
make this conservative tradeoff visible. Editing such a tuple requires reviewing its
entry. Ordinary path construction, comments, whitespace and line movement do not.

Tracing/error sinks require direct shared safe formatters or a reviewed site-specific exception.
Plain literals and `{}`, `{:?}`, `{:#?}` formatting of explicit safe values are routine.
Indexed `{0}`, other format syntax and implicit captures remain subject to review.
This is syntax conformance: changing the meaning of a producer without changing its
reviewed sink still requires human review. It is not a data-flow or secrecy inference tool.

When adding a credential field, update the shared declaration in `bugzilla_auth` and
use its constant at covered request sites. Preserve the canonical serde password
binding from ADR0227; field/container serializer changes require review. Headers have
separate sensitive classifications. Classify ordinary fields explicitly as public.
Use `crate::http::safe_url`, `diagnostic_text`, `redacted_body_excerpt` or
`single_line_body_preview` for new diagnostic values. `HttpStatus` may retain its
bounded raw body because its existing Display attribute applies `diagnostic_text`.

`policy.tsv` is a tab-separated reviewed inventory: occurrence count, kind, source,
function, normalized Rust tokens and rationale. It is sorted by kind/source/site/tokens;
lookup does not depend on line numbers. Changed counts, tokens, sites and stale entries
fail with a source location and remedy. Keep sensitive/public/non-key/boundary reasons
specific. Copying an exception to another function or adding another occurrence fails.

To inspect candidates, run:

```sh
cargo run --locked --quiet --manifest-path tools/http-diagnostics/Cargo.toml -- --inventory
```

This prints `REVIEW REQUIRED` candidates; it never updates the inventory. Review each
change against its producer and existing boundaries, then edit the affected rows and
rerun the canonical target. Do not replace the inventory wholesale to silence failures.
Outside-root transports and runtime/CLI proof belong to separately approved work.
