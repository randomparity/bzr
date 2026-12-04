# 0122: Scope quiet output to command writers and child stdout

## Status

Accepted (2026-12-03).

## Context

Quiet mode replaced the process stdout descriptor on Unix and the standard
handle on Windows. The Windows implementation leaked the replacement handle.
Editors inherited that stream, and browser launching consulted its terminal state.

## Decision

Select quiet output explicitly through the binary's command writers. Route
ordinary writes to a sink, editor stdout to the platform null device, and
skip browser launches for those writers. Preserve the original terminal for
format selection and the existing output policy for library callers.

## Consequences

Editors keep the caller's stdin and stderr. Future commands that inherit stdout
or open a UI based on stdout must consult the invocation's writer policy.

## Considered & rejected

- A sink alone would expose editor output and launch a browser on quiet terminals.
- Applying the CLI flag inside library dispatch would alter existing embedders.
