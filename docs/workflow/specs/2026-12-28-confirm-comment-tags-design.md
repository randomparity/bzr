# Confirm bug updates before looking up comments to tag

## Goal

For [#1585](https://github.com/randomparity/bzr/issues/1585), protect an
older visible comment when the requested comment may still be pending.
Follow [ADR 0290](../../adr/0290-confirm-comment-tags.md).

## Global Constraints

Rust 1.89.0, current-thread Tokio, existing dependencies. Preserve Linux,
macOS and Windows support and stock Bugzilla 5.0 and later. Keep the
published result shapes, dry runs, confirmation and collision checks.

## Success

1. Keep the decision in `update_one`, shared by single and batch updates
   from flags and JSON. Record the primary result first, preserving errors
   and ordered receipts. Leave untagged requests alone. On confirmation,
   including a null receipt, retain the existing lookup, tagging, and
   escaped failure warning.
2. For an unknown response with tags, skip the lookup and tag write.
   Warn with the bug ID. Tell callers to check history, identify the intended
   comment and inspect its tags before tagging. Do not repeat the update.
3. Report exit 11 and a `comment_tags` step with the reason in `failed`.
   Keep `action: updated` for compatibility. The ordered JSON and NDJSON
   `updates` record stays unknown with an explicit null receipt. Count the
   skip as one failure with zero successes for that item. Continue the batch
   under existing receipt error rules. Table output makes no assertion that
   the primary succeeded, failed or posted a comment.
4. Cover single and mixed HTTP 202 fixtures with an older comment, request
   counts and file receipts. Confirm the older comment remains unchanged
   through the functional proxy. Explain recovery in help, docs and skills.

## Failure model

- Actors and deployments
  - Operators and scripts using authenticated Bugzilla writes on the platforms above.
- Invariants and assets
  - Preserve comment ownership, primary diagnostics and evidence without replay.
- Accepted failure classes
  - Another writer can still win the confirmed lookup race. #1585 retains
    the existing confirmed path because Bug.update supplies no comment ID.
- Covered elsewhere
  - ADRs 0285 and 0286 govern decoding and file errors. #1501 owns
    collision evidence and #1508 owns undo.

## Threat model

- Boundaries. No new or widened production boundary. A server response
  controls whether an authenticated client issues follow-up requests.
- Actors. Another poster can affect recency. Trust existing confirmation
  classification, never comment text or position as evidence of acceptance.
- Controls. Gate both requests on confirmation. Keep escaping server errors.
  Use the existing loopback proxy and disposable fixture credentials for tests.
- Outside this change. A dishonest confirmation and competing confirmed
  writes remain subject to the existing recency limitation.
