# Flag requestee validation

[Issue #1084](https://github.com/randomparity/bzr/issues/1084) and its
[parent #1024](https://github.com/randomparity/bzr/issues/1024) require the CLI
to validate the flag status and optional requestee together.

## CLI behavior

A flag with status `?` may omit the requestee or supply a nonblank requestee in
parentheses. A flag with status `+`, `-`, or `X` must omit the requestee.
Providing a requestee with one of those statuses is an input error (exit 7).
An explicit empty or whitespace-only requestee on a request is also an input
error. The error identifies the offending flag and how to correct it.

## Rejection diagnostics

Both requestee rejections use the existing structured input attribution with
field `flags`, for `--flag` and for the `flags` key of structured input. The
rejected value is the flag name with terminal controls escaped (ADR 0070), its
status, and `([REDACTED])` in place of the requestee. A name containing `(`
may carry requestee text from an earlier group, so the name is also redacted
from its first `(`. The human message quotes that value, so it never echoes
requestee text and a newline or escape sequence in the input cannot add a
physical line or reach the terminal. This changes no error schema or renderer.
The existing malformed-syntax errors keep their text.

Keep the existing interpretation of flag names and status delimiters. Preserve
the supplied requestee value after checking it for blankness so Bugzilla still
interprets nonblank user identifiers. The public Rust payload types and server
protocols keep their existing semantics.

## Ownership

The shared CLI flag parser owns this check. Bug create (including JSON and
template input), bug update (including JSON input), bug clone, attachment
upload and update, and template save and update already call it. Run the check
before returning a parsed flag to those callers. CLI help wording is tracked
in #1086. The template fields' emptiness check was handled in #1097.

## Failure model

At the flag parsing step in the CLI entry points listed above, reject a
malformed requestee in the effective flags after existing overrides and clears.
The input error precedes any bug, attachment, or template write. Malformed
flag syntax continues to use the existing parser errors.
A syntactically valid request can still fail server-side authorization, flag
availability, or requestee lookup. Validation rejects blank values and the
wrong status without introducing a user-identifier grammar.

## Verification

Run parser regressions for all three unsupported statuses, explicit empty and
whitespace-only requests, and requests with and without a requestee. Keep the
existing tests for flag names, status characters, and malformed syntax.
Exercise the CLI consumers in the functional harness. Check that invalid
flags in previously saved templates fail when applied and that a mixed-validity
JSON batch exits before executing its first operation. Verify requests with and
without a requestee by reading the bugs back from Bugzilla. Check template
validation without credentials. Assert the redacted `field` and `value` in JSON
and NDJSON errors, a single escaped table line for a name with a newline and an
escape sequence, and the same redaction for structured JSON input.
