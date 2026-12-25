# ADR 0263: Preview of a bundled skill installation

## Status

Accepted (2026-12-24), under the approved #1465 scope. Follows the offline rule of ADR 0261;
the operator chose a schema of its own.

## Context

`skills install` writes to up to two directories. It checks every destination and skill first,
and one refusal stops the whole install before any skill is written. Three later steps can also
stop it, and each needs a write or a lock to complete: creating the destination, taking the
install lock, and making a private staging directory.

## Decision

- The preview runs the install's own scope resolution and read-only checks. It never creates,
  locks or probes by writing.
- It reports one action per destination (`create`, `use`, `refuse`) and per skill (`create`,
  `replace`, `refuse`), with the install's own message as the reason for a refusal. A
  top-level `refused` says that the install would write no skill, also where the other rows
  say `create` or `replace`.
- What needs a write or a lock is listed under `unverified`, never guessed:

  | `check` | Listed when |
  |---|---|
  | `write-access` | always, for a destination that is not refused |
  | `lock` | an install lock with a valid layout exists: it may be held, stale, or have an unusable PID file |
  | `staging-permissions` | always on Linux, where only a created staging directory shows its owner and mode; elsewhere when the destination does not exist yet |

- A lock whose layout the install refuses whatever its state (a link, an extra entry, a missing
  or oversized PID file) is a refusal of that destination.
- **Exit code.** A preview with a refusal prints the full report on stdout, then fails with the
  first of the install's errors that it can establish (exit 10, or 6 for an I/O error). An
  `unverified` lock can make the install stop earlier with a different error. A preview without a refusal exits 0, also when `unverified` lists a lock.
- The result has its own schema, `skills-install-preview`, with `action` `dry-run`.

## Consequences

- `bzr skills install … --dry-run && bzr skills install …` does not reach an install that is
  known to fail. Scripts must read stdout also on exit 10, as with batch results (ADR 0014).
- Exit 0 is not a promise: an `unverified` item, or a change after the preview, can still stop
  the install.
- `replace` does not say whether the managed copy was edited. The install discards local edits
  in a managed copy; `skills list` shows which copies differ.
- New install checks must be placed in the shared functions, or the preview misses them.

## Considered & rejected

- **Exit 0 with refusals only in the report.** judgment: other previews fail when the client
  can already tell that the command fails (ADR 0261), and a script would have to parse the
  report to learn it.
- **A dedicated exit code for "would refuse".** judgment: a new public code for a condition the
  install already reports as 10 or 6.
- **Stop at the first refusal, as the install does.** judgment: the issue asks for the planned
  action of each destination and skill.
- **Try the lock and release it, to tell held from stale.** judgment: that takes the lock, and
  an install starting at that moment would be refused as "locked by a live bzr process".
- **Test write access with `access(2)`.** judgment: it cannot answer for the parents still to
  be created, for ACL inheritance or for a private staging directory, so the item would remain.
- **Extend `dry-run-result`.** judgment: its `ids` and `changes` have no place for actions per
  destination; the operator decided on a separate schema.
