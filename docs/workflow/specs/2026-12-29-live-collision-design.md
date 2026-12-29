# Exercise a stale triage decision (#1523)

## Goal

Check #1501 through the selected CLI at active-triage-closed. Preserve the
canonical lineage and allow focused repetition under [ADR 0300](../../adr/0300-live-collision-rollback.md).

## Global Constraints

Use existing uv Python 3.11 focused and 3.13 canonical, local Docker Compose
on macOS and Linux, the pinned fixture and the selected bzr. Keep the
packaged Linux gate, Intake and smoke intact. Add no dependencies.

## Success

1. Resolve CART and REPORT from the exact journal. As Devon (the CART
   triager in canonical events), read both. As assignee Priya change CART's
   summary and add a public comment. Check both logins, a strictly newer
   server timestamp and a single matching history and visible comment delta.
2. Devon submits the stale summary via flags, then a JSON array with
   current REPORT first and stale CART second. Propose a different summary
   for each than it currently holds. Require exit 14 on the single
   and 11 on the array with only CART failed and no successes. Compare both
   evidence sets to the observed actor, times, field, before/after values and
   comment ID and author. Recheck both views, histories and comments after
   each refusal. Ignore order of tied history entries, preserve duplicates.
3. Focused selection requires explicit replacement and the matching archive.
   Recurring replay saves only its own fresh verified boundary. Restore on
   success or failure, compare the journal and both baseline observations,
   and advance only on success. Preserve the primary and cleanup diagnostics.

## Failure model

- Actors and deployments — one local writer, weekly and manual replay,
  packaged Linux release job. Disposable loopback Bugzilla.
- Invariants and assets — original journal, untouched targets on refusal,
  private credentials, immutable candidate, visible attribution.
- Accepted failure classes — interrupted host or failed restore may require
  manual recovery in a disposable checkout. Fail the run.
- Covered elsewhere — CLI guard races and unavailable detail by #1501,
  bundle integrity by the pinned fixture, restore consent by ADR 0299.

## Threat model

- New boundaries — second fixture credential and captured CLI collision JSON.
  Widened boundaries — focused selection and in-run checkpoint lifecycle.
- Actors — trust the operator, candidate, pinned code and local Docker.
  Treat replies and accidental operator selections as fallible.
- Controls — scoped environment keys, checked identities, explicit argv,
  strict response comparisons and bounded labels. Retain private paths,
  endpoint checks, digest checks, focused lock and archive validation.
  Canonical restore uses only its run's private sibling store.
- Out of scope — hostile local processes or executable substitution by a
  malicious operator with direct access to Docker and both stores.
