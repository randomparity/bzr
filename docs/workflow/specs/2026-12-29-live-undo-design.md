# Verify receipt-based undo before rollback (#1525)

At active triage Devon can correct two bugs with one receipt. Priya can
also invalidate the decision by editing the second bug. Check both cases
against Bugzilla 5.2. A restored database alone would mask a broken undo.

## Global Constraints

Use the pinned bzr-live fixture and selected bzr, local Docker Compose on
macOS and Linux, uv Python 3.11 for focused checks and 3.13 for canonical.
Preserve smoke, triage, collision, the packaged Linux gate and the mandatory
functional matrix. Add no dependency.

## Success

1. From the verified journal take REPORT then CART. Give them distinct
   prior values for summary, whiteboard, url, priority, severity, platform
   and op_sys (ADR 0288). Read them back. Change the seven fields on both,
   replace each alias and add a comment. Match the two ordered v1 records
   to the intended updates, views and new history. Run real undo on that
   file. Require two confirmed rows for the seven fields, named alias
   exclusions, and notice that history, comments and sent mail remain.
   Verify exact prior values and new inverse history for each bug, with
   the changed aliases, previous history and added comments still present.
2. Make another reversible two-summary batch with a fresh verified receipt.
   Have Priya change CART's summary and comment. Require matching new
   activity and a strictly later observed change time than its receipt
   before invoking live undo. REPORT must still be current. Require exit 11,
   REPORT unattempted and CART refused with collision evidence. Compare
   both views, histories and comments before and after refusal.
3. Perform both proofs before restoring. Reuse the active-triage bundle
   saved before the collision check, after its successful rollback (ADR
   0300). Restore even after a failed attempt. Require original journal
   bytes and both original snapshots before proceeding. A failed proof
   or rollback fails the run. Require both checks in weekly and packaged
   runs. Allow focused undo only with explicit replacement of a verified
   matching checkpoint under ADR 0299.

## Failure model

- Actors and deployments — local, weekly, manual and release jobs with
  one operator and scripted actors in an isolated loopback project.
- Invariants and assets — correct inverse per ID, credible refusal before
  writing, preserved replay, private credentials and receipts.
- Accepted failure classes — loss of the host or failed restoration can
  require discarding the private project. Such runs cannot qualify.
- Covered elsewhere — ADR 0292 owns inverse policy and limits of
  second-resolution preflight, including concurrent races after the read.
  The pinned fixture checks bundle integrity.

## Threat model

- Added boundaries — receipt and undo output. Widened boundaries — focused
  selection, actor commands and the existing checkpoint callback.
- Actors — trust Docker, operator, pinned fixture and selected executable
  to run locally. Treat responses, files and selections as fallible.
- Controls — check ID, actor, digest and evidence. Keep private temporary
  paths, scoped environment keys, argv execution and fixed failure labels.
  Preserve pin, journal, lock and port checks. Never log raw replies.
- Excluded threats — a hostile operator or executable with local Docker
  access already controls the disposable stack.
