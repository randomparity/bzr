# HTTP diagnostic conformance guard (#1414)

## Problem

The shared credential declaration and typed diagnostics in ADR0227 can drift without a
local/CI check. #1414 requires enforceable classification, location/remedy messages and fixtures.

## Scope

Add one isolated, locked Rust tool under tools/ using syn and proc-macro2 source spans
(D159–D161). Keep Rust 1.89 and compiled CLI behavior unchanged. Extend existing Makefile lint
and CI Test Layout entry points; no ownership transition or runtime compatibility path.

Recursively discover production Rust modules in src/client/ and src/xmlrpc/, plus
src/bugzilla_auth.rs and src/http.rs; exclude sibling test/helper files. Inspect tracing
macros and error sinks, query/header/map keys and uniform two-element tuple candidates, and
CreateUserParams serde fields and src/error.rs HttpStatus display attribute. Every covered request-key expression needs explicit
sensitive/nonsecret classification: unfamiliar spelling cannot bypass classification.
Bind query/body constants to the shared declaration and password to its existing serde
wire field; classify sensitive auth headers separately. Whole query arguments passed to
`query` and `get_json_query` require classification without array exemptions.
`extend_pairs` has visible pair-key coverage only (D166); no secrecy inference.

A reviewed site-scoped inventory records existing expressions, occurrence counts and reasons
for intentional raw or ordinary values, including explicit non-key tuple exceptions. Normalize Rust tokens so comments, whitespace and line movement do
not churn entries. Accept new diagnostics composed solely of literals and explicit shared
safe formatters; implicit format captures require classification like explicit arguments. Scan new covered files recursively.
Report path, source line, violated rule and remedy. Do not silently bless changed inventories.
Prefer this syntax-aware local tool over fragile text matching or a general lint framework.

### Failure model

- Actors and deployments: local contributors and CI enforcing reviewed static source policy.
- Invariants: no runtime changes, output/bounds/schema/exit-code/ADR0180 changes, or credentials.
- Accepted classes: arbitrary semantic changes inside approved raw exceptions require human
  review; outside-root transports require separate scope approval.
- Covered elsewhere: #1413 runtime redaction and ADR0180; #1415 independent CLI proof.
- Prevention/proof: AST discovery and explicit classifications, fail-closed unknown sinks,
  synthetic negative/positive fixtures, exact canonical local/CI invocation checks.

## Success

Reject an unfamiliar key absent from existing lists, serde password rename, and raw REST
and XML-RPC diagnostics with actionable locations. Accept formatter additions and formatting
changes. Run the identical canonical check locally and in CI. Document adding fields,
classification exceptions, bounded coverage, and running the check.

## Validation

- focused-test: tool tests use synthetic Rust trees for each classification, serde binding,
  recursive discovery, indirect keys, implicit captures and parse errors; mutations prove bite.
  Check field/container serde attributes and the existing HttpStatus display boundary.
- focused-test: bounded experiment reports the six required outcomes before integration;
  stop for approval if the proposed AST/classification assumptions fail.
- focused-test: tool fmt/clippy/tests and live check; structural local/CI wiring assertion.
- task-test-not-applicable: new functional phase, because compiled CLI behavior is unchanged;
  existing mandatory functional run remains required before PR.
- focused-test: full repository check-commit/lint and existing functional suite; independent
  design/scope/branch reviews and defensive specified-control verification.
