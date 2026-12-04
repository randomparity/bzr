# ADR 0121: Isolate functional phases in foreground Bash subshells

## Status

Accepted

## Context

The single-version functional runner sources 43 ordered phase scripts. They use
one Bugzilla instance, configuration, installed skills tree and attachment
fixtures. They also share shell variables, functions, options, traps and the
current directory by accident. ADR 0029 assigns test identifiers to the runner.
ADR 0067 assigns container reclamation to the single-version run.

## Decision

Execute each phase by sourcing it in its own foreground Bash subshell. The
parent retains the ordered loop and its adjacent group assignment and source.
It owns run-wide capture files, configuration and final container cleanup.
A phase owns the temporary helper processes it starts. Phase teardown runs
before parent cleanup and preserves the phase's exit status. TERM delivered
only to the parent takes effect after its foreground phase unwinds. The runner
exits 143 before starting another phase.

Only the build phase can select the binary for later phases. The bug creation
phases supply four public fixture IDs and one restricted fixture ID. Each
completed phase also reports the cumulative assertion counters and test IDs.
The parent reads the fixed sequence of NUL-terminated values as data in
private scratch space. The harness keeps its existing physical fixture files
and server-side state for the duration of the run.

## Consequences

A phase can change directories, set variables and install functions without
affecting the next phase. Per-phase output storage is bounded by the existing
test inventory and fixture identifiers. New inter-phase shell dependencies
require an explicit producer and consumer. Running a separate Bash executable
would require reconstructing the existing helper environment. Replaying
shell declarations would turn fixture data into executable input.

A parent-only termination request can wait for a long-running foreground
phase. An external process-group signal reaches the participating processes.
The all-versions wrapper signals the individual jobs it started. Version-level concurrency and output order stay with the
existing all-versions runner.
