# Successful bug writes with failed follow-up steps

## Problem and authority
Issue #1368 and native parent #1338 require recovery data for two compound writes:
a single bug update whose comment tagging fails, and a clone whose back-reference fails.
The updated/created bug exists; hiding its ID or step error invites duplicate mutations.
The frozen scope is [WORK:SCOPE](https://github.com/randomparity/bzr/issues/1368#issuecomment-7843973801).
Operator Decision 75: "DECISION: Approve the #1368 design".
Exclusions/owners: Empty; narrowed from issue: none. Complexity M; fixed denominator 250.
[ADR0200](../../adr/0200-compound-bug-recovery-results.md) records the output decision.

## Architecture and scope
Command orchestration keeps ownership of writes; resource output types keep serialization.
No ownership transition or internal Rust caller migration is needed. Strict clone readers
select `compound-create-result` on exit 11 and `action-result` on full success.
Reuse `SubStepFailure` and `CompoundCreateResult` for clone.
Introduce sibling `CompoundUpdateResult` with
`resource`, `action`, `id`, and `failed`; its constructor fixes bug/updated values.
Single update first performs its existing update. A subsequent tag lookup or tag PUT failure
warns on stderr, emits the ID and `SubStepFailure::comment_tags(error)` on stdout through
`write_result`, then returns `ensure_batch_complete(1, 1)` (exit 11).
Clone creates once, attempts its existing supplementary comment once, and captures its error
as `SubStepFailure::comment(error)`. Only partial failure uses CompoundCreateResult.
Successful branches retain their existing ActionResult and table wording. Primary failure
propagates before emitting a success result. Existing client retry policy is unchanged.
Publish `compound-update-result` as a closed body schema and register it with `bzr schema`;
resource enum admits bug, action enum updated, failed step enum comment_tags, required error.
The schema describes the body under the existing JSON envelope or a single NDJSON record.
The existing compound-create schema also documents clone partial failures.
Decision 77 assigns SCHEMA_VERSION=4.0.3 in src/output/mod.rs, with its direct pinned
schema test, functional assertions (08,08e,18a,18d), README, CLI and embedded commands/
json-recipes references. Preserve the historical 4.0.2 --web compatibility note.

## Success
1. These single-update follow-up failures emit bug/updated, the successful ID, and a nonempty
   failed list carrying comment_tags and the actual error; the returned error exits 11.
2. Clone back-reference failure emits bug/created, the new ID and comment/error, and exits 11.
3. For these two paths, warnings remain on stderr, JSON/NDJSON recovery results on stdout;
   table output still identifies the successful bug while warning and returning exit 11.
4. Primary failures produce no successful result; full successes have no failed field.
5. Unit, dispatch integration and real functional tests prove payloads, streams, exit status,
   schema validity and exactly one primary write. Real readback proves the primary mutation
   and existing comment persist despite follow-up failure. The rejected clone back-reference
   is absent. Tag presence may reflect the primary update's hint and does not prove that
   the separate tagging follow-up succeeded (Decision 86).

## Global Constraints
Rust 1.89.0 MSRV. No new dependencies, flags, persistence formats, or runtime threading.
Preserve declared release targets: x86_64-unknown-linux-gnu, aarch64-unknown-linux-gnu,
powerpc64le-unknown-linux-gnu, s390x-unknown-linux-gnu, aarch64-apple-darwin,
x86_64-pc-windows-msvc, aarch64-pc-windows-msvc.
Use Writers, sibling tests, existing client policy and JSON envelope version 4.0.3.

## Failure model
- Actors and deployments: local CLI operators, headless CI and redirected output;
  authenticated supported Bugzilla containers and configured REST/XML-RPC/hybrid clients.
- Invariants and assets: successful bug writes and posted comments must remain discoverable;
  recovery body must distinguish primary, partial and full success; no orchestration replay.
- Accepted failure classes: existing ignored output-writer I/O errors remain the existing
  policy; this change cannot make a broken stdout pipe deliver recovery data.
- Covered elsewhere: client transport/auth/retry policy and JSON escaping stay with their
  current owners; config locking stays with Config; keyring defaults are sibling #1369.

## Validation
Use focused red/green tests before implementation, including lookup and tag-write failures,
clone comment failure, primary errors and full success. Exercise JSON, NDJSON and table output.
Schema tests serialize the actual new type and reject missing/wrong fields, unknown steps
and an empty failed array; the new array requires minItems 1.
Dispatch tests parse CLI arguments and capture separate streams; the functional phase drives
the real binary against supported containers and reads back the committed writes.
For update, use a valid tag and the unchanged retry-status-proxy.py configured for
GET /rest/bug/<id>/comment. It forwards the real primary update and injects one HTTP429
after a successful comment lookup. With --retry 0, the lookup error reaches the recovery
branch without a second lookup. Require the helper's counts file to contain exactly [200],
the stdout failed entry to identify comment_tags/429, and the primary field and one marked
comment to persist when read directly from Bugzilla after stopping the proxy. Do not assert
tag absence: Bugzilla5.3 can apply the primary tag hint. The old overlength-tag fixture
fails during the primary update there and cannot establish this follow-up contract.
For clone,
a temporary database fixture trigger rejects only its exact back-reference text, allowing
normal bug creation and source reads. Give the clone a unique summary and require its query
results to contain exactly the reported ID, independent of per-ID readback.
Drop the trigger on normal and early exits. Reuse the existing container SQL and HTTP
fixture helpers without editing them or adding a product interface. The temporary proxy
uses a loopback ephemeral port, bounded readiness and owned-process reaping on normal and
early exits, following phase17c and stop_fixture_process; preserve phase_cleanup.
VM and independent review start only with campaign capacity grants. No PR before green live tests.
