# Check installed project and weekly reporting across cleanup

For #1532 and #1514, release managers need to know when a plausible total
hides a lost bug. Verify the structured evidence people use to inspect
Bugzilla with the actual candidate before publishing it.

## Global Constraints

Use the same pinned replay and candidate on macOS or Linux. Preserve Rust
1.89.0, uv Python 3.13 for canonical and 3.11 for triage, both 180-minute
jobs, packaged x86_64 Linux selection and the functional matrix. Use the
installed weekly prerequisites (sh, jq, Python 3.9+, SHA-256 and standard
utilities). No new dependencies, CLI changes, fixture edits or prose grading.

## Design and success

1. Extend the installed session from #1531. At verified blocker analysis
   and cleanup use the named-query recipes from both installed skills.
   Check Rosa via whoami. Inspect the same payments list for pay-m-4-0
   and pay-m-4-1, including closed bugs. Run the PM projection with saved
   page size three. Run the weekly projection extended with target milestone
   and the prescribed 100-row override. Require complete JSON windows and
   exact, unique scenario IDs, summaries, statuses and milestones in both.
   The 37/0 split becomes 27/10. Separate milestone scopes would describe
   departures and arrivals without showing which field changed.
2. Follow ADR 0023 in a fresh report root beside the fixture. Use installed
   validation, fingerprint, build, selection, comparison and publication
   helpers. Match version, scope, server, fields, rules and bugs. Require a
   first baseline and its intact selection at cleanup. Require the ten
   expected milestone transitions, matching status and resolution changes,
   with no membership changes or limitations. Reject an otherwise valid
   prior snapshot with a different scope and show a dropped row fails.
   The private archive expires with the run. CLI snapshots have another
   format and remain separate.
3. Keep ADR 0308's before/after checks for persistent bug data and private
   configuration, including failure paths. Both strict stops need a distinct
   reporting result through the shared replay and packaged gate. Preserve
   cleanup on failure, existing checkpoint rollback and preceding checks.

## Failure model

- Actors and deployments — local maintainers, weekly, manual and release jobs.
- Invariants and assets — selected candidate, journal, actor, completeness,
  snapshot integrity, private profile and unchanged Bugzilla data.
- Accepted failure classes — the transient operations, volatile bookkeeping
  and checksum collisions outside ADR 0308's persisted comparison.
- Covered elsewhere — CLI snapshots (#1527), dependency analysis and
  readiness (#1531), focused restores (#1521), publisher internals (ADR 0023).

## Threat model

- Added boundaries — installed recipes and helpers, saved query and local
  evidence. Widened boundaries — existing CLI and package completion signals.
- Actors — trust the pinned fixture, candidate code, host and tools. Treat
  responses and Bugzilla text as fallible data.
- Controls — bind known recipe text to fixed arguments, use installed
  absolute paths and the existing isolated home and loopback configuration.
  Keep the key out of helper environments and argv. Validate typed data
  and exact paths, pin the original baseline by digest and expose only fixed
  stage diagnostics. Check profile bytes and project checksums in finally.
- Out of scope — malicious executables and a compromised host control the run.

## Verification

Exercise the installed helpers with offline captures, change later reads
independently, and remove each reporting marker in turn. Require real
functional coverage and the complete four-stop replay with cleanup.
