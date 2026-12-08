# Credential helper job control (#1132) — implementation plan

Goal: make Ctrl-Z at an interactive credential-helper prompt suspend and resume the whole bzr
command under the invoking shell's job control, with bzr's own suspension excluded from the deadline.

Architecture: `Containment::follow_stop` (Unix lifecycle) consumes a pending stop report of the
helper group leader, returns the terminal to bzr's group, stops bzr's own process group, and on
continuation re-hands the terminal and continues the helper. `collect` polls it each iteration and
subtracts the returned interval from elapsed time. Spec:
`docs/workflow/specs/2026-12-07-helper-job-control-1132-design.md`; decision: ADR 0146.

Tech stack: Rust 1.89 (MSRV, `rust-toolchain.toml`), `rustix =1.1.6` (`fs`, `process`,
`termios`), `libc =0.2.183`, tokio current-thread runtime; Python 3 functional fixture.

Expected implementation size: 320–360 changed lines (M) — the file map below: about 60
production lines, 210 PTY integration-test lines, 70 functional-fixture lines, 10 doc lines.

## Global Constraints

- No new dependency; no thread fan-out in `src/` (`make check-no-spawn`); `follow_stop` runs on
  the main thread (Linux applies a self-directed group stop synchronously only there).
- Unit tests live in sibling `*_tests.rs` files; never run bare `cargo test`; run every
  `make test*` with `< /dev/null`.
- Windows behavior unchanged; `RunningChild::follow_stop` returns `Duration::ZERO` there.
- Keep #1025 lifecycle tests and #1203 socket-stream tests green.
- Clippy pedantic with `-D warnings`; 100-character lines; tests print through `writeln!`.

## File map

| File | Change | Owns after change |
| --- | --- | --- |
| `src/credentials/command/lifecycle/unix.rs` | modify | stop detection, terminal hand-back, job stop/continue |
| `src/credentials/command/lifecycle/mod.rs` | modify | platform-neutral `RunningChild::follow_stop` |
| `src/credentials/command.rs` | modify | deadline excludes the suspended interval; failure terminates the group |
| `tests/credential_command.rs` | modify | real-PTY job-control integration test (`mod job_control`) |
| `tests/functional/fixtures/credential-helper-terminal.py` | modify | `suspend` mode acts as a job-control shell |
| `tests/functional/phases/02-server-auth.sh` | modify | `prompt-key` helper mode; suspend wiring |
| `docs/bzr-cli.md` | modify | documented contract |

No ownership transition: a clean extension of the #1025 lifecycle owner.

## Task 1 — Coordinate helper stops with the invoking job

Files: `src/credentials/command/lifecycle/{unix.rs,mod.rs}`, `src/credentials/command.rs`,
test `tests/credential_command.rs`.

Interfaces: produces `Containment::follow_stop(&self) -> io::Result<Duration>` and
`job_stop_signal(Option<i32>) -> Signal` (unix.rs), `RunningChild::follow_stop(&self) ->
io::Result<Duration>` (mod.rs). Consumes existing `transfer_foreground(&File, Pid)`,
`Terminal { file, original }`, `Containment { group, terminal }`, `RunningChild::finish(bool)`,
test helpers `Fixture { root, standard, .. }` and `authenticated_server()` (key
`synthetic-key-950`), and rustix 1.1.6 `process::{waitid, WaitIdOptions::STOPPED,
kill_current_process_group, kill_process_group, setsid, setpgid, ioctl_tiocsctty}`,
`WaitIdStatus::stopping_signal`, `termios::{tcgetpgrp, tcsetpgrp, tcgetattr,
SpecialCodeIndex::VSUSP}`, `libc::openpty` — confirmed in the registry sources.

Verification:
- Contract: Ctrl-Z suspends the job, the shell regains the terminal, `bg` re-stops with SIGTTIN,
  `fg` resumes the helper, the job owns the foreground after exit. Mode: focused-test. Test:
  `credential_command_suspension_follows_the_invoking_job`. Red with `RunningChild::follow_stop`
  returning `Ok(Duration::ZERO)` on Unix: the shell never observes a stop and the driver fails
  "session timed out". Green: `make test-one T=credential_command_suspension_follows_the_invoking_job
  < /dev/null` → `1 passed`; also green in `rust:1.89-bookworm` via
  `cargo test --locked --features test-helpers --test credential_command`.
- Contract: coordination failure terminates the helper group. Mode: task-test-not-applicable —
  no portable fault injection fails `tcgetpgrp`/`tcsetpgrp`/`kill` on a live terminal mid-lookup
  without a new seam; the branch reuses the timeout path's `finish(true)`.
- Contract: #1025/#1203 behavior unchanged. Mode: focused-test — existing suites; green
  `make test < /dev/null`.

Test structure (`#[cfg(unix)] mod job_control` in `tests/credential_command.rs`), one
`#[tokio::test]` whose role is chosen by env `BZR_TEST_JOB_CONTROL_ROLE`:
- driver (unset): start `authenticated_server()`, write the standard config (0700 dir, 0600 file)
  with `api_key_command = ["/bin/sh","-c","printf 'fixture ready\n' >&2; IFS= read -r key;
  printf '%s\n' \"$key\""]`, `openpty`, re-exec itself `--exact <name>` with role `shell` as a
  session leader (`setsid` + `TIOCSCTTY` in `pre_exec`) on the terminal device; read the
  controller non-blocking, type VSUSP on "fixture ready" and `synthetic-key-950\n` on
  "job resumed", yield with `tokio::time::sleep(10 ms)` so the mock server answers; a `Session`
  guard kills the session leader on any failure (terminal hang-up reaches stopped groups).
- shell: block SIGTTOU; spawn `CARGO_BIN_EXE_bzr whoami` in its own group owning the foreground;
  `waitpid(WUNTRACED)` → SIGTSTP with the job owning the foreground; take the terminal; SIGCONT
  (bg) → SIGTTIN; give the terminal back and SIGCONT; announce "job resumed"; require exit 0 and
  the job owning the foreground; announce "job control complete". A `JobGroup` guard SIGKILLs the
  job group if an assertion fails.

Steps:
1. Add the test module; run the green command; expect the session-timeout failure.
2. Apply the production diff below; rerun; expect `1 passed`.
3. `make lint` (exit 0) and `make test < /dev/null` (exit 0).
4. Commit `feat(credentials): suspend bzr with an interactive credential helper`.

Production diff:

```diff
diff --git a/src/credentials/command.rs b/src/credentials/command.rs
index 7ef55313..eba15c7c 100644
--- a/src/credentials/command.rs
+++ b/src/credentials/command.rs
@@ -161,3 +161,13 @@ async fn collect(
     let mut eof = false;
+    let mut suspended = Duration::ZERO;
     loop {
+        match child.follow_stop() {
+            Ok(elapsed) => suspended += elapsed,
+            Err(error) => {
+                child
+                    .finish(true)
+                    .map_err(|error| format!("terminate or reap helper: {error}"))?;
+                return Err(format!("follow helper suspension: {error}"));
+            }
+        }
         let status = child
@@ -165,3 +175,3 @@ async fn collect(
             .map_err(|error| format!("wait for helper: {error}"))?;
-        if start.elapsed() >= timeout {
+        if start.elapsed().saturating_sub(suspended) >= timeout {
             let observed = observed_status(status);
diff --git a/src/credentials/command/lifecycle/mod.rs b/src/credentials/command/lifecycle/mod.rs
index bded1e28..d42c6791 100644
--- a/src/credentials/command/lifecycle/mod.rs
+++ b/src/credentials/command/lifecycle/mod.rs
@@ -12,2 +12,3 @@ use std::io;
 use std::process::{Child, Command, ExitStatus};
+use std::time::Duration;
 
@@ -40,2 +41,14 @@ impl RunningChild {
 
+    /// Propagates a helper stop to the invoking job; returns the time spent suspended.
+    pub(super) fn follow_stop(&self) -> io::Result<Duration> {
+        #[cfg(unix)]
+        {
+            self.containment.follow_stop()
+        }
+        #[cfg(windows)]
+        {
+            Ok(Duration::ZERO)
+        }
+    }
+
     pub(super) fn finish(&mut self, terminate_group: bool) -> io::Result<()> {
diff --git a/src/credentials/command/lifecycle/unix.rs b/src/credentials/command/lifecycle/unix.rs
index e5a3a0df..26a3c26c 100644
--- a/src/credentials/command/lifecycle/unix.rs
+++ b/src/credentials/command/lifecycle/unix.rs
@@ -5,2 +5,3 @@ use std::os::unix::process::{CommandExt, ExitStatusExt};
 use std::process::{Child, Command, ExitStatus};
+use std::time::{Duration, Instant};
 
@@ -156,2 +157,33 @@ impl Containment {
 
+    /// Suspends the invoking job while the helper is stopped, then resumes the helper.
+    ///
+    /// Returns how long this process stayed suspended, so the caller can exclude it
+    /// from the helper deadline.
+    pub(super) fn follow_stop(&self) -> io::Result<Duration> {
+        let Some(terminal) = &self.terminal else {
+            return Ok(Duration::ZERO);
+        };
+        let options = WaitIdOptions::STOPPED | WaitIdOptions::NOHANG;
+        let stopped = match process::waitid(WaitId::Pid(self.group), options) {
+            Ok(Some(stopped)) => stopped,
+            // Linux reports ECHILD for an unreaped exited child unless WEXITED is requested;
+            // `status` observes that exit.
+            Ok(None) | Err(rustix::io::Errno::CHILD) => return Ok(Duration::ZERO),
+            Err(error) => return Err(error.into()),
+        };
+        if tcgetpgrp(&terminal.file)? == self.group {
+            transfer_foreground(&terminal.file, terminal.original)?;
+        }
+        let suspended = Instant::now();
+        process::kill_current_process_group(job_stop_signal(stopped.stopping_signal()))?;
+        let elapsed = suspended.elapsed();
+        if tcgetpgrp(&terminal.file)? == terminal.original {
+            transfer_foreground(&terminal.file, self.group)?;
+        }
+        match process::kill_process_group(self.group, Signal::CONT) {
+            Ok(()) | Err(rustix::io::Errno::SRCH) => Ok(elapsed),
+            Err(error) => Err(error.into()),
+        }
+    }
+
     pub(super) fn terminate(&self) -> io::Result<()> {
@@ -171,2 +203,11 @@ impl Containment {
 
+/// Terminal-access stops keep their meaning for the shell; any other stop is a suspension.
+fn job_stop_signal(helper: Option<i32>) -> Signal {
+    match helper {
+        Some(libc::SIGTTIN) => Signal::TTIN,
+        Some(libc::SIGTTOU) => Signal::TTOU,
+        _ => Signal::TSTP,
+    }
+}
+
 fn transfer_foreground(file: &File, group: Pid) -> io::Result<()> {
```

## Task 2 — Real-binary functional coverage and documentation

Files: `tests/functional/fixtures/credential-helper-terminal.py`,
`tests/functional/phases/02-server-auth.sh`, `docs/bzr-cli.md`.

Verification:
- Contract: real binary and real 30 s deadline — Ctrl-Z stops the job with SIGTSTP, `bg` stops it
  again with SIGTTIN, a 31 s suspension then `fg` succeeds (`whoami` exit 0) and the job owns the
  foreground. Mode: focused-test. Test: phase `credential-command-terminal`, mode `suspend`.
  Red on `main`'s binary: the job never stops and bzr exits 3 "timed out". Green:
  `make functional-test` → the phase reports PASS.
- Contract: `docs/bzr-cli.md` prose. Mode: task-test-not-applicable — no executable consumer
  validates the paragraph.

Changes:
- Phase helper: a `prompt-key` mode that reads one line, prints `prompt answered` on stderr and
  the line on stdout, exit 0; `_credential_terminal` uses it for `suspend` and passes
  `BZR_FUNCTIONAL_COMMAND_KEY="$API_KEY"` to the fixture.
- Fixture `suspend` mode: the session-leader child acts as the shell (`suspend_and_resume`):
  spawn bzr in its own foreground group, expect SIGTSTP with the job owning the foreground, take
  the terminal, SIGCONT → expect SIGTTIN, sleep 31 s, `fg`, write "lookup resumed", require exit 0
  and the job owning the foreground; SIGKILL the job group in `finally` if it is still alive. The
  driver types the key on "lookup resumed" and asserts `prompt answered`.
- `docs/bzr-cli.md` "Command-backed keys": replace the limitation paragraph with the contract
  (Ctrl-Z, `fg`, `bg` bounded to a helper reading the terminal itself, deadline bounded to bzr's
  own suspension, non-foreground launch unchanged).

Steps:
1. Apply the changes; `make check-shell` (only the known host shellcheck 0.12.0 SC2337 findings).
2. `make functional-test` with a Docker-only PATH; expect `credential-command-terminal` PASS.
3. Commit `test(functional): exercise credential helper job control in a PTY` and
   `docs(credentials): document helper suspension and resume`.
