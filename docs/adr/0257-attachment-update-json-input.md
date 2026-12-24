# ADR 0257: Attachment update JSON names its target once

## Status

Accepted (2026-12-24), under the approved #1378 scope.

## Context

`attachment update` gets a one-object `--from-json`. The commands that already have one treat a
target given twice in two ways: `bug`, `product`, `user` and `group update` refuse it, while
`component update` accepts equal values (ADR 0241). An attachment ID is a bare number, so
nothing in a request shows that it names the wrong attachment.

## Decision

- The attachment ID comes from the command line or from the JSON `id`. Giving both is an input
  error (exit 7), also when they are equal. Giving neither with `--from-json` is one too.
- The JSON keys are `id` and the request-body names of the Bugzilla call: `summary`,
  `file_name`, `content_type`, `is_obsolete`, `is_patch`, `is_private` and `flags`. `flags` is a
  list of strings in the `--flag` syntax, as in `bug update`.
- A command-line option replaces its JSON key. `--flag` replaces the whole `flags` list.
- An omitted value is left unchanged, and so is null for each key except `flags`, which must be a
  list, as in `bug update`. `false` is sent. An update that changes nothing after merging is
  refused (exit 7).

## Consequences

- The published `attachment-update-input` schema is additive: `SCHEMA_VERSION` moves to 4.0.14,
  as it did when `component-update-input` was published (ADR 0007).
- A stored payload that has an `id` cannot be reused for another attachment without editing it.
- The preview's `changes` object is a valid payload except for `flags`, which it shows parsed.

## Considered & rejected

- **Accept an ID given twice when the values agree (ADR 0241).** judgment: the operator chose the
  stricter rule, which four of the five sibling commands already follow.
- **Let the command-line ID override the JSON `id`.** judgment: a payload written for one
  attachment could silently change another.
- **Option-style keys (`obsolete`, `private`).** judgment: the read output, the request body and
  the preview all use the `is_` names.
- **Append `--flag` values to the JSON list.** judgment: `bug update` replaces the list, and with
  appending no option could drop a flag from the payload.
