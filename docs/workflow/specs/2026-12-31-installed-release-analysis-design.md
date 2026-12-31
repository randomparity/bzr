# Check installed release analysis on the canonical replay

## Problem

Maintainers need reliable Bugzilla evidence from the CLI they will ship.
The small installed-skill fixtures and the release replay each cover only
part of that path. #1531 joins them in #1514 without grading generated prose.

## Global Constraints

Reuse one candidate, the pinned journal and disposable Docker Compose project
on macOS and Linux. Keep Rust 1.89.0, uv Python 3.13 for canonical, Python 3.11
for triage, both 180-minute job limits and packaged x86_64 Linux verification.
No new dependencies, public options, fixture changes or functional phase edits.

## Design and success

1. At the verified blocker-analysis stop, install from that binary in a
   private project. Collect as Rosa from the storefront tracker, depth three,
   both directions, include-traverse with RESOLVED. Run installed analysis and
   rendering. Verify the seven known server-qualified nodes, summaries,
   statuses, hop distances and reciprocal observations with the pinned
   scenario fold and journal. Match rendered inventory IDs too.
   Check products with matching candidate reads.
   Cart blocks storefront, the payments ledger bug and the fulfillment
   shipping bug. The latter two block the insights export. This is a walk
   through resolved nodes. Keep #1530's earlier open-blocker case separate.
2. At verified cleanup, install afresh. Follow the installed readiness
   command templates for two separate scopes. Inspect and run the prepared
   saved search `ALL Release 4.0 blockers` with complete ascending pagination.
   Match six signed RESOLVED/FIXED trackers and one separate open coordination
   bug by journal ID and summary. Require grant before closure via the
   existing intermediate open observations and the installed batch history
   recipe. Match the selected changes to the journal and the six single
   histories, with no such changes on coordination. Tied timestamps are valid only with the grant proof (ADR 0297).
   Check the exact ten open payments bugs at pay-m-4-1 with the milestone
   recipe, alongside the existing 37/0 to 27/10 check.
3. Reject incomplete evidence, including unknown nodes, caps, missing
   histories and truncated lists. Check for changes per
   [ADR 0308](../../adr/0308-canonical-read-evidence.md). End the failed
   run with existing cleanup. Keep private checkpoint rollback unchanged.
4. Require distinct evidence at both stops in the shared weekly and manual
   runner and the release archive gate. A separate replay would lose the
   journal binding and duplicate the slow path.

## Failure model

- Actors and deployments — trusted local maintainer, weekly, manual and release CI.
- Invariants and assets — exact binary, complete graph and readiness evidence,
  same replay, private actor key and unchanged bug data and profile.
- Accepted failure classes — volatile server bookkeeping, transient changes and
  checksum collisions outside the persisted comparison of ADR 0308.
- Covered elsewhere — earlier blocker visibility (#1530), focused restores
  (#1521), reporting and weekly snapshots (#1532), phase 18d/18e fixtures.

## Threat model

- Added boundaries — installed scripts and readiness templates, private server
  profile and database observations. Extended boundaries — existing candidate
  subprocesses and package evidence.
- Actors — trusted runner, candidate code and pinned fixture. Treat CLI,
  template, server and helper results as fallible and private.
- Controls — temporary home, project, config and outputs. Bind Rosa's
  environment key to the verified loopback project. Use absolute executable
  paths, fixed argument vectors and checked installed templates without
  executing Markdown as shell. Use fixed read-only SQL in the run's project.
  Validate typed evidence, capture output and expose fixed stage names only.
- Out of scope — a malicious executable or local host already controls the run.

## Validation

Vary identities, edges, policy, completeness, sign-offs, data, profile and
each caller's evidence individually. Confirm a real changed baseline refuses.
Require a full canonical pass, normal functional coverage and cleanup.
