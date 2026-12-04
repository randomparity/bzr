# CLI help and error schema accuracy

## Problem

The clear-flag examples, paging termination help, exit conversion comment, and
error schema description disagree with the CLI behavior tracked in #1086 and #1029.

## Scope

Correct the attachment upload and update help, bug update help, shared paging
help, executable conversion comment, and `api_code` schema and reference prose.
Add the clear example to the CLI reference's Flag Syntax table. The reference
already describes termination on an empty page. Manpages take descriptions
from the CLI definitions during generation. Existing runtime owners stay in
place. Capability help belongs to #1055, requestee validation to #1084, and
the Rust exit-code type to #1087.

### Failure model

- Actors and deployments — Terminal users and clients reading the local CLI's
  published error schema, including REST and XML-RPC Bugzilla deployments.
- Invariants and assets — Help describes accepted syntax and the pager's
  successful stopping condition. Schema prose describes when the CLI sends
  a fault code. Argument parsing, request behavior, and the JSON shape stay fixed.
- Accepted failure classes — A paginated search can fail before it reaches an
  empty page, including when the existing safety cap is exhausted.
- Covered elsewhere — Capability help #1055, requestee checks #1084, Rust
  exit-code type #1087, generated manpages in CI.

## Success

- All five flag help examples use `nameX`. Upload describes the clear status.
  Attachment and bug updates describe clearing an existing flag.
- For each search, an empty page signals the end of manual paging. With a
  positive effective limit, automatic paging advances by rows received until an
  empty page. A zero or unset effective limit uses a single unbounded request per
  search. `bug my` pages each selected category independently.
- The conversion comment describes conversion without a stale numeric ceiling.
- `api_code` prose identifies Bugzilla API faults including XML-RPC faults
  represented as API errors. XML-RPC protocol errors can have type `api` without
  an `api_code`.

## Validation

- focused-test — Run `bzr attachment upload --help`, `bzr attachment update --help`,
  and `bzr bug update --help`. Require the clear syntax at all five locations and
  reject the old syntax in each output. Clear the flag on the existing bug fixture.
- focused-test — Run `bzr bug list --help` to check both paging options. Keep the
  short-page progress assertion in the real paging phase and the existing zero-limit test.
- focused-test — Run `bzr schema error` to check the fault description. Keep live
  credentialless API fault checks for REST and XML-RPC, and run
  `make test-one T=non_struct_fault_is_xmlrpc_error` to check absence of a fault
  code for XML-RPC protocol errors. The help and schema checks fail against stale prose.
- task-test-not-applicable — The exit conversion edit removes a stale comment;
  the existing oversized-response test checks agreement between status 16 and
  the structured error.
- Run `make lint`, the default real Bugzilla functional suite and the
  `make test` pre-push guard.
