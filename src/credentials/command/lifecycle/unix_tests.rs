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
