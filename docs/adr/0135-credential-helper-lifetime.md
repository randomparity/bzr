# 0135. Own attached credential-helper descendants until lookup completes

## Status

Accepted for issue #1025 on 2026-12-03.

## Context

ADR 0085 permits wrapper-owned background services. A descendant holding helper stdout
can keep the credential lookup pending after the helper exits.

## Decision

On deadline or cancellation, terminate descendants in the helper's Unix process group
or Windows job. Keep the group or job identity valid until collection ends. A successful
lookup releases ownership so a wrapper can leave a service running. Interactive helpers
retain access to the caller's terminal.

Unix launch requires a waitable child. Before spawn, inspect SIGCHLD and refuse automatic
reaping (explicit SIG_IGN or SA_NOCLDWAIT). Embedders must preserve the child-reaping
policy and leave the helper's wait status to bzr throughout lookup and cleanup. bzr
preserves the host's signal disposition.

## Consequences

Services which need to survive lookup cancellation should have an independent supervisor.
The helper must close or redirect its descendants' copies of credential stdout to complete
successfully. The existing deadline still bounds collection.

## Considered & rejected

- Terminate the group after success. judgment: this breaks working password-manager wrappers.
- Put terminal helpers outside cleanup. judgment: a timeout during a prompt needs the same
  descendant lifetime guarantee as a noninteractive lookup.
