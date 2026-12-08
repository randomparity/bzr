#![expect(clippy::unwrap_used)]

use std::io;
use std::os::windows::io::{AsHandle, AsRawHandle};
use std::process::Command;

use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
use windows_sys::Win32::System::Threading::{TerminateProcess, WaitForSingleObject};

#[test]
fn credential_command_suspended_setup_failure_reaps_child_before_execution() {
    let directory = tempfile::tempdir().unwrap();
    let marker = directory.path().join("entered");
    let mut command = Command::new("cmd.exe");
    command
        .current_dir(directory.path())
        .args(["/d", "/c", "echo ran>entered"]);
    let mut control = super::super::RunningChild::spawn(&mut command).unwrap();
    let started = std::time::Instant::now();
    loop {
        if let Some(status) = control.status().unwrap() {
            assert!(status.success());
            break;
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    control.finish(false).unwrap();
    std::fs::remove_file(&marker).unwrap();

    for failure in ["assign", "discover", "resume"] {
        let mut retained = None;
        let result = super::spawn_with_setup(&mut command, |job, child| {
            retained = Some(child.as_handle().try_clone_to_owned()?);
            if failure != "assign" {
                job.assign(child)?;
            }
            if failure == "resume" {
                super::primary_thread(child.id())?;
            }
            Err(io::Error::other(failure))
        });
        assert_eq!(result.err().unwrap().to_string(), failure);
        let process = retained.unwrap();
        // SAFETY: this is the exact fixture process, retained across the failing launch.
        let exited = unsafe { WaitForSingleObject(process.as_raw_handle(), 2000) } == WAIT_OBJECT_0;
        if !exited {
            // SAFETY: clean up only the retained fixture even when the regression test fails.
            unsafe { TerminateProcess(process.as_raw_handle(), 1) };
        }
        assert!(exited, "{failure} left the helper suspended");
        assert!(!marker.exists(), "{failure} ran helper code");
    }
}
