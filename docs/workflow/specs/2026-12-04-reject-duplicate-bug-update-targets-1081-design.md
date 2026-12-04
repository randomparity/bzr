# Reject duplicate bug update targets

[Issue #1081](https://github.com/randomparity/bzr/issues/1081) requires
`bzr bug update` to reject repeated bug IDs before any update or dry-run
preview. The [parent issue](https://github.com/randomparity/bzr/issues/1023)
specifies exit 7, with an input validation error that names the duplicate.

## Target validation

Positional IDs and JSON IDs both parse to `u64`. Validate the numeric
values so that positional spellings such as `42` and `042` identify the
same target. One local check detects the first repeated ID in input order
using a set of IDs already seen. Report the error on the `ids` field with
the duplicate as the offending value and ask the caller to list each bug
once.

Check positional IDs during argument validation. This covers plain
positional updates and JSON objects using positional targets. For JSON
arrays, check the decoded entry IDs after the existing array-shape checks
and before constructing per-item payloads. File and stdin JSON share this
path. Existing validation still requires an ID on every array element.
A JSON object selecting its own ID names one bug. Mixed positional and
JSON selectors continue to use the existing conflict rules.

Valid target order, per-target payloads, and batch result shapes stay as
before. Concurrent write and timestamp semantics belong to #1082. Flag
requestee parsing belongs to #1084.

## Failure model

A repeated ID anywhere in a valid input shape aborts the invocation locally
before confirmation, preview output, network access, or partial writes.
The check takes one pass and keeps one set entry per distinct ID observed.
Malformed JSON and invalid selector combinations remain input errors.
The check compares bug IDs for the one server selected by the invocation.

## Verification

Run dispatch-level regression tests for positional IDs, a JSON object
using positional IDs, and an array with a non-adjacent duplicate. Exercise
both execution and dry-run modes and assert exit 7, the offending ID, no
stdout or confirmation, and zero mock requests. The Docker-backed batch
phase checks numeric positional spellings, duplicate JSON array input from
stdin, and a credentialless preview. Existing successful batch and
single-target cases verify the normal update behavior.
