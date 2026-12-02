#![expect(clippy::expect_used)]

use super::decode;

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
        let mut child = Command::new("/bin/sh")
            .args(["-c", "(printf '%*s' 16385 '') & exit 0"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("spawn synthetic writer");
        let stdout = child.stdout.take().expect("capture stdout");
        assert!(child.wait().expect("wait for direct child").success());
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
        let budget = Duration::from_millis(120);
        for (script, exited) in [
            ("exec 1>&-; exec sleep 2", false),
            ("sleep 2 & exit 0", true),
        ] {
            let start = Instant::now();
            let error = run(&argv(&["/bin/sh", "-c", script]), budget)
                .await
                .expect_err("helper must time out");
            assert!(error.contains("timed out"));
            assert_eq!(error.contains("exit status: 0"), exited, "{error}");
            assert!(start.elapsed() < Duration::from_secs(2));
        }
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
    use std::process::Stdio;
    use std::time::Duration;
    use tokio::process::Command;
    let dir = tempfile::tempdir().expect("private fixture directory");
    let marker = dir.path().join("pid");
    let args = vec![
        "/bin/sh".into(),
        "-c".into(),
        "echo $$ > \"$1\"; exec sleep 30".into(),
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
    let pid = std::fs::read_to_string(&marker).expect("helper started");
    let alive = Command::new("/bin/kill")
        .args(["-0", pid.trim()])
        .stderr(Stdio::null())
        .status()
        .await
        .expect("query child lifetime");
    assert!(!alive.success());
    assert!(cache
        .resolve("work", "https://one.test", &args)
        .await
        .is_err());
}
