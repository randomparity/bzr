# Isolate functional shell phases

Issue #1049 applies ADR 0121 to the single-version test runner. Local and CI
tests run against Bash 3.2 or later. Each Bugzilla version retains its own
runner and its existing place in the all-versions output.

## Inputs and outputs

The parent supplies the same initial shell environment and helper functions
to each foreground subshell. The runner sets the group immediately before
sourcing the phase. A child receives the current cumulative pass, fail and
skip counts and the newline-framed seen-ID list. Phase 18c consults the total
failure count while it runs. Functional results render immediately. Comparison
runs keep their existing deferred result rendering.

| Producer | Data consumed by later phases |
| --- | --- |
| 00-build | Selected executable path, exported as BZR_BIN |
| 08-bugs | BUG1 through BUG4, including empty values after unsuccessful setup |
| 08e-bugs-restricted-access | RESTRICTED_BUG for link and dependency tests |
| 16-attachments | Attachment bytes in the shared run directory for 16b and 16c |
| 18c-skills-install | Installed skill tree at the known run-relative project path for 18d |

The server database and isolated XDG configuration remain shared intentionally.
Preserve the caller's HOME and original set/unset distinctions for runtime
commands. The harness clears BZR_CONFIG. Clear fixture IDs that the original
runner initialized even when nounset-safe expansion would tolerate omission.
This prevents caller-supplied IDs from selecting the wrong mutation target.
Child-local environment changes, traps, working directory and definitions end
with the child. Pre-existing temp-template repairs belong to #1149.

## Phase completion

Use a fixed sequence in a private scratch file beneath the existing run
directory. Write only a completed phase's common outputs and the outputs
authorized for that producer. Use Bash builtins to write NUL delimiters and
read with IFS empty and backslash processing disabled. Validate complete
records, canonical nonnegative counters and the absence of trailing bytes.
Include the case of a final unterminated suffix, where read reports EOF with a
nonempty residual value. A missing or invalid handoff stops the run before
the next phase. The next phase can run only after all fields were accepted.
Reset the scratch file before each phase to rule out earlier successful data.

A normal sourced return, including a deliberate skip via return 0, writes
the handoff. Recording a failure returns zero so callers can continue.
Guarded assertion failures may continue. An unguarded failed assertion
records the failure then exits under errexit, preserving the status. An
explicit nonzero phase exit also aborts. A completed suite uses the existing
summary and its pass/fail exit status. Keep the subshell outside shell
conditional lists that would disable strict-mode failure handling.

## Cleanup

Install child teardown before starting fixtures. The parent removes shared
capture files and temporary configuration and applies the existing container
retention policy on exit. The child tears down active TLS and Red Hat shape
proxies and the two 18b HTTP fixtures, including their port files. Guard each
cleanup operation so the original status and the remaining cleanup work
survive a teardown error. Keep normal-path stop checks where assertions
depend on the result. The nested retry fixture in 17c retains its own trap.
Clear the HTTP fixture PID and port-file slots before acquisition, including
the missing-Python path. Release and clear each slot on normal stop. Keep TLS
proxy ownership until its process is stopped and reaped. Use bounded escalation
for a slow or stopped helper on normal and early exits, including both HTTP
fixtures. Exercise a phase failure combined with a cleanup error. This concerns teardown only; listening sockets
and readiness remain owned by #1048.

A TERM to the parent alone is deferred while its foreground child runs.
On return, parent cleanup runs once and the runner exits 143 without a
subsequent phase. A phase that directly exits zero before publishing its
handoff is an incomplete phase and fails the run. The config-isolation
fixture currently shortcuts via exit zero; extend its synthetic phase list
so the real summary completes its check.

## Verification

Exercise the real ordered runner with synthetic phases on system Bash 3.2
and current Bash. Test inherited HTTP fixture sentinels on an early return and
a stopped TLS fixture during cleanup. Check shared data, parent and child state, cumulative
results, malformed/incomplete records, handling of early exits and cleanup
ordering including parent-only TERM. Retain the existing ID and runtime
environment fixtures. Compare ordered test results and summaries from real
Docker on all three supported Bugzilla versions before and after the change.
