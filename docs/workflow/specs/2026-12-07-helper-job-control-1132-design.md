# Credential helper job control (#1132) — design

Decision record: [ADR 0146](../../adr/0146-credential-helper-job-control.md).

## Problem

A command-backed credential helper runs in its own Unix process group and owns the terminal
foreground while it prompts (#1025). Ctrl-Z stops only that group; bzr keeps waiting until its
30-second deadline, the shell sees no stopped job, and `fg` cannot resume the lookup.

## Contract

Applies on Unix when bzr's process group owned the terminal foreground at helper launch
(`Terminal::capture` returned a terminal). Other lookups and Windows are unchanged.

- **Suspend.** When the helper's group leader stops, bzr returns the foreground to its own
  group if the helper group owns it, then sends its own group SIGTTIN or SIGTTOU when the
  helper stopped with that signal, otherwise SIGTSTP. The shell reports a stopped job.
- **Resume.** When bzr continues and its group owns the foreground, it gives the foreground
  to the helper group, then sends the helper group SIGCONT. Continued without the foreground
  (`bg`), it only sends SIGCONT; a helper that reads the terminal then stops with SIGTTIN and
  the job stops again with SIGTTIN.
- **Deadline.** The interval bzr spends stopped is excluded from the 30-second deadline.
- **Failure.** An error while coordinating terminates the helper group (as the timeout path
  does) and fails the lookup with "follow helper suspension: <error>" (config error, exit 3).
- **Unchanged.** Prompting, foreground restoration when collection ends, timeout and
  cancellation cleanup of attached descendants, service survival on success, socket
  standard streams (#1203), and Windows job behavior.

## Components

- `lifecycle/unix.rs` — `Containment::follow_stop(&self) -> io::Result<Duration>`: consumes a
  pending stop report of the group leader with `waitid(P_PID, WSTOPPED | WNOHANG)` (no
  `WEXITED`, no `WNOWAIT`, so exit status stays unreaped), performs Suspend/Resume and returns
  the measured stopped interval; returns zero without a captured terminal or pending stop.
  `job_stop_signal(Option<i32>) -> Signal` maps the helper's stop signal.
- `lifecycle/mod.rs` — `RunningChild::follow_stop(&self)`; Windows returns zero.
- `command.rs::collect` — calls `follow_stop` at the top of each poll, accumulates the result,
  and compares `start.elapsed() - suspended` with the timeout; on error it calls
  `finish(true)` and returns the failure message.
- `docs/bzr-cli.md` "Command-backed keys" — replaces the documented limitation with the contract.

## Failure model

1. **Actors and deployments** — a local operator running bzr from an interactive job-control
   shell (bash, zsh) on macOS or Linux; scripts and CI without a controlling terminal.
2. **Invariants and assets at stake** — the invoking shell regains the terminal after Ctrl-Z
   and on exit; no stopped helper or descendant outlives the lookup's cleanup; the published
   30-second deadline semantics in `docs/bzr-cli.md`.
3. **Accepted failure classes**
   - bzr launched without the foreground (background job, no terminal): a stopped helper
     stays stopped until the deadline, as on `main`; no Ctrl-Z reaches it there.
   - A stop of a helper descendant whose group leader keeps running is not observed; the
     group leader is the process bzr can wait on.
   - An orphaned job (the kernel discards SIGTSTP): bzr immediately resumes the helper, so the
     suspend character has no lasting effect — the same as for any command in such a job.
   - Abrupt termination of bzr while stopped: outside #1025's cleanup guarantee; the kernel
     sends SIGHUP and SIGCONT to the orphaned stopped helper group.
4. **Covered elsewhere** — detached-service survival, ordinary cleanup and Windows containment:
   #1025 (contract preserved); #1186 follow-on work: #1186.

## Validation

- `focused-test` — suspend/resume/deadline/foreground: `src/credentials/command_tests.rs`
  `credential_command_suspension_follows_the_invoking_job` runs a real PTY session (driver,
  session-leader shell role, job role calling `run` with a 1 s deadline). Asserts the job stops
  with SIGTSTP owning the foreground, the shell takes the terminal, a 2 s suspension does not
  time out, `fg` lets the helper read the typed key, and the job owns the foreground after
  exit. Red with coordination disabled: "job did not stop". Green:
  `make test-one T=credential_command_suspension_follows_the_invoking_job < /dev/null`.
- `focused-test` — real binary: functional phase `credential-command-terminal` mode `suspend`
  (`tests/functional/fixtures/credential-helper-terminal.py`) acting as the shell: Ctrl-Z stops
  the job with SIGTSTP, `bg` stops it again with SIGTTIN, a 31 s suspension then `fg` succeeds
  (`whoami` exit 0) and the job owns the foreground at exit. Red on `main`: bzr times out.
  Green: `make functional-test`.
- `task-test-not-applicable` — coordination-failure branch in `collect`: no portable fault
  injection makes `tcgetpgrp`, `tcsetpgrp` or `kill` fail on a live terminal mid-lookup without
  a new seam; the branch reuses the timeout path's `finish(true)`, whose descendant cleanup is
  covered by `credential_command_deadline_terminates_attached_descendants_after_direct_exit`.
- `task-test-not-applicable` — `docs/bzr-cli.md` prose: no executable consumer validates it.
