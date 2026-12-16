# 0174. Require group exit evidence before accepting macOS EPERM

## Status

Accepted for #1277.

## Context

ADR 0135 keeps the helper waitable while bzr owns its group. Darwin may deny
signals even when that group contains only an exited, unreaped child.

## Decision

On macOS alone, accept EPERM for resume or termination when a complete group
observation confirms only exited members, including the helper. Preserve EPERM
when observation fails or group membership changes during inspection.

## Consequences

A live descendant still requires cleanup. An inconclusive observation may
report a cleanup or resume error even when the last process has just exited.

## Considered & rejected

- Keep returning EPERM. verified: on macOS 27.2.1 arm64, after launching
  `/bin/sh -c 'exit 0'` in its own group and waiting with WEXITED | WNOWAIT,
  `killpg(pid, SIGCONT)` and `killpg(pid, SIGKILL)` both returned EPERM.
- Accept EPERM based on leader exit. verified: replacing the command with
  `sleep 5 & exit 0` left a live member in the same group after the same wait.
- Check with signal zero. verified: `killpg(pid, 0)` returned EPERM in the
  first experiment, leaving the permission question unresolved.
