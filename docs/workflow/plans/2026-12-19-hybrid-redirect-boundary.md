# Hybrid fallback redirect investigation plan

BASE_BRANCH: main at e15c47cf35f1cce4a9c8fa4a10c62437a493f460.
Branch: feat/hybrid-redirect-boundary-1390.
Expected implementation size: 40–180 changed lines across fixture/phase/docs,
conditional on reproduced evidence; estimate does not replace M denominator250.
Authority: frozen scope in issue comment 7869060388; D65 and D124. No deferred work.

## 1. Establish controlled evidence

Wait for the assigned VM lease before any runtime/image writes. Verify immutable
CGI/current image IDs and actual handler setup; build one release binary and record
its SHA-256. Reuse that binary across sequential single-server runs of the existing
paging phase with isolated synthetic test credentials. Capture safe boundary data
only, in one observation window per image and actor: before the next invocation,
record exit, fallback/sort verdicts and the query-free method/path/status sequence,
including a missing hop. Collect before teardown. Use exact-name teardown between
images. Keep both actors, retry0 and exact sort.
- focused-test: existing 08b-bugs-paging Hybrid authenticated/anonymous cases.
- task-test-not-applicable: evidence notes have no executable behavior; verify claims
  against captured immutable inputs and outcomes instead of testing prose.

## 2. Resolve only demonstrated behavior

If current failure reproduces, isolate the response/request boundary cause and add a
focused regression at the fixture/phase or directly evidenced Hybrid boundary.
Deliberately break the corrected behavior, observe regression failure, restore and
observe success. Correct the owner without new retries or weakened assertions.
If it does not reproduce, write bounded evidence and rebuild guidance, retaining
uncertainty about history. No unobserved transport fix is authorized.
- focused-test: regression selected from the observed cause; no speculative test.
- task-test-not-applicable: when no current defect is reproduced, no behavior change
  exists to mutate; the controlled comparison is the criterion's evidence.

## 3. Verify and deliver

Run make check-commit and make lint; run applicable focused fixture/shell checks.
Run make functional-test with a private current image at minimum, exact teardown,
and report actual coverage. Embedded skills are outside this scope, so skills-test
is applicable only if a newly authorized change reaches that payload.
Run independent required design review and scope audit before implementation;
perform iterating branch review, defensive static security review if triggered,
and simplification before final exact-head review and delivery. Root allocates
review slot and required reviewer capability. Publish one reviewed green PR and
author handoff; no merge. Hooks remain enabled; pre-push make test covers candidate.
- focused-test: complete default-version live functional suite.
- task-test-not-applicable: other architectures are unchanged; native Apple arm64
  checks make no cross-target verification claim.

## Failure and cleanup

Do not advance a red gate without current cause evidence or detect-curse diagnosis.
Stop on scope drift, claim loss or unavailable required lease/reviewer capability.
Never modify shared tags, prune others' allocations, or change VM resources.
On interruption, record current named container and stop only that allocation.
Baseline original session47322 owns its run; await it rather than duplicate it.
