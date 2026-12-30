# Find the original photo report at active triage

A plausible list can omit the actual original. For #1526, check the
candidate's answer against a reviewed pair, independently of search order.
[ADR 0278](../../adr/0278-possible-duplicates.md) gives selection and ranking to Bugzilla.

## Global Constraints

Keep the pinned bzr-live project and selected binary on macOS and Linux.
Use standard-library Python with uv 3.11 for focused runs and 3.13 for
canonical replay. Preserve the functional matrix, smoke and existing probes.

## Success

1. At `active-triage-closed`, resolve both IDs from the accepted journal.
   Canonical events 31, 221 and 601 connect “My review photo is sideways”
   to “Photo upload rotates portrait pictures sideways”. Both contain
   “photo” and “sideways”. Event 621 resolves the original as FIXED before
   boundary 662. Reopening at 787 changes the answer.
2. As Rosa, run `bug possible-duplicates` by duplicate summary and duplicate
   ID. Require the original ID, summary, RESOLVED and FIXED in each list.
   Reject the source and repeated IDs. Allow other candidates and rankings.
   Require an empty list for a separate searchable term absent from the
   fixture. An empty known-pair lookup fails. Unsupported XML-RPC (exit 15)
   fails distinctly. Report an unexpected limitation for investigation.
3. Use the same read-only assertion before canonical triage writes and after
   the existing focused restore. Require explicit completion before success.
   Keep the weekly and packaged runs on the same walkthrough and preserve
   the journal, existing rollback and cleanup. A focused pass stays local.

## Failure model

- Actors and deployments — operators with private checkpoints, weekly CI
  and packaged-release CI with a disposable project.
- Invariants and assets — original identity and state, candidate identity,
  intact replay and private fixture data.
- Accepted failures — differing order and unrelated matches reflect server
  ranking. Neither can compensate for a missing original.
- Covered elsewhere — #1504 owns XML-RPC transport, #1521 owns checkpoint
  integrity, #1518 and #1520 own replay and publication gates.

## Threat model

- Added boundary — candidate JSON and exit status for duplicate discovery.
  Existing private actor and focused selection paths gain one check.
- Actors — trust the operator, chosen executable and pinned project to run.
  Treat CLI answers and server content as fallible and private.
- Controls — require the matching restore and consent, journal IDs, fixed
  argument vectors, Rosa's isolated key and digest checks. Parse captured
  responses strictly. Emit fixed labels only. Keep existing job timeouts.
- Out of scope — sandboxing arbitrary executables on the host. The existing
  runners require a trusted build.
