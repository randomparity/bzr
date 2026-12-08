# Credential helper job control (#1132) — implementation plan

Goal: make Ctrl-Z at an interactive credential-helper prompt suspend and resume the whole bzr
command under the invoking shell's job control, with suspended time excluded from the deadline.

Architecture: `Containment::follow_stop` (Unix lifecycle) consumes a pending stop report of the
helper group leader, returns the terminal to bzr's group, stops bzr's own process group, and on
continuation re-hands the terminal and continues the helper. `collect` polls it each iteration and
subtracts the returned stopped interval from elapsed time. Spec:
`docs/workflow/specs/2026-12-07-helper-job-control-1132-design.md`; decision: ADR 0146.

Tech stack: Rust 1.89 (MSRV, `rust-toolchain.toml`), `rustix =1.1.6` (`fs`, `process`,
`termios`), `libc =0.2.183`, tokio current-thread runtime; Python 3 functional fixture.

Expected implementation size: 300–340 changed lines (M) — the file map below: about 60 production
lines, 190 PTY-test lines, 70 functional-fixture lines, 10 documentation lines.

## Global Constraints

- No new dependency; no thread spawning in `src/` (`make check-no-spawn`); no `println!` in
  production code (tests may print to the PTY transcript).
- Unit tests live in sibling `*_tests.rs` files; never run bare `cargo test`; run every
  `make test*` with `< /dev/null`.
- Windows behavior unchanged; `RunningChild::follow_stop` returns `Duration::ZERO` there.
- Keep #1025 lifecycle tests and #1203 socket-stream tests green.
- Clippy pedantic with `-D warnings`; 100-character lines.

## File map

| File | Change | Owns after change |
| --- | --- | --- |
| `src/credentials/command/lifecycle/unix.rs` | modify | stop detection, terminal hand-back, job stop/continue (`follow_stop`, `job_stop_signal`) |
| `src/credentials/command/lifecycle/mod.rs` | modify | platform-neutral `RunningChild::follow_stop` |
| `src/credentials/command.rs` | modify | deadline excludes the suspended interval; failure terminates the group |
| `src/credentials/command_tests.rs` | modify | real-PTY job-control unit test |
| `tests/functional/fixtures/credential-helper-terminal.py` | modify | `suspend` mode acts as a job-control shell |
| `tests/functional/phases/02-server-auth.sh` | modify | `prompt-key` helper mode; suspend mode wiring |
| `docs/bzr-cli.md` | modify | documented contract |

No ownership transition: a clean extension of the #1025 lifecycle owner.

## Task 1 — Coordinate helper stops with the invoking job

Files: `src/credentials/command/lifecycle/unix.rs`, `src/credentials/command/lifecycle/mod.rs`,
`src/credentials/command.rs`, test `src/credentials/command_tests.rs`.

Interfaces: produces `Containment::follow_stop(&self) -> io::Result<Duration>` (unix.rs),
`RunningChild::follow_stop(&self) -> io::Result<Duration>` (mod.rs). Consumes existing
`transfer_foreground(&File, Pid)`, `Terminal { file, original }`, `Containment { group, terminal }`,
`RunningChild::finish(bool)`, `run(&[String], Duration)` and rustix
`process::{waitid, kill_current_process_group, kill_process_group, ioctl_tiocsctty, setsid,
setpgid}`, `WaitIdStatus::stopping_signal`, `termios::{tcgetpgrp, tcsetpgrp, tcgetattr}` — all
confirmed in rustix 1.1.6 sources.

Verification:
- Contract: Ctrl-Z suspends the job, shell regains the terminal, `fg` resumes the helper, the
  deadline excludes suspension, the job owns the foreground after exit.
  Mode: focused-test. Test: `credential_command_suspension_follows_the_invoking_job`. Red with
  `RunningChild::follow_stop` returning `Ok(Duration::ZERO)` on Unix: shell role panics "job did
  not stop" and job role reports "timed out after 1s". Green:
  `make test-one T=credential_command_suspension_follows_the_invoking_job < /dev/null` → `1 passed`.
- Contract: coordination failure terminates the helper group. Mode: task-test-not-applicable —
  no portable fault injection fails `tcgetpgrp`/`tcsetpgrp`/`kill` on a live terminal mid-lookup
  without a new seam; the branch reuses the timeout path's `finish(true)`.

Steps:
1. Append the test module below to `src/credentials/command_tests.rs`; run the green command and
   expect a failure ("job did not stop").
2. Apply the production diff below.
3. Rerun the green command; expect `1 passed`. Run `make lint` (expect exit 0).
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
index e5a3a0df..59404eff 100644
--- a/src/credentials/command/lifecycle/unix.rs
+++ b/src/credentials/command/lifecycle/unix.rs
@@ -5,2 +5,3 @@ use std::os::unix::process::{CommandExt, ExitStatusExt};
 use std::process::{Child, Command, ExitStatus};
+use std::time::{Duration, Instant};
 
@@ -156,2 +157,29 @@ impl Containment {
 
+    /// Suspends the invoking job while the helper is stopped, then resumes the helper.
+    ///
+    /// Returns how long this process stayed suspended, so the caller can exclude it
+    /// from the helper deadline.
+    pub(super) fn follow_stop(&self) -> io::Result<Duration> {
+        let Some(terminal) = &self.terminal else {
+            return Ok(Duration::ZERO);
+        };
+        let options = WaitIdOptions::STOPPED | WaitIdOptions::NOHANG;
+        let Some(stopped) = process::waitid(WaitId::Pid(self.group), options)? else {
+            return Ok(Duration::ZERO);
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
@@ -171,2 +199,11 @@ impl Containment {
 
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

Test module appended to `src/credentials/command_tests.rs`:

```rust
/// A real pseudo-terminal session: this test drives the terminal, a re-executed copy
/// acts as the job-control shell, and a second copy is the job that runs the helper.
#[cfg(unix)]
mod job_control {
    use super::super::run;
    use std::io::{Read, Write};
    use std::os::fd::{AsFd, BorrowedFd, FromRawFd, OwnedFd};
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command};
    use std::time::{Duration, Instant};

    use rustix::process::{self, Pid, Signal};
    use rustix::termios::{tcgetattr, tcgetpgrp, tcsetpgrp, SpecialCodeIndex};

    const ROLE: &str = "BZR_TEST_JOB_CONTROL_ROLE";
    const KEY: &str = "resumed-key";
    const DEADLINE: Duration = Duration::from_secs(1);
    const SUSPENDED: Duration = Duration::from_secs(2);

    #[tokio::test]
    async fn credential_command_suspension_follows_the_invoking_job() {
        let name = std::thread::current().name().expect("test name").to_owned();
        match std::env::var(ROLE).as_deref() {
            Ok("job") => job().await,
            Ok("shell") => shell(&name),
            _ => drive_terminal(&name),
        }
    }

    fn reexec(name: &str, role: &str) -> Command {
        let mut command = Command::new(std::env::current_exe().expect("unit test executable"));
        command.args(["--exact", name]).env(ROLE, role);
        command
    }

    async fn job() {
        let script = "printf 'fixture ready\\n' >&2; IFS= read -r key; printf '%s\\n' \"$key\"";
        let argv = ["/bin/sh", "-c", script].map(str::to_owned);
        assert_eq!(run(&argv, DEADLINE).await.as_deref(), Ok(KEY));
    }

    /// Kills the job's process group if the shell role fails before the job exits.
    struct JobGroup(Pid);

    impl Drop for JobGroup {
        fn drop(&mut self) {
            let _ = process::kill_process_group(self.0, Signal::KILL);
        }
    }

    fn shell(name: &str) {
        let terminal = std::io::stdin();
        block_sigttou();
        let mut command = reexec(name, "job");
        // SAFETY: setpgid and tcsetpgrp are async-signal-safe; SIGTTOU stays blocked
        // from the parent mask so the background child may take the terminal.
        unsafe {
            command.pre_exec(|| {
                process::setpgid(None, None)?;
                let stdin = BorrowedFd::borrow_raw(0);
                tcsetpgrp(stdin, process::getpid())?;
                Ok(())
            });
        }
        let mut job = command.spawn().expect("start job");
        let group = Pid::from_child(&job);
        let guard = JobGroup(group);
        tcsetpgrp(terminal.as_fd(), group).expect("give the job the terminal");
        let stopped = wait_stopped(group);
        assert!(libc::WIFSTOPPED(stopped), "job did not stop: {stopped}");
        assert_eq!(libc::WSTOPSIG(stopped), libc::SIGTSTP);
        assert_eq!(tcgetpgrp(terminal.as_fd()).expect("owner"), group);
        tcsetpgrp(terminal.as_fd(), process::getpgrp()).expect("shell takes the terminal");
        announce("shell owns the terminal");
        std::thread::sleep(SUSPENDED);
        tcsetpgrp(terminal.as_fd(), group).expect("return the terminal");
        process::kill_process_group(group, Signal::CONT).expect("resume job");
        announce("job resumed");
        assert!(job.wait().expect("reap job").success());
        std::mem::forget(guard);
        assert_eq!(tcgetpgrp(terminal.as_fd()).expect("owner"), group);
        tcsetpgrp(terminal.as_fd(), process::getpgrp()).expect("shell takes the terminal");
        announce("job control complete");
    }

    /// Writes straight to the terminal, bypassing the test harness's output capture.
    fn announce(message: &str) {
        let mut terminal = std::io::stdout();
        writeln!(terminal, "{message}").expect("write to the terminal");
        terminal.flush().expect("flush the terminal");
    }

    fn block_sigttou() {
        // SAFETY: the set is initialized before use and only this process's mask changes.
        unsafe {
            let mut set = std::mem::zeroed();
            assert_eq!(libc::sigemptyset(&raw mut set), 0);
            assert_eq!(libc::sigaddset(&raw mut set, libc::SIGTTOU), 0);
            assert_eq!(
                libc::pthread_sigmask(libc::SIG_BLOCK, &raw const set, std::ptr::null_mut()),
                0
            );
        }
    }

    fn wait_stopped(group: Pid) -> libc::c_int {
        let mut status = 0;
        // SAFETY: the job is this process's unreaped child and status is writable.
        let pid = unsafe {
            libc::waitpid(
                group.as_raw_nonzero().get(),
                &raw mut status,
                libc::WUNTRACED,
            )
        };
        assert_eq!(pid, group.as_raw_nonzero().get(), "waitpid failed");
        status
    }

    /// Kills the session leader, which hangs up the terminal for every remaining job.
    struct Session(Child);

    impl Drop for Session {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn open_terminal() -> (std::fs::File, OwnedFd) {
        let (mut controller, mut device) = (0, 0);
        // SAFETY: both outputs are writable; null name, attributes and size are permitted.
        let opened = unsafe {
            libc::openpty(
                &raw mut controller,
                &raw mut device,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        assert_eq!(opened, 0, "openpty: {}", std::io::Error::last_os_error());
        // SAFETY: openpty returned two new descriptors owned by nothing else.
        unsafe {
            (
                std::fs::File::from_raw_fd(controller),
                OwnedFd::from_raw_fd(device),
            )
        }
    }

    fn drive_terminal(name: &str) {
        let (mut controller, device) = open_terminal();
        let suspend = tcgetattr(&controller)
            .expect("terminal attributes")
            .special_codes[SpecialCodeIndex::VSUSP];
        let mut command = reexec(name, "shell");
        command
            .stdin(device.try_clone().expect("terminal stdin"))
            .stdout(device.try_clone().expect("terminal stdout"))
            .stderr(device.try_clone().expect("terminal stderr"));
        // SAFETY: setsid and TIOCSCTTY are async-signal-safe and touch only the child.
        unsafe {
            command.pre_exec(|| {
                process::setsid()?;
                process::ioctl_tiocsctty(BorrowedFd::borrow_raw(0))?;
                Ok(())
            });
        }
        let mut session = Session(command.spawn().expect("start shell"));
        drop(device);
        rustix::fs::fcntl_setfl(&controller, rustix::fs::OFlags::NONBLOCK).expect("nonblocking");
        let mut transcript = String::new();
        let (mut suspended, mut answered) = (false, false);
        let deadline = Instant::now() + Duration::from_secs(30);
        let status = loop {
            let mut buffer = [0; 1024];
            match controller.read(&mut buffer) {
                Ok(count) => transcript.push_str(&String::from_utf8_lossy(&buffer[..count])),
                // Linux reports EIO once every device descriptor has closed.
                Err(error) => assert!(
                    error.kind() == std::io::ErrorKind::WouldBlock
                        || error.raw_os_error() == Some(libc::EIO),
                    "read terminal: {error}"
                ),
            }
            if !suspended && transcript.contains("fixture ready") {
                controller
                    .write_all(&[suspend])
                    .expect("type the suspend character");
                suspended = true;
            }
            if !answered && transcript.contains("job resumed") {
                controller
                    .write_all(format!("{KEY}\n").as_bytes())
                    .expect("answer");
                answered = true;
            }
            if let Some(status) = session.0.try_wait().expect("poll shell") {
                break status;
            }
            assert!(
                Instant::now() < deadline,
                "session timed out:\n{transcript}"
            );
            std::thread::sleep(Duration::from_millis(10));
        };
        assert!(status.success(), "{transcript}");
        assert!(transcript.contains("job control complete"), "{transcript}");
    }
}
```

Cleanup: the driver's `Session` guard kills the session leader on any failure, hanging up the
terminal (SIGHUP and SIGCONT reach orphaned stopped groups); the shell role's `JobGroup` guard
kills the job group on a failed assertion.

## Task 2 — Real-binary functional coverage and documentation

Files: `tests/functional/fixtures/credential-helper-terminal.py`,
`tests/functional/phases/02-server-auth.sh`, `docs/bzr-cli.md`.

Interfaces: consumes the Task 1 behavior through the built `bzr` binary.

Verification:
- Contract: real binary — Ctrl-Z stops the job with SIGTSTP, `bg` stops it again with SIGTTIN,
  a 31 s suspension then `fg` succeeds and the job owns the foreground. Mode: focused-test.
  Test: phase `credential-command-terminal`, mode `suspend`. Red on `main`'s binary: the job
  never stops and bzr exits 3 "timed out". Green: `make functional-test` → the phase reports PASS.
- Contract: `docs/bzr-cli.md` prose. Mode: task-test-not-applicable — no executable consumer
  validates the paragraph.

Steps:
1. Apply the diffs below.
2. Run `make check-shell` (expect only the known host shellcheck 0.12.0 SC2337 findings) and
   `PATH=<docker-only PATH> make functional-test` (expect `credential-command-terminal` PASS).
3. Commit `test(functional): exercise credential helper job control in a PTY` and
   `docs(credentials): document helper suspension and resume` (or one commit).

```diff
diff --git a/docs/bzr-cli.md b/docs/bzr-cli.md
index 45b4c67f..234dc8a6 100644
--- a/docs/bzr-cli.md
+++ b/docs/bzr-cli.md
@@ -2466,5 +2466,8 @@ On Unix, foreground helpers receive terminal control for prompts. bzr restores i
 when collection ends or startup fails. Other foreground jobs retain their terminal.
-At a helper prompt, Ctrl-Z suspends the helper while bzr continues waiting. The shell
-cannot resume this lookup with `fg`. When the 30-second deadline expires, bzr terminates
-the suspended helper and its attached descendants and returns terminal control.
+At a helper prompt, Ctrl-Z suspends the whole command: bzr returns the terminal to its
+own job and stops it, so the shell regains the terminal. `fg` gives the terminal back to
+the helper and resumes its prompt. After `bg`, a helper that reads the terminal stops
+again until `fg`. Time bzr spends suspended does not count toward the 30-second deadline.
+When bzr did not hold the terminal at launch, a stopped helper stays stopped until the
+deadline terminates it and its attached descendants.
 A successful lookup leaves background services running. Services must close or
diff --git a/tests/functional/fixtures/credential-helper-terminal.py b/tests/functional/fixtures/credential-helper-terminal.py
index 3673bd41..180cb1e8 100644
--- a/tests/functional/fixtures/credential-helper-terminal.py
+++ b/tests/functional/fixtures/credential-helper-terminal.py
@@ -13,2 +13,39 @@ import time
 binary, marker, mode = sys.argv[1:]
+
+
+def foreground_job():
+    os.setpgrp()
+    os.tcsetpgrp(0, os.getpid())
+    signal.pthread_sigmask(signal.SIG_UNBLOCK, [signal.SIGTTOU])
+
+
+def stopped_by(job, expected):
+    _, status = os.waitpid(job, os.WUNTRACED)
+    return os.WIFSTOPPED(status) and os.WSTOPSIG(status) == expected
+
+
+def suspend_and_resume():
+    """Act as a job-control shell: Ctrl-Z, bg, then fg after the 30 s deadline."""
+    signal.pthread_sigmask(signal.SIG_BLOCK, [signal.SIGTTOU])
+    job = subprocess.Popen(
+        [binary, "--server", "dynamic", "whoami"], preexec_fn=foreground_job
+    )
+    try:
+        os.tcsetpgrp(0, job.pid)
+        suspended = stopped_by(job.pid, signal.SIGTSTP) and os.tcgetpgrp(0) == job.pid
+        os.tcsetpgrp(0, os.getpgrp())
+        os.killpg(job.pid, signal.SIGCONT)
+        backgrounded = stopped_by(job.pid, signal.SIGTTIN)
+        time.sleep(31)
+        os.tcsetpgrp(0, job.pid)
+        os.killpg(job.pid, signal.SIGCONT)
+        os.write(1, b"lookup resumed\n")
+        succeeded = job.wait(timeout=10) == 0
+        restored = os.tcgetpgrp(0) == job.pid
+    finally:
+        if job.poll() is None:
+            os.killpg(job.pid, signal.SIGKILL)
+    return suspended and backgrounded and succeeded and restored
+
+
 pid, fd = pty.fork()
@@ -33,6 +70,5 @@ if pid == 0:
         os._exit(0 if kept and lookup.returncode == 3 else 1)
-    result = subprocess.run(
-        [binary, "--server", "dynamic", "whoami"],
-        timeout=35 if mode == "suspend" else 6,
-    )
+    if mode == "suspend":
+        os._exit(0 if suspend_and_resume() else 1)
+    result = subprocess.run([binary, "--server", "dynamic", "whoami"], timeout=6)
     restored = os.tcgetpgrp(0) == os.getpgrp()
@@ -42,2 +78,3 @@ handed = mode in ("spawn-failure", "foreign")
 answered = False
+resumed = False
 status = None
@@ -71,2 +108,5 @@ while time.monotonic() < end:
         answered = True
+    if b"lookup resumed" in transcript and not resumed:
+        os.write(fd, os.environ["BZR_FUNCTIONAL_COMMAND_KEY"].encode() + b"\n")
+        resumed = True
     done, status = os.waitpid(pid, os.WNOHANG)
@@ -85,3 +125,3 @@ if mode in ("prompt", "foreign"):
 elif mode == "suspend":
-    assert b"timed out" in transcript
+    assert b"prompt answered" in transcript
 else:
diff --git a/tests/functional/phases/02-server-auth.sh b/tests/functional/phases/02-server-auth.sh
index 0b130540..684219b1 100644
--- a/tests/functional/phases/02-server-auth.sh
+++ b/tests/functional/phases/02-server-auth.sh
@@ -546,3 +546,3 @@ set -eu
 printf 'run\n' >>"$1"
-if [ "$2" = prompt ]; then
+if [ "$2" = prompt ] || [ "$2" = prompt-key ]; then
   printf '%s\n' "$$" >"$1.pid"
@@ -550,2 +550,7 @@ if [ "$2" = prompt ]; then
   IFS= read -r response
+  if [ "$2" = prompt-key ]; then
+    printf 'prompt answered\n' >&2
+    printf '%s\n' "$response"
+    exit 0
+  fi
   printf 'prompt read: %s\n' "$response" >&2
@@ -712,3 +717,3 @@ unset _CC_LIFETIME
 _credential_terminal() {
-  local mode program argv
+  local mode program prompt argv
   printf '%s\n' '#!/bzr-fixture-missing-interpreter' >"$_CC_DIR/broken"
@@ -717,4 +722,7 @@ _credential_terminal() {
     program=$_CC_HELPER
+    prompt=prompt
     if [[ $mode == spawn-failure ]]; then program=$_CC_DIR/broken; fi
-    argv=$(jq -cn --arg exe "$program" --arg marker "$_CC_DIR/terminal" '[$exe,$marker,"prompt"]')
+    if [[ $mode == suspend ]]; then prompt=prompt-key; fi
+    argv=$(jq -cn --arg exe "$program" --arg marker "$_CC_DIR/terminal" --arg prompt "$prompt" \
+      '[$exe,$marker,$prompt]')
     _run_credential_fixture config set-server dynamic --url "$BZ_URL" --email "$ADMIN_EMAIL" \
@@ -722,3 +730,4 @@ _credential_terminal() {
     assert_success || return 1
-    XDG_CONFIG_HOME="$_CC_DIR" BZR_CONFIG='' python3 "$SCRIPT_DIR/fixtures/credential-helper-terminal.py" \
+    XDG_CONFIG_HOME="$_CC_DIR" BZR_CONFIG='' BZR_FUNCTIONAL_COMMAND_KEY="$API_KEY" \
+      python3 "$SCRIPT_DIR/fixtures/credential-helper-terminal.py" \
       "$BZR_BIN" "$_CC_DIR/terminal.pid" "$mode" || {
@@ -730,3 +739,3 @@ _credential_terminal() {
 
-test_begin "credential-command-terminal" "interactive helpers respect terminal ownership"
+test_begin "credential-command-terminal" "interactive helpers respect terminal ownership and job control"
 if _credential_terminal; then test_pass; fi
```
