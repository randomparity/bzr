# 0288 — Which bug updates can be reversed from a receipt?

## Status

Accepted for [#1503](https://github.com/randomparity/bzr/issues/1503).

## Context

A second PUT can succeed while losing a restriction, changing a neighbour or
leaving someone on CC. [ADR 0285](0285-bug-update-receipts.md) also allows a
confirmed update with no usable receipt. #1508 needs a positive list of inverses
it can construct from a receipt and a guarded current read.

## Decision

**Build a limited undo.** Even the first seven fields below cover common batch
triage edits. Restore the previous field value. History remains, mail
cannot be recalled and comments cannot be undone.

Use the measurements on stock [5.0.6](../../tests/functional/experiments/bz50.jsonl),
[5.2](../../tests/functional/experiments/bz52.jsonl) and
[5.3.3+](../../tests/functional/experiments/bz53.jsonl). Unless marked otherwise,
each result below applies to all three versions. See the
[reproduction guide](../../tests/functional/experiments/README.md) for fixture
settings and how to read the 38 cases. All writes used raw REST as the fixture
admin with mail disabled. Values below abbreviate original → edited → final.

**Safe** requires the guards below and a lossless scalar inverse. **Conditional**
also requires the stated checks. **Unsafe** means leave it alone and name it,
including fields outside the three catalogues and the two custom fixtures.
A round trip using a known original can succeed even when the receipt alone
could not distinguish two originals.

### Safe

* **summary**. Before, original → After, revised → Before, original. Both commas survived as
  scalar text.
* **whiteboard, url**. Empty → comma-bearing text or URL → empty. Replay the whole removed
  string, including empty.
* **priority, severity**. Normal → High → Normal and normal → major → normal. Exact labels
  in both directions.
* **platform, op_sys**. All → PC or Linux → All. Exact scalar labels.

### Conditional

* **version, target_milestone**. 1 → 2 → 1 and --- → M2 → ---. Same product and original
  choice still valid there.
* **deadline**. null → 2030-05-07 → null. Require time visibility and edit rights. Empty
  delta means clear with an empty string.
* **estimated_time, remaining_time**. 0 → 2.5 or 1.25 → 0. Require those rights, exact
  decimal equality and an isolated edit without work or closing changes.
* **assigned_to, qa_contact and both reset controls**. Admin or empty → peer → original.
  The reset_assigned_to and reset_qa_contact tests restored the peer explicitly. Require a
  unique valid original login or clearable QA. Restore the value, never recompute defaults.
* **alias**. old-name → new-name → old-name. Single complete old and current alias, no
  delimiter ambiguity, old name available. Setting replaces the list.
* **cc, keywords**. Empty → one peer or keyword → empty. Only a standalone unambiguous
  member change with the original identity still legal. Invert add/remove, never replace the
  list.
* **see_also**. One external issue link added and removed. Only this external link form with
  a single unambiguous URL. Local reciprocal links untested.
* **component**. First → Second → First. Require same product, legal component and identical
  defaults with no induced changes.
* **status**. CONFIRMED → IN_PROGRESS → CONFIRMED. Only this allowed open transition with
  reverse enabled and no additional effects.
* **resolution with status**. Closed FIXED and reopened with empty resolution. Only the
  measured pair as a unit, legal reverse transition, no other changes or required comment.
* **cf_probe**. Empty → red, blue → empty. Only for the tested plain text definition with
  known identical semantics and no hooks.

### Unsafe

* **dupe_of**. Reopening cleared the duplicate. Both bugs retained new comments. The receipt
  had the target ID. History omitted it and both bugs changed.
* **product**. East → West → East restored component but lost the original group. Moving
  back did not restore visibility.
* **groups**. Empty → scope → empty. A transient access change can disclose a bug or prevent
  further access.
* **cclist_accessible, reporter_accessible**. true → false → true, receipts used 1 and 0.
  These affect access even when the value round trips.
* **flags**. Requested review from peer then cancelled by flag ID. Peer remained on CC. The
  display delta omits flag identity and cancelling did not restore CC.
* **blocks, depends_on**. Each edge and its reciprocal appeared then disappeared. Both
  writes advanced both bugs' clocks and histories.
* **work_time**. +1 then −1 restored actual time but increased remaining time to 1. Two
  comments persisted and the first receipt was empty.
* **comment, comment_tags**. A note and its correction persisted. Only 5.3.3+ kept the tag.
  5.0.6 and 5.2 returned an empty tag array. Empty change maps on all three. The CLI
  follow-up tag operation is separate.
* **comment_is_private**. Public → private → public. Empty receipts despite history entries
  and access effects.
* **minor_update**. Accompanying whiteboard round-tripped. Only whiteboard appeared in
  changes. Notification control has no inverse.
* **cf_colors**. One value containing a comma and two separate values both restored from
  snapshots. Both inverse receipts said `red, blue` was added. The server accepts both
  interpretations.

### Inventory boundary

The union in [ADR 0062](0062-field-list-enumerates-the-accepted-write-field-set.md)
admits names, without guaranteeing that a spelling invokes a setter. The list
uses the REST write names from UpdateBugParams or the admitted passthrough
keys. Catalogue names for the same data include short_desc, status_whiteboard,
bug_file_loc, bug_severity, rep_platform, bug_status, blocked, dependson,
bug_group, flagtypes.name and longdesc. Map the two access bits to receipt
names is_cc_accessible and is_creator_accessible. Use only the measured write
spellings. Treat alternative payload shapes and untested spellings as unsafe.

The two custom fields are included in the 61 names on 5.0 and 5.2. The 62nd
name on 5.3 is dupe_of, already a typed input on the earlier versions.

Other catalogue and BUG_FIELDS entries are **unsafe** for this undo.

- Metadata, computed or search fields provide no measured inverse. These are
  id/bug_id, creator/reporter, creation_time/creation_ts, last_change_time/delta_ts,
  classification, everconfirmed, assigned_to_realname, reporter_realname,
  qa_contact_realname, requestees.login_name, setters.login_name, commenter,
  content, days_elapsed, last_visit_ts, longdescs.count, owner_idle_time
  and percentage_complete.
- Comment metadata (comment_tag, longdescs.isprivate) is covered by the
  comment probes. attach_data.thedata, attachments.* and personal tag/tags
  belong to separate operations. bzr updates personal tags through XML-RPC.
  No REST update receipt was established for them. Creation-only inputs
  offer no inverse for an existing bug.

## Consequences

For #1508, bind to the same server and bug. Require confirmed outcome, one
matching row, a valid last_change_time and a complete map of string pairs.
An empty map proves no reversible field. Check current values against the added
side using exact field semantics, including membership and numeric conversion.
For a list, reject a delta that could represent several members. Never split
arbitrary strings on commas. Refuse ambiguous, missing, unsupported or stale
evidence. Preserve server errors and name omitted fields. If changes interact
or a condition cannot be verified, skip the coupled set.

Preflight the whole batch before writing. For either dependency direction,
both adding and removing the edge advanced the peer clock, even though the
receipt described only the source. Each source clock was later than **both**
prior clocks. Marking a duplicate advanced the target clock too, but reopening
did not. A batch can therefore invalidate its own earlier receipt. Compare
each current last_change_time with that bug’s receipt timestamp. On any
mismatch write nothing and show intervening changes. Do not waive this guard
for a suspected self-conflict. Dry run must check or disclose that it did not.
Second-resolution equality cannot exclude same-second edits. Retain the
existing confirmation and collision checks. Preflight provides no atomicity
against races during the batch.

## Considered & rejected

- **Skip undo.** judgment: even scalar triage corrections justify a narrow tool.
- **Split text lists.** verified: compare cf_colors and cf_split in each linked
  catalogue. Different arrays yielded the same added text.
- **Reconstruct from history alone.** verified: the dupe_of cases in those
  catalogues omit the target in history while the receipt records it.
