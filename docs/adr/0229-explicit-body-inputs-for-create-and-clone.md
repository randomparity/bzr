# ADR 0229: Explicit body inputs for create and clone

## Status

Accepted — 2026-12-21, issue #1374, operator decisions D171 through D174.

## Context

Follow-up comments need file/stdin symmetry and a private flag. Clone needs a
file description override. Existing literal dash values must remain compatible.

## Decision

Create `--with-comment-file -` and clone `--description-file -` read stdin.
Create `--with-comment -` and clone `--description -` stay literal. Existing
create `--description -` keeps reading stdin. Explicit empty clone descriptions
override; omitted descriptions inherit source comment #0.

Create validates its explicit stdin consumers before reading. Its implicit
non-TTY description counts only in flag mode, without a description source and
without `--no-input`; conflicting consumers fail with an explicit-source remedy.
`--with-comment-private` requires one comment source and forwards privacy through
the existing compound write and recovery path. Dry runs expose private intent.
The preview-only key `comment_private` is reserved when a follow-up exists: reject
the same arbitrary bug-field key before preview or writes. Private previews add
`comment_private: true`; public preview shape stays unchanged. Schema version
4.0.6 records the additive contract under ADR 0007 (D173).
JSON create resolves a CLI description once and applies it uniformly to the batch
(D174), including stdin and ordinary file overrides.

## Consequences

Callers piping a follow-up comment must supply the description separately.
A dash does not mean stdin uniformly across historically literal flags.
Privacy remains enforced by Bugzilla, with failure reported through existing
partial-failure handling when creation already succeeded.

## Considered & rejected

- **Interpret each inline dash as stdin.** verified: operator D171 explicitly
  selected literal clone descriptions; D172 preserved literal follow-up comments.
- **Read stdin in input order.** judgment: an input can consume the bytes intended
  for another body; rejecting competing consumers gives the caller a remedy.
- **Let arbitrary fields supply privacy metadata.** judgment: the preview must
  distinguish the comment's actual privacy from unrelated bug fields.
- **Leave the commands unchanged.** verified: issue #1374 requires stdin/file
  sources and private follow-up comments.
