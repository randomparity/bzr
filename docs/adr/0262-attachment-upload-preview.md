# ADR 0262: Shape of the attachment upload preview

## Status

Accepted (2026-12-24), under the approved #1464 scope. Applies ADR 0261 to attachments.

## Context

ADR 0261 makes previews offline and keeps `ids` for existing records of the kind named by
`resource`. An `attachment update` preview fits as it stands: the attachment ID in `ids`, the
request body in `changes`. An upload does not. Its request body holds the whole file, it is sent
once per bug, and `--comment-private` is a second request.

## Decision

- An upload preview is one object. `ids` is empty; `changes` holds:

  | Key | Present | Value |
  |---|---|---|
  | `bug_ids` | always | every target, in command order, also for one bug |
  | `file_name`, `summary`, `content_type` | always | the values the upload would send |
  | `size` | always | file size in bytes; replaces the request's `data` |
  | `is_private`, `is_patch` | always | booleans |
  | `flags` | when given | the parsed flags |
  | `comment`, `comment_private` | when a comment is given | its text, and whether it would be made private |

- The file is opened, so a missing or unreadable file fails as in the upload. The size of a
  regular file comes from its metadata. Any other source, and a file that reports size 0, is
  read and counted without being kept.
- A preview needs no `--yes`, whatever the number of bugs.

## Consequences

- `schemas/dry-run-result.json` already accepts both objects, so `SCHEMA_VERSION` stays.
- `changes` of an upload is a summary, not a request body.
- The key names match the attachment and comment keys of a compound `bug create` preview.
- A preview of a pipe consumes it, and a preview does not detect a read error in the middle of
  a regular file.
- A kernel pseudo-file that reports a false, non-zero size (sysfs reports 4096) previews with
  that size.

## Considered & rejected

- **Bug IDs in `ids`.** judgment: with `resource: attachment`, a consumer cannot tell them from
  the attachment ID that `attachment update` puts there (ADR 0261).
- **One preview per bug.** judgment: the targets differ only in the bug ID, and two objects
  would break the one-object `dry-run-result` contract.
- **`bug_id` for one bug and `bug_ids` for several.** judgment: consumers would need two paths
  for one fact.
- **Report metadata size for every source.** verified: `stat -c %s /proc/self/status` prints 0
  and `wc -c </proc/self/status` prints more than 1,000 (Linux 7.2.9), so the size would be wrong.
- **Refuse sources that are not regular files.** judgment: the preview would reject input the
  real command accepts.
