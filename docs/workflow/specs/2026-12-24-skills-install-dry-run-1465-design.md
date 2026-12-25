# Preview of `skills install` (#1465)

Decision record: [ADR 0263](../../adr/0263-skills-install-preview.md). It fixes the actions, the
`unverified` checks and the exit code.

## Behavior

`bzr skills install --agent <AGENT> (--global | --project <PATH>) --dry-run` prints one object:

```json
{"resource": "skills", "action": "dry-run", "agent": "codex", "scope": "project",
 "project": "/work/p", "refused": true,
 "destinations": [{
   "layout": "agents", "path": "/work/p/.agents/skills", "action": "use", "reason": null,
   "skills": [
     {"name": "bzr-file-bug", "action": "replace", "reason": null},
     {"name": "bzr-reference", "action": "refuse", "reason": "Data integrity error: refusing foreign skill target …"}],
   "unverified": [{"check": "write-access", "detail": "…"}]}]}
```

`--json` wraps it in the envelope, NDJSON prints it bare. The table has the columns Skill,
Destination, Action and Reason, followed by one line per destination to create, one line per
`unverified` item, and, with a refusal, `The install would stop without installing any skill.`

| State | Preview | Exit |
|---|---|---|
| Destination or a parent missing | destination `create`, skills `create` | 0 |
| Skill directory absent | `create` | 0 |
| Managed copy, edited or not | `replace` | 0 |
| Foreign directory, file or link at the target | skill `refuse` | 10 |
| Managed copy that reaches another mount, or whose mounts cannot be read | skill `refuse` | 10 |
| A component below the root is a link or not a directory | destination and its skills `refuse` | 10 |
| Lock with a valid layout, held or stale | `unverified` item `lock` | 0 |
| Lock the install refuses whatever its state | destination and its skills `refuse` | 10, or 6 if unreadable |
| Existing destination on a filesystem without persistent ACLs (Windows) | destination and its skills `refuse` | 6 |
| Shared permissions of an existing destination (macOS) | the install's warning on stderr | 0 |
| Unreadable component or sentinel | `refuse` | 6 |
| No scope, missing project, unusable home | the install's error, no report | 7 |

A skill that has its own reason keeps it when its destination is refused. A linked home or
project resolves as in the install. With several refusals the error is the one the install
would meet first: targets of all destinations, then ACL support, then locks. The error message
is the install's, followed by `; dry run: nothing was written`. A refusal in one place does not
hide another: the permission and lock checks run for every existing destination that is not
already refused.

The missing-scope guidance is unchanged, except that its examples keep `--dry-run`, so a copied
example does not install. `skills list --dry-run` still exits 7.

## Components

- `src/skills/installer.rs` stays the only owner of the checks. `preflight_target` (target plus
  mount) and `inspect_existing_lock` (the metadata half of `recover_or_refuse_existing_lock`)
  are split out of their callers; `validate_components`, `destinations_for`, the macOS probe and
  the Windows ACL check are used as they are. `preview` calls them, collects refusals and
  returns the report, the warnings and the first error.
- `src/commands/skills.rs`: the resolution code is shared; the handler branches on
  `ctx.dry_run()` when the `InstallRequest` is complete.
- `src/output/resources/skills.rs`: the report types and the writer.
- `src/commands/runtime/invocation/capabilities.rs`: a list of local commands instead of one;
  `src/lib.rs` maps only `skills install` to it.
- `schemas/skills-install-preview.json`; `SCHEMA_VERSION` 4.0.15 wherever 4.0.14 is pinned.
- CLI guide, `--help`, `bzr-dry-run-confirm`, `bzr-reference`, phase 18c.

## Failure model

1. **Actors and deployments** — an operator, script or agent running `bzr` on Linux, macOS or
   Windows, with or without a Bugzilla configuration.
2. **Invariants at stake** — the preview changes no content, name, permission or modification
   time below the root and takes no lock; it never reports `create` or `replace` for a target
   that the install's checks refuse in the same state; the real install's output, errors and
   order of checks do not change.
3. **Accepted failure classes**
   - The state changes after or during the preview, including an install that is running. The
     install checks again; a preview is one observation.
   - Read access times may change: reading a sentinel is a read.
   - Failures only a write can show; `write-access` says so on each report.
   - A valid lock layout with a malformed or unreadable PID file previews as `unverified`: the
     file is opened only to take the lock. The item's text names this case.
4. **Covered elsewhere** — standalone installers have their own `--dry-run`; content drift:
   `skills list`; renaming the real install's action: #1382.

Trust boundary: the checks read names and files that another local user may have placed. No new
read is added, sentinel reads stay bounded, and table text is escaped by the existing writer.

## Success

1. For each state in the table that the platform can produce, the preview gives the row's
   action and exit code. Where the report lists no `lock` item, a real install on the same tree
   returns the same error text without the dry-run suffix, or installs the same skills.
2. A snapshot of names, bytes, modes and modification times below the root is identical before
   and after each of those previews.
3. The three output formats carry the same report, and it conforms to the new schema.
4. The preview works with a malformed configuration, no credentials and no server.
5. `--help` and the refusal message list `skills install`; `skills list --dry-run` exits 7.
