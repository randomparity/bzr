# Implement bounded XML-RPC parsing

Requirements: [spec](../specs/2026-12-02-bounded-xmlrpc-design.md), issue #1020,
WORK:SCOPE q1020-0f6fc111. Full-spec, M, fixed denominator 250 changed lines.

## File map
- src/xmlrpc/protocol/parsing.rs retains protocol value parsing; private depth
  plumbing and boolean validation satisfy the two parser contracts.
- src/xmlrpc/protocol/parsing_tests.rs owns defensive contract/boundary assertions.
- tests/functional/phases/16-attachments.sh gains normal XML-RPC nested/boolean
  compatibility assertions with authenticated and public reads.
- The spec and ADR 0091 record the changed error/depth contract. ADR index row pending.
No callers migrate and no production path is replaced or retained as a compatibility shim.
Expected implementation size: 120–220 changed lines (M) — parser arguments/guard,
boolean branch, sibling test helpers/cases and one functional phase block.

## One implementation task
Thread the private depth argument through value/array/struct/member parsing without
enforcement first. Add focused tests, confirm their assertion-stage failures, then
add the depth guard and strict boolean branches and pass the tests.
For depth rejection, exercise the private common entry with an exhausted budget in
red; run bounded end-to-end depth boundary tests after the guard exists. This proves
failure without submitting deeply nested input to the unguarded implementation.
Add the functional compatibility block, then run lint and the assembled full suite.

## Verification inventory
- value-depth contract: focused-test; root-at-zero and 128/129 boundaries,
  arrays, structs, mixed/fault paths, siblings, scalar/bare/empty leaves.
  RED: direct value entry rejects depth 129; GREEN: same plus response boundary tests.
- boolean contract: focused-test; valid numeric/text/mixed-case/whitespace/entity
  forms, malformed/empty values and malformed values nested in arrays/structs/faults.
  RED: malformed boolean returns XmlRpc; GREEN: same after whitelist change.
  Require the fixed `invalid XML-RPC boolean` diagnostic, without response reflection.
- real-consumer compatibility: focused-test; extend functional phase and run against
  the real server. New assertions test ordinary data; no invalid server fixture is needed.
- design records: task-test-not-applicable; prose records have no executable behavior.

## Completion
`make test-one T=xmlrpc::protocol::parsing::tests` must pass the focused suite.
`make lint` and `make test` must exit zero; mandatory hooks remain active.
`BZR_BZ_VERSION=bz50 make functional-test` must exit zero and explicitly PASS
`xmlrpc-attachment-booleans-authenticated` and `xmlrpc-attachment-booleans-public`.
Independent branch review, security pass and simplification before delivery.
No deferrals. Branch feat/bounded-xmlrpc-1020; BASE_BRANCH main.
