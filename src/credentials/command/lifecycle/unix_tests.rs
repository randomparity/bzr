#![expect(clippy::expect_used)]

use super::{process, transfer_foreground, File};

#[test]
fn credential_command_terminal_error_restores_the_callers_signal_mask() {
    // SAFETY: query this thread's mask into initialized storage without changing it.
    unsafe {
        let mut before = std::mem::zeroed();
        assert_eq!(
            libc::pthread_sigmask(libc::SIG_SETMASK, std::ptr::null(), &raw mut before),
            0
        );
        let file = File::open("/dev/null").expect("non-terminal fixture");
        assert!(transfer_foreground(&file, process::getpgrp()).is_err());
        let mut after = std::mem::zeroed();
        assert_eq!(
            libc::pthread_sigmask(libc::SIG_SETMASK, std::ptr::null(), &raw mut after),
            0
        );
        for signal in 1..=31 {
            assert_eq!(
                libc::sigismember(&raw const before, signal),
                libc::sigismember(&raw const after, signal),
                "signal {signal} mask changed"
            );
        }
    }
}

#[test]
fn credential_command_foreground_capture_requires_the_invokers_group() {
    let file = File::open("/dev/null").expect("descriptor fixture");
    let group = process::getpgrp();
    let foreign = if group == process::Pid::INIT {
        process::Pid::from_raw(2).expect("positive group identifier")
    } else {
        process::Pid::INIT
    };
    assert!(super::Terminal::owned_foreground(
        file.try_clone().expect("fixture descriptor"),
        foreign
    )
    .is_none());
    let terminal = super::Terminal::owned_foreground(file, group).expect("invoker owns foreground");
    let error = terminal
        .restore(Some(group))
        .expect_err("non-terminal ownership cannot be determined");
    assert_eq!(
        error.raw_os_error(),
        Some(rustix::io::Errno::NOTTY.raw_os_error())
    );
}

#[test]
fn credential_command_status_preserves_a_terminating_signal_until_reaped() {
    use std::os::unix::process::ExitStatusExt;

    let (mut child, guard) =
        super::spawn(std::process::Command::new("/bin/sh").args(["-c", "kill -TERM \"$$\""]))
            .expect("start a helper that terminates itself");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        if let Some(status) = guard.status().expect("query helper") {
            assert_eq!(
                status.signal(),
                Some(rustix::process::Signal::TERM.as_raw())
            );
            break;
        }
        assert!(std::time::Instant::now() < deadline, "helper did not exit");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    if let Some(terminal) = &guard.terminal {
        assert_eq!(
            super::tcgetpgrp(&terminal.file).expect("helper foreground"),
            guard.group
        );
    }
    guard.restore().expect("restore terminal");
    if let Some(terminal) = &guard.terminal {
        assert_eq!(
            super::tcgetpgrp(&terminal.file).expect("restored foreground"),
            terminal.original
        );
    }
    assert_eq!(
        child.wait().expect("reap helper").signal(),
        Some(rustix::process::Signal::TERM.as_raw())
    );
}
