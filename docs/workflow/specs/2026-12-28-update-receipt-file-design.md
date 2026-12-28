# Incremental bug update receipts

## Goal

[#1539](https://github.com/randomparity/bzr/issues/1539) and operator option 1A
extend the existing write path with [ADR 0286](../../adr/0286-incremental-update-receipts.md).
A user can save evidence before a later failure ends a run. No managed history.

## Flow and success

1. Accept `--receipt-file PATH` on bug update (flags, JSON object or array),
   resolve, close, reopen and dup. Reject a literal dash. The path is a CLI
   option only. Dry runs, cancellations and failed preflights leave files alone.
2. After checks and confirmation, validate the connected client's base against
   the login guard and reject empty bases, queries and fragments. Keep spelling, port and
   installation path, dropping trailing slashes as in endpoint_key. Create a
   new file exclusively, Unix mode 0600 subject to umask, Windows inherited ACL.
   Flush a UTF-8 JSON line with version 1, server and unique ids in input order.
   Stop before mutation if this fails. A partial file can remain.
3. Shared update execution flushes one newline-terminated ADR 0285 record
   per returned attempt before comment tagging or the next write. Serialize
   UpdateRecord directly, including null receipts and verbatim server strings.
   Use the same error classification on a single failure as on a batch failure.
   No changes to attachment writes, response decoding or existing output shapes.
4. On a record error warn with the affected ID and against replay. Finish
   the current tag handling and emit normal results for attempted bugs at
   the end. Stop before later bugs. Keep server errors and exit 11 partial
   failures primary, otherwise return I/O exit 6. No batch completion event
   on error. A refusal without a file error still allows later attempts.
5. Publish `bug-update-receipt-header` alongside `bug-update-record`. Consumers
   check version, identity, line endings and exact ordered correspondence.
   No claim of completeness for missing, invalid or extra rows. Even a
   complete file records updates only, independent of tag success.

## Failure model

- Actors and deployments
  - Local CLI operators, scripts and agents on Linux, macOS and Windows.
  - Stock Bugzilla 5.0 and later with existing connection and auth modes.
- Invariants and assets
  - No overwrite, no credential-bearing server identity, no duplicate update.
  - Preserve earlier flushed records through process termination or write errors.
  - Keep the server's report distinct from a subsequent local or tagging failure.
- Accepted failure classes
  - Interruption between mutation and recording leaves one write in doubt.
    There is no shared transaction. A torn last line is unusable.
  - Flush covers process interruption. Power loss, delayed storage faults and
    untrusted storage can destroy evidence and need independent backups.
- Covered elsewhere
  - ADR 0285 owns decoding and classifications. #1508 owns file consumption.
  - #1501 owns collision detail. #1524 owns live reconciliation.

## Threat model

- Added boundary. The operator supplies a path and trusts its directory.
  Create exclusively, reject dash and apply permissions at creation. Do not
  follow an existing leaf symlink. Keep raw paths out of error messages.
- Widened boundary. A configured or inline endpoint becomes persistent.
  Validate through the shared URL policy, with no URL in rejection messages.
  Include no auth configuration, input payload or error strings in the file.
- Actors and controls. The server controls response strings. Keep existing
  response limits, use JSON encoding to preserve embedded newlines, and
  retain existing terminal escaping. A private directory protects receipt
  contents from other users. Treat files as sensitive and untrusted input.
- Outside scope. No protection against a hostile parent directory, subsequent
  tampering, secrets included in field values or arbitrary secrets deliberately
  placed in installation paths. The writer must preserve supplied field values.

## Validation

Exercise actual commands against isolated mock servers, including cancellation
during a later request and interruption during tagging. Inject stream errors.
Check schema rejection, refusal before write, file permissions, JSON parity,
dry runs and mixed outcomes. Compare a real container batch to its file and
check a credentialless preview. Document incomplete evidence and recovery in
the CLI reference and four bundled skills. These are instructions for an
existing CLI and introduce no new model invocation or automated tool loop.
