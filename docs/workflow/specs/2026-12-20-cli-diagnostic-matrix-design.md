# Independent CLI diagnostic verification (#1415)

## Problem

The shared redaction policy and lint cannot independently prove CLI diagnostics.
Issue #1415 requires synthetic REST and XML-RPC checks across table, JSON and
NDJSON, including errors, retries, verbose logs and preservation controls.

## Scope

One test-only unit extends integration and functional coverage. A focused integration
module launches the real CLI against loopback wiremock fixtures, using literal synthetic
credential examples without importing the production marker list. The matrix covers
REST API errors, XML-RPC faults, HTTP status previews, retry-success, retry exhaustion and trace output
in each output format. Controls require ordinary diagnostic text and intentional bug
summary output, including credential-shaped text, to survive. A functional companion to
phase 18b independently exercises synthetic HTTP diagnostics through the real binary.
No runtime, interface, dependency, schema or ADR change; existing test owners remain.
Dispatch lifetime remains covered by the existing integration regression (ADR0180).

### Failure model

- Actors/deployments: developers and CI running trusted, synthetic loopback fixtures.
- Invariants/assets: independent expectations; actual process stdout/stderr, exit codes,
  error envelopes, bounded previews and preservation of intentional output.
- Accepted classes: arbitrary future credential fields are outside this fixed regression
  matrix; #1414's declaration guard addresses unclassified additions.
- Covered elsewhere: runtime policy #1413; lint #1414; existing preview-bound tests and
  ADR0180 lifetime test remain authoritative for their original cases.
- Boundary inventory: no new or widened production boundary; synthetic server responses
  cross the existing CLI diagnostic boundary. Test subprocess arguments are trusted.
- Actor model: fixture operator controls response bodies; no live credentials or servers.
- Controls: literal fixture tokens must be absent from diagnostics, redaction and ordinary
  markers present; intentional stdout retains its literal content; temporary config isolates
  the child from operator configuration and credential stores. Responses and retries bounded.
- Out of scope: new policy, vulnerability discovery, real credentials/keychain, remote probes.

## Success

Each named matrix row proves process status, stdout/stderr placement and redaction while
retaining a benign marker. JSON-family errors retain their existing error fields and
version-envelope distinction. Retry-success rows require two observed requests, a retry log and a successful bug result.
Verbose runs demonstrate that the trace/retry path executed.
Intentional output controls preserve literal fixture data in each format. The functional
companion runs in the existing container tier and uses only bounded local fixtures.
Sources: #1415, #1412; D148 scope approval and D168 design approval.

## Validation

- focused-test: `tests/cli_diagnostics.rs`, named diagnostic matrix and preservation cases;
  run `make test-one T=cli_diagnostic`. Prove assertions bite by temporarily changing only
  synthetic fixture output/expectations to violate secrecy, ordinary-text and intentional-output
  controls, observe failures and restore. No production control mutation.
- focused-test: functional phase 18b companion, registered with existing phase runner;
  change a synthetic expected marker, observe a failure, restore and run the coordinated
  `make functional-test` container tier against the pinned candidate binary.
- Full checks: `make check-commit`, `make lint`; pre-push `make test` verifies final candidate.
  No embedded skills changed, so `make skills-test` is not applicable.
