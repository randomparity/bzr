#![expect(clippy::expect_used)]

use super::decode;

#[test]
fn helper_poll_delay() {
    let mut delay = super::PollDelay::default();
    let waits = [0, 0, 0, 0, 0, 0, 1, 1, 3, 3].map(|len| delay.next(len).as_millis());
    assert_eq!(waits, [1, 2, 4, 8, 10, 10, 1, 2, 1, 2]);
}

#[test]
fn credential_command_preserves_spaces_and_trims_one_line_ending() {
    for input in [b" key ".as_slice(), b" key \r\n", b" key \n"] {
        assert_eq!(decode(input).as_deref(), Ok(" key "));
    }
    for invalid in [
        b"".as_slice(),
        b"\n",
        b"key\n\n",
        b"key\r",
        b"one\0two",
        &[255],
    ] {
        assert!(decode(invalid).is_err());
    }
}

#[cfg(unix)]
mod unix {
    use super::super::{run, CommandCache, MAX_BYTES};
    use std::time::{Duration, Instant};

    fn argv(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[tokio::test]
    async fn credential_command_bounds_output_and_keeps_failure_stdout_private() {
        let budget = Duration::from_secs(5);
        let limit = vec![
            "/usr/bin/printf".to_owned(),
            "%s".into(),
            "X".repeat(MAX_BYTES),
        ];
        assert_eq!(
            run(&limit, budget).await.map(|key| key.len()),
            Ok(MAX_BYTES)
        );
        let mut oversized = limit;
        oversized[2].push('X');
        assert!(run(&oversized, budget)
            .await
            .is_err_and(|e| e.contains("exceeds")));
        let failed = argv(&["/bin/sh", "-c", "printf SYNTHETIC_PRIVATE_OUTPUT; exit 17"]);
        assert!(run(&failed, budget)
            .await
            .is_err_and(|e| e.contains("17") && !e.contains("SYNTHETIC")));
        assert!(run(&argv(&["/bzr-fixture-does-not-exist"]), budget)
            .await
            .is_err_and(|e| e.contains("start program")));
    }

    #[tokio::test]
    async fn credential_command_reports_known_exit_when_stdout_exceeds_the_bound() {
        use std::process::{Command, Stdio};
        let mut child = super::super::RunningChild::spawn(
            Command::new("/bin/sh")
                .args(["-c", "(printf '%*s' 16385 '') & exit 0"])
                .stdout(Stdio::piped()),
        )
        .expect("spawn synthetic writer");
        let stdout = child.child.stdout.take().expect("capture stdout");
        while child.status().expect("observe direct child").is_none() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let error =
            super::super::collect(&mut child, stdout, Instant::now(), Duration::from_secs(5))
                .await
                .expect_err("one byte past the limit");
        assert!(
            error.contains("exceeds") && error.contains("exit status: 0"),
            "{error}"
        );
    }

    #[tokio::test]
    async fn credential_command_times_out_with_stdout_closed_or_retained() {
        use std::process::{Command, Stdio};

        let budget = Duration::from_millis(120);
        let mut child = super::super::RunningChild::spawn(
            Command::new("/bin/sh")
                .args(["-c", "exec 1>&-; read -r hold"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped()),
        )
        .expect("spawn helper closing stdout");
        let mut stdout = child.child.stdout.take().expect("capture stdout");
        super::super::pipe::prepare(&stdout).expect("make stdout nonblocking");
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            assert!(Instant::now() < deadline, "helper did not close stdout");
            match super::super::pipe::read_available(&mut stdout, &mut [0]) {
                Ok(n) => {
                    assert_eq!(n, 0, "unexpected helper output");
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => assert_eq!(e.kind(), std::io::ErrorKind::WouldBlock, "{e}"),
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(child.status().expect("observe direct child").is_none());

        let start = Instant::now();
        let collection = super::super::collect(&mut child, stdout, start, budget);
        let error = tokio::time::timeout(Duration::from_secs(2), collection)
            .await
            .expect("collection exceeded the test deadline")
            .expect_err("helper with closed stdout must time out");
        assert!(
            error.starts_with(&format!("timed out after {budget:?};")),
            "{error}"
        );
        assert!((budget..Duration::from_secs(2)).contains(&start.elapsed()));
        assert!(child.child.try_wait().expect("check cleanup").is_some());

        // The exit status must be observable before we time the descendant's open pipe.
        let mut child = super::super::RunningChild::spawn(
            Command::new("/bin/sh")
                // Save stdin before the shell redirects background commands to /dev/null.
                .args(["-c", "exec 3<&0; cat <&3 & exit 0"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped()),
        )
        .expect("spawn helper with retained stdout");
        let stdout = child.child.stdout.take().expect("capture stdout");
        let deadline = Instant::now() + Duration::from_secs(2);
        while child.status().expect("observe direct child").is_none() {
            assert!(Instant::now() < deadline, "direct helper did not exit");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let start = Instant::now();
        let collection = super::super::collect(&mut child, stdout, start, budget);
        let error = tokio::time::timeout(Duration::from_secs(2), collection)
            .await
            .expect("collection exceeded the test deadline")
            .expect_err("retained stdout must time out");
        assert!(error.contains("timed out"), "{error}");
        assert!(error.contains("exit status: 0"), "{error}");
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    #[tokio::test]
    async fn credential_command_cache_binds_origin_and_records_failed_attempts() {
        let dir = tempfile::tempdir().expect("private fixture directory");
        let marker = dir.path().join("attempts");
        let marker = marker.to_str().expect("UTF-8 fixture path");
        let cache = CommandCache::default();
        let args = argv(&[
            "/bin/sh",
            "-c",
            "echo run >> \"$1\"; printf synthetic-key-950",
            "helper",
            marker,
        ]);
        for _ in 0..2 {
            assert!(cache
                .resolve("selected", "https://one.test", &args)
                .await
                .is_ok());
        }
        assert!(cache
            .resolve("other", "https://two.test", &args)
            .await
            .is_err());
        assert!(!format!("{cache:?}").contains("synthetic"));
        let failed = argv(&[
            "/bin/sh",
            "-c",
            "echo run >> \"$1\"; exit 19",
            "helper",
            marker,
        ]);
        let cache = CommandCache::default();
        for _ in 0..2 {
            assert!(cache
                .resolve("selected", "https://one.test", &failed)
                .await
                .is_err());
        }
        assert_eq!(
            std::fs::read_to_string(marker).as_deref().ok(),
            Some("run\nrun\n")
        );
    }
}

#[cfg(unix)]
#[tokio::test]
async fn credential_command_cancellation_reaps_child_and_consumes_attempt() {
    use std::time::Duration;
    let fixture = LifetimeFixture::new();
    let marker = fixture.directory.path().join("direct");
    let args = vec![
        "/bin/sh".into(),
        "-c".into(),
        r#"echo $$ > "$1.tmp" && mv "$1.tmp" "$1" && exec sleep 30"#.into(),
        "helper".into(),
        marker.to_str().expect("UTF-8 fixture path").into(),
    ];
    let cache = super::CommandCache::default();
    assert!(tokio::time::timeout(
        Duration::from_secs(1),
        cache.resolve("work", "https://one.test", &args)
    )
    .await
    .is_err());
    assert!(!fixture.alive("direct"));
    assert!(cache
        .resolve("work", "https://one.test", &args)
        .await
        .is_err());
}

#[cfg(unix)]
struct LifetimeFixture {
    directory: tempfile::TempDir,
}

#[cfg(unix)]
impl LifetimeFixture {
    fn new() -> Self {
        Self {
            directory: tempfile::tempdir().expect("fixture directory"),
        }
    }

    fn argv(&self, completion: &str) -> Vec<String> {
        // Both processes have an independent deadline, including on a red test run.
        let script = format!(
            r#"echo $$ > "$1/direct.tmp" && mv "$1/direct.tmp" "$1/direct" || exit 1
/bin/sh -c '
    echo $$ > "$1/descendant.tmp" && mv "$1/descendant.tmp" "$1/descendant" || exit 1
    n=0
    while [ ! -f "$1/stop" ] && [ "$n" -lt 160 ]; do n=$((n+1)); sleep 0.05; done
' fixture "$1" {completion}"#
        );
        vec![
            "/bin/sh".into(),
            "-c".into(),
            script,
            "fixture".into(),
            self.directory.path().to_str().expect("fixture path").into(),
        ]
    }

    fn pid(&self, name: &str) -> Option<rustix::process::Pid> {
        let contents = std::fs::read_to_string(self.directory.path().join(name));
        if let Err(error) = &contents {
            assert_eq!(
                error.kind(),
                std::io::ErrorKind::NotFound,
                "read fixture {name}: {error}"
            );
            return None;
        }
        contents
            .ok()?
            .trim()
            .parse::<i32>()
            .ok()
            .filter(|pid| *pid > 0)
            .and_then(rustix::process::Pid::from_raw)
    }

    fn alive(&self, name: &str) -> bool {
        let pid = self.pid(name).expect("fixture published a positive pid");
        match rustix::process::test_kill_process(pid) {
            Ok(()) => true,
            Err(error) => {
                assert_eq!(error, rustix::io::Errno::SRCH, "query fixture {name}");
                false
            }
        }
    }

    fn ready(&self, exited: bool) -> bool {
        use rustix::process::{waitid, WaitId, WaitIdOptions};
        let (Some(pid), Some(_)) = (self.pid("direct"), self.pid("descendant")) else {
            return false;
        };
        let observed = waitid(
            WaitId::Pid(pid),
            WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT,
        );
        let direct_exited = match observed {
            Ok(status) => status.is_some(),
            Err(error) => {
                assert_eq!(
                    error,
                    rustix::io::Errno::CHILD,
                    "observe owned direct helper"
                );
                true
            }
        };
        direct_exited == exited
    }

    async fn assert_dead(&self, name: &str) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
        while self.alive(name) && std::time::Instant::now() < deadline {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert!(!self.alive(name), "owned {name} still alive");
    }
}

#[cfg(unix)]
impl Drop for LifetimeFixture {
    fn drop(&mut self) {
        // Release surviving success/error services without signaling a numeric pid.
        std::fs::write(self.directory.path().join("stop"), []).expect("stop fixture");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

#[cfg(unix)]
#[test]
fn credential_command_fixture_waits_for_a_complete_descendant_pid() {
    let fixture = LifetimeFixture::new();
    let mut direct = std::process::Command::new("/bin/cat")
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("start direct fixture");
    std::fs::write(
        fixture.directory.path().join("direct"),
        direct.id().to_string(),
    )
    .expect("publish direct fixture pid");
    std::fs::write(fixture.directory.path().join("descendant"), [])
        .expect("create incomplete marker");
    let premature = fixture.ready(false);
    drop(direct.stdin.take());
    direct.wait().expect("reap direct fixture");
    assert!(!premature, "an empty descendant marker announced readiness");
}

#[cfg(unix)]
#[tokio::test]
async fn credential_command_deadline_terminates_attached_descendants_after_direct_exit() {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    let fixture = LifetimeFixture::new();
    let argv = fixture.argv("& exit 0");
    let (program, args) = argv.split_first().expect("fixture command");
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut child =
        super::RunningChild::spawn(Command::new(program).args(args).stdout(Stdio::piped()))
            .expect("spawn helper with attached descendant");
    let stdout = child.child.stdout.take().expect("capture stdout");
    loop {
        assert!(
            Instant::now() < deadline,
            "fixture did not reach direct exit"
        );
        if fixture.ready(true) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let error = super::collect(
        &mut child,
        stdout,
        Instant::now(),
        Duration::from_millis(300),
    )
    .await
    .expect_err("retained stdout must time out");
    assert!(
        error.contains("timed out") && error.contains("exit status: 0"),
        "{error}"
    );
    fixture.assert_dead("descendant").await;
    fixture.assert_dead("direct").await;
}

#[cfg(unix)]
#[tokio::test]
async fn credential_command_cancel_terminates_attached_descendants_before_and_after_direct_exit() {
    for completion in ["& exit 0", "& wait"] {
        let fixture = LifetimeFixture::new();
        let args = fixture.argv(completion);
        let mut future = Box::pin(super::run(&args, std::time::Duration::from_secs(5)));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            // Borrowing the pinned future lets it progress without dropping it at each probe.
            assert!(
                tokio::time::timeout(std::time::Duration::from_millis(10), &mut future)
                    .await
                    .is_err(),
                "helper returned before cancellation"
            );
            if fixture.ready(completion == "& exit 0") {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "fixture did not reach direct-child state"
            );
        }
        drop(future);
        fixture.assert_dead("descendant").await;
        fixture.assert_dead("direct").await;
    }
}

#[cfg(unix)]
#[tokio::test]
async fn credential_command_success_and_ordinary_errors_preserve_attached_services() {
    for (completion, expected) in [
        (">/dev/null & printf synthetic-key", "success"),
        (">/dev/null & printf '%*s' 16385 ''; sleep 8", "exceeds"),
        (">/dev/null & exit 17", "17"),
    ] {
        let fixture = LifetimeFixture::new();
        let result = super::run(&fixture.argv(completion), std::time::Duration::from_secs(3)).await;
        if expected == "success" {
            assert_eq!(result.as_deref(), Ok("synthetic-key"));
        } else {
            assert!(result.is_err_and(|error| error.contains(expected)));
        }
        // Wait for the service's startup independently of the direct child's exit.
        for _ in 0..100 {
            if fixture.pid("descendant").is_some() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert!(
            fixture.alive("descendant"),
            "ordinary completion killed service"
        );
        fixture.assert_dead("direct").await;
    }
}
