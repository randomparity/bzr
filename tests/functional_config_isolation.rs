#![cfg(unix)]
#![expect(clippy::unwrap_used)]

use std::path::Path;
use std::process::Command;

#[test]
fn functional_runner_isolates_inherited_config() {
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/functional-config-isolation-tests.sh");
    let output = Command::new("/bin/bash")
        .arg(script)
        .env("BZR_BIN", env!("CARGO_BIN_EXE_bzr"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "config isolation regression failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn functional_runner_reports_missing_jq() {
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/functional-config-isolation-tests.sh");
    let output = Command::new("/bin/bash")
        .arg(script)
        .env("PATH", "")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("jq is required"), "{stderr}");
    assert!(
        stderr.contains("brew install jq or apt-get install jq"),
        "{stderr}"
    );
}

#[test]
fn comparison_runners_isolate_inherited_config() {
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/compare-config-isolation-tests.sh");
    let output = Command::new("/bin/bash")
        .arg(script)
        .env("BZR_BIN", env!("CARGO_BIN_EXE_bzr"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "comparison config isolation regression failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn comparison_runners_report_missing_jq() {
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/compare-config-isolation-tests.sh");
    let output = Command::new("/bin/bash")
        .arg(script)
        .env("PATH", "")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("jq is required"), "{stderr}");
    assert!(
        stderr.contains("brew install jq or apt-get install jq"),
        "{stderr}"
    );
}
