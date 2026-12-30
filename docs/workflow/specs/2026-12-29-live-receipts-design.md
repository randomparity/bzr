# Reconcile payments updates at blocker analysis (#1524)

At `release-blocker-analysis-closed`, run one batch as Rosa Marin before
the sign-off resumes. A missing bug could cause a refusal, but a real
third target lets us verify it stayed unchanged. The same probe serves
both runners under ADRs 0297, 0299 and 0300. ADRs 0285 and 0286 define
the two outputs.

## Global Constraints

Use the pinned bzr-live fixture and selected bzr, local Docker Compose on
macOS and Linux, uv Python 3.11 for focused checks and 3.13 for canonical.
Preserve smoke, triage, collision, the packaged Linux gate and the mandatory
functional matrix. Add no dependency.

## Success

1. Resolve the first three sorted aliases moving at cleanup from this
   journal. Require three distinct payments bugs at `pay-m-4-0`. Preview
   two moves to `pay-m-4-1` and a third to a nonexistent milestone. Require
   the intended dry run, unchanged views and history, no PUT, no update
   records and no receipt file.
2. Submit the same array. Verify three server PUTs in order and exit 11,
   two successes then a Bugzilla API refusal with a failed record and
   explicit null receipt. A preflight refusal cannot pass. Match private
   JSON Lines header to server and ordered IDs. Require exact ordered
   records on disk and stdout, including multiplicity. Each success must
   match its target's old and new milestones, new change time and single
   new Rosa history entry. Check the refused target remains unchanged.
3. Restore after preview or write attempts, including failures. Compare the
   journal bytes, views and history against baseline. Ignore history row
   order while retaining duplicates. Report failed stage and rollback
   together if both fail. Require the matching explicit local checkpoint
   and replacement consent in focused mode. Weekly and packaged runs save
   their own verified analysis boundary, require probe completion and
   rollback, then continue the original 37/0 to 27/10 transition.

## Failure model

- Actors and deployments — a local operator or weekly, manual or packaged
  job with one writer in a private loopback fixture.
- Invariants and assets — honest partial results, same candidate, original
  journal and three targets, private keys, receipt values and request logs.
- Accepted failure classes — host loss or failed rollback may require
  recovery of a disposable project. This invalidates the run.
- Covered elsewhere — bundle validation by the pinned fixture, concurrent
  editors outside the single-writer probes by #1501, undo by #1508.

## Threat model

- Added boundaries — candidate batch output and temporary file, server
  request order. Widened boundaries — local selection and checkpoint use.
- Actors — trust local Docker, pinned code and the operator. Treat CLI
  results and operator selections as fallible.
- Controls — verify Rosa, binary digest, CLI data and server order.
  Use private temporary storage, scoped environment key, argv calls and
  fixed failure labels. Project only synthetic request markers inside the
  verified container. Keep the focused lock, pin, archive and port checks.
- Out of scope — hostile executables or concurrent privileged local actors
  already controlling the disposable host and Docker.
