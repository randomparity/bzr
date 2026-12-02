#![cfg(unix)]
#![expect(clippy::unwrap_used)]

use std::path::Path;
use std::process::Command;

#[test]
fn functional_runner_isolates_inherited_config() {
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/functional-config-isolation-tests.sh");
    let output = Command::new("bash")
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
