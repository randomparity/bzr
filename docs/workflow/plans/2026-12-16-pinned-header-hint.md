# #1198 implementation plan

Base: main. Branch: feat/pinned-header-hint-1198.
Charter: #1198 WORK:SCOPE q1198-58073cc3. Full-spec; M/250 lines.

## Task 1 — Pin provenance and reachable error diagnostic (Cast)

Carry ConnectContext.initial_auth_pin privately into BugzillaClient. Add the
literal migration hint in check_response_status under the spec's conjunction.
Existing ownership remains; no caller migration or obsolete path. Protect
ADR 0123, error schema, auth policy and public client constructor.

Verification: focused-test, transport_tests.rs matrix exercises pin/effective
method/status/code and one-request counts; target_tests.rs proves connection
provenance. Expected red: matching pinned error lacks hint. Green command:
make test-one T=pinned_header_hint. Repeat after minimal implementation.
Functional: extend 08e restricted-member fixtures with explicit header REST
profile, table/JSON migration diagnostics on legacy 5.0/5.2; assert no hint
for query-param and anonymous profiles. Existing success direction remains.

## Task 2 — Document and verify

Update docs/bzr-cli.md with implemented diagnostic trigger. Verification:
task-test-not-applicable for prose; no executable contract outside Task 1.
Run make setup, make lint, make check-commit before implementation commit.
Push hook owns final full make test on candidate. Run make functional-test
on frozen commit; phase 17 verifies binary SHA. Run independent branch review,
defensive security verification and simplification before delivery.

## Review and handoff

Spec Failure model is the reviewed failure model. Run bounded independent design
review then scope audit. Branch review depth iterating, default budget 2; design
review rounds carried cumulatively. Leave ADR index to campaign (not coupled).
No merge/cleanup. Preserve exact review candidate and finish trusted publication
and MERGE-READY handshake. Record deferrals/notes even on approve.
