# Safe functional attachment failure reports

## Scope

Issue #1388; charter q1388-530a683a and operator Decisions56/104 govern this light spec.
Only the harness renderer, its phase-driver fixtures, and phase16 live proof change.
VM/runner lifecycle belongs to #1387, timing to #1366, CLI error output to #1328;
transfer and retry changes require a separate operator request. No deferrals.
Complexity M fixes the design denominator at250 changed lines.

## Behavior

`run_bzr` records attachment download batch context after projection, including
credentialless calls; one positional ID without `--bug` retains its existing preview.
Batch detection follows the existing handler: multiple positional IDs or `--bug`.
`_project_envelope` resets context for every caller, including raw and sidecar captures.
On a failed assertion for that invocation, the existing capture renderer replaces
both raw previews with a structured summary from projected `BZR_STDOUT`.
The original capture files, CLI bytes, exit status, assertion outcome and counters stay unchanged.
Other command previews retain existing behavior.

Read both `bug_results` and `attachment_results`, selecting records with status `error`,
including records after arbitrarily many successful entries. Show at most five targets
in bug-then-attachment order and an omitted-failure count when needed.
Emit only an integer decimal bug/attachment identifier (at most20 digits) or `unknown`,
and a fixed category chosen from error text: timeout, not found, access denied,
I/O failure, or transfer failed. Classification is heuristic; unmatched text is transfer failed.
Never emit source error text, stderr, paths, file names, response bodies, payloads or credentials.
Output consists of a fixed prefix, bounded identifier, category and optional count only.
Missing captures, malformed JSON, wrong shapes, no usable failures across both arrays and records
without a usable failed target produce a short fixed unavailable-details fallback.
Do not expose parser diagnostics. Rendering never changes a test result.

## Failure model

Local Bash+jq functional harnesses on supported host environments are the deployment.
Untrusted captured JSON and error text can contain secrets, control characters or huge values;
allowlisted output tokens and bounded identifiers prevent their disclosure in this preview.
Malformed records fall back rather than aborting a phase. The parser may read the entire
capture to find late failures; bound output, without imposing a capture-size cap that hides them.
Resource exhaustion and generic previews for other commands remain outside this change.

## Validation

- Mode: focused-test — tools/functional-phase-tests.sh drives real renderer/capture projection;
  positional and bug failures, late failure, omitted count, malformed/missing/wrong-shape
  records, sensitive huge strings and invalid identifiers. Assert bounded output, no fixture
  marker disclosure, byte-identical captures, preserved status/counters, reset on raw/direct projection and single-file calls.
  First run against the old renderer must fail; green command: `bash tools/functional-phase-tests.sh`.
- Mode: focused-test — phase16 exercises real positional and bug partial downloads, including
  credentialless access, captures a deliberately failed assertion in a subshell and checks
  the target/category while preserving phase outcome. Run `make functional-test-all`.
- Run `make check-commit`, `make lint`, required hooks and CI. No skills payload changes;
  skills-test is not applicable. No new architecture or dependency requires an ADR.
