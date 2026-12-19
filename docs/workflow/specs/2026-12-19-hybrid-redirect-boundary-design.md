# Hybrid fallback redirect investigation

## Problem and authority

Issue #1390 records one anonymous Hybrid sort failure on an older Bugzilla 5.0
CGI image: a fixture emitted 307 but no redirected XML-RPC request was logged.
An authenticated case completed despite a similar Apache read error. A newer
mod_perl run passed with the same binary, which does not establish historical cause.
The frozen charter in issue comment 7869060388 and decisions D65 and D124 authorize
this investigation; D124: “Approve the #1390 investigation design”.

## Scope and ownership

Compare retained CGI and current mod_perl images with one exact release binary,
one server at a time, existing authenticated and anonymous actors, unchanged
sort results, same-origin redirects and zero retries. The fixture owns REST-empty
fallback emulation; the phase owns actors and assertions. No ownership migration,
new interface, transport redesign, retries or weaker assertions are proposed.
The surface is the functional fixture, paging phase, bz50 image, documentation,
and any directly evidenced Hybrid request-boundary correction.
Excluded: lifecycle/runtime paragraph (#1387), attachment diagnostics (#1388),
timing (#1366), sort semantics (#1017/PR #1237), command validation (#1371).
No issue criterion is narrowed. Optional ADR0224 remains unused unless warranted.

## Controlled comparison

Record immutable binary SHA-256, source commit and image IDs before execution.
Use retained images without rebuilding or retagging them. Verify the actual Apache
handler/configuration in each container; image age or tag alone proves no handler.
Run each case with the same binary and fixture bytes, preserving arguments and
exact sort assertions for both actors. Exercise the existing same-origin path.
Collect only method, path without query, status and request/response boundaries.
Do not print or persist request bodies, credentials, auth headers or raw query logs.
Retain single-server ownership and exact-name teardown before switching images.

## Evidence and decision

A reproducible failure requires current observed boundary evidence before a fix.
Inspect fixture request-input consumption and CGI response completion as hypotheses,
without treating an Apache read error alone as proof. Add a discriminating regression
and the smallest correction at the demonstrated owner if cause is established.
If observations do not reproduce the failure, document commands, immutable inputs,
outcomes and uncertainty, plus safe rebuild guidance. A passing control cannot prove
history obsolete or identify a cause. Any broader transport decision checkpoints.

## Failure model

Accepted: malformed/incomplete CGI input, premature response close, absent redirected
request, actor-dependent behavior and stale image configuration in these local images.
Containment: no sensitive diagnostics, no retry masking, no shared image mutation,
one named server and exact teardown. Unavailable historical image or unobserved failure
reduces the supported conclusion; document the gap rather than extrapolate.
Out of scope: production network failures and arbitrary third-party servers.

## Success and validation

The evidence distinguishes observed outcomes from inferred historical explanations.
Both actors retain exact sort and fallback assertions, same-origin and retry=0.
Any fix has a focused regression proven to fail when the behavior is broken and pass
when restored. Run relevant shell/fixture checks, make check-commit, make lint,
and a real default-version full functional run before PR publication.
Independent design review, scope audit, branch review and applicable defensive security
review cover the final artifacts and candidate. Documentation-only evidence still
requires functional verification when the harness changes; inert notes need no invented test.
