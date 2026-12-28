# Receipt-based bug undo

## Problem and scope

#1508 needs a per-bug correction from a private receipt. Follow
[ADR 0292](../../adr/0292-bug-undo.md) and #1500 R1–R6. Leave existing updates,
tag handling and receipt production unchanged. No managed history or automatic merge.

## Global Constraints

Rust 1.89.0, current-thread Tokio, existing dependencies only. Stock Bugzilla 5.0,
5.2 and 5.3 with REST update support. Preserve published JSON, use Writers and
escape terminal controls. Keep all tests in sibling files or the functional harness.

## Success

1. `bzr bug undo PATH` consumes one trusted regular file, at most 64 MiB.
   Require LF-complete UTF-8 JSON Lines, v1 header and 1–1,000 distinct positive IDs.
   Require the exact ADR 0285/0286 object shapes, string pairs, UTC timestamps
   and one ordered confirmed non-null receipt per ID. Reject duplicate keys,
   extra records and missing data. An empty map is a no-op, still guarded.
2. Retain the normal mutation credentials and batch acknowledgement (over ten
   targets). Dry run skips confirmation and writes only. Compare the header
   with the resolved target before probes, ignoring only trailing slashes.
   Reject login, query or fragment. Never select a destination from the file.
3. Read each target via REST with projected fields. Require one matching ID and
   compare its timestamp before values. For a mismatch use ADR 0289 history and
   comment metadata, including unavailable or empty detail. Report failures
   across the preflight and write nothing on a collision, changed candidate
   value, missing required evidence or server error. Include skipped targets
   and dependency self-conflicts. Explicit XML-RPC mode cannot supply this
   strict REST read. Hybrid uses REST here. Do not mask server failures.
   Use the existing no-redirect transport for target and proof reads and
   writes. A redirect on write is uncertain. Never follow it.
4. Build one UpdateBugParams per bug from the positive list below. Compare
   candidate values exactly with added, then restore removed. Validate extra
   keys using the existing catalogue policy. No untrusted field name is a setter.
5. Apply nonempty inverses sequentially in file order through the existing
   receipt-aware update client. A confirmed response means accepted, even if
   optional receipt details are absent. On rejection, error or unknown outcome
   stop without retrying and leave later targets unattempted. No compensation.
6. Publish `bug-undo-result` for live and preview output. One report covers
   ordered rows, target IDs, candidate field names, skipped names with reasons,
   dry-run state and irreversible-effects notice. Distinguish preview, no-op,
   unattempted, refused preflight, confirmed, failed and unknown. Only the last
   three are attempted writes. Preserve structured batch failure and collision
   details plus human diagnostics. Exit 11 on per-target failures, normal errors
   on input or connection failure, 0 for completed passes with explicit skips.
   Explain history, retained comments, sent mail and potential new mail.
7. Prove exact round trips, omissions, online preview and refusal on stock
   containers. Update CLI reference and affected embedded skills together.

## Inverse policy

Use ADR 0288 measured spellings. Restore summary, whiteboard, url, priority,
severity, platform and op_sys as scalar strings, preserving commas and empty
whiteboard or URL. Treat invalid scalar evidence as a refusal.

For conditional fields use affirmative evidence, withhold on unproved conditions,
and fail preflight on required lookup errors. Keep interacting changes together.

- Version and target_milestone require a single current choice, no product move,
  an unchanged clock and a uniquely matching active old choice on that product.
- assigned_to and qa_contact require a unique exact active old login or a
  clearable QA contact. Use explicit values even after resets. Withhold when
  coupled to component or product changes. Clear only the measured isolated
  empty-to-login QA edit when the field is explicitly visible, still matches
  the added login, and the catalogue accepts qa_contact. Missing or hidden
  current evidence cannot authorize a write.
- Only a standalone single-member cc, keywords or see_also change qualifies.
  Require an explicit list, unambiguous membership and a legal member. Invert
  add/remove, never replace. Verify users for CC, check legal keywords before
  adding, and limit links to the measured external HTTPS GitHub issue form.
  Reject comma ambiguity. Withhold CC induced by a flag.
- Withhold alias, time and deadline, workflow, component and custom fields.
  Receipt and current projection cannot establish availability, edit rights
  and isolation, reverse transitions without effects, identical defaults or
  hook semantics respectively. Name other unsafe or unrecognized fields too.

## Failure model

- Actors and deployments
  - Authenticated people and automation using named or inline stock servers.
- Invariants and assets at stake
  - Correct server, bug and value. No partial preflight writes. Private receipts.
  - Truthful outcomes even after an indeterminate PUT or omitted field.
- Accepted failure classes
  - ADR 0288 second-resolution and read/write races. No atomic server guard.
  - Interruption or lost output can obscure committed writes. Inspect history
    before recovery. Partial writes stand because compensation can race too.
- Covered elsewhere
  - #1502 receipt production, #1501 evidence, #1585 tags, #1525 recurring tests.

## Threat model

- Added boundaries are file path and content. Widened boundaries are normal
  client reads, mutations and reports.
- Trust the operator to use an authentic file from a private directory and
  choose a trusted service. Treat values, server text and filenames as data.
- Reject nonregular or oversized files and duplicate JSON members. Do not
  echo file contents on errors. Bound projected reads by target count, fixed
  field lists, at most one product and two login checks or one member lookup
  per target plus two evidence reads per collision and normal client limits.
  Reuse auth, transport, error redaction, JSON and terminal escaping. Reports
  can reveal field names and visible history. Protect captured output.
- No signature or hostile local filesystem protection. A forged old value
  in a trusted file or a dishonest server is outside the v1 trust model.

## Skill evaluation

Operators and agents using bulk triage, triage, dry-run confirmation or
reference guidance should preview trusted receipts, ask before acting and
report omissions. Use the documented CLI and visible results only. Check
the examples against successful, stale and uncertain runs. Pass if the
instructions avoid replay, omit secret values and preserve manual recovery.
No new model calls or external service beyond the CLI.
