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
fn credential_command_classifies_every_socket_family_as_a_non_terminal() {
    use std::os::fd::AsFd;
    let (unix, _peer) = std::os::unix::net::UnixStream::pair().expect("unix socket fixture");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("tcp listener fixture");
    let tcp = std::net::TcpStream::connect(listener.local_addr().expect("listener address"))
        .expect("tcp socket fixture");
    let udp = std::net::UdpSocket::bind("127.0.0.1:0").expect("udp socket fixture");
    for socket in [unix.as_fd(), tcp.as_fd(), listener.as_fd(), udp.as_fd()] {
        assert!(super::is_socket(socket));
    }
    let null = File::open("/dev/null").expect("character device fixture");
    let (reader, _writer) = std::io::pipe().expect("pipe fixture");
    assert!(!super::is_socket(null.as_fd()));
    assert!(!super::is_socket(reader.as_fd()));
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

#[test]
fn credential_command_requires_a_waitable_child_before_launch() {
    use std::process::Command;

    extern "C" fn observe_exit(_: libc::c_int) {}

    let thread = std::thread::current();
    let name = thread.name().expect("test name");
    if std::env::args().skip(1).ne(["--exact", name]) {
        let result = Command::new(std::env::current_exe().expect("unit test executable"))
            .arg("--exact")
            .arg(name)
            .output()
            .expect("run isolated signal policy test");
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stdout)
        );
        assert!(String::from_utf8_lossy(&result.stdout).contains("1 passed"));
        return;
    }

    let directory = tempfile::tempdir().expect("fixture directory");
    let marker = directory.path().join("ran");
    let observer = observe_exit as *const () as libc::sighandler_t;
    for (handler, flags, compatible) in [
        (libc::SIG_DFL, 0, true),
        (observer, 0, true),
        (libc::SIG_IGN, 0, false),
        (observer, libc::SA_NOCLDWAIT, false),
    ] {
        // SAFETY: only this isolated test process changes SIGCHLD. The handler is static.
        let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
        action.sa_sigaction = handler;
        action.sa_flags = flags;
        // SAFETY: the mask and action remain valid for both calls.
        unsafe {
            assert_eq!(libc::sigemptyset(&raw mut action.sa_mask), 0);
            assert_eq!(
                libc::sigaction(libc::SIGCHLD, &raw const action, std::ptr::null_mut()),
                0
            );
        }
        // Some kernels add SA_NOCLDWAIT when installing SIG_IGN. Compare effective actions.
        let effective_policy = || {
            // SAFETY: the query initializes its output and leaves the current action untouched.
            unsafe {
                let mut observed: libc::sigaction = std::mem::zeroed();
                assert_eq!(
                    libc::sigaction(libc::SIGCHLD, std::ptr::null(), &raw mut observed),
                    0
                );
                (observed.sa_sigaction, observed.sa_flags)
            }
        };
        let before = effective_policy();
        assert_eq!(super::require_waitable_child().is_ok(), compatible);
        if !compatible {
            let error = super::spawn(Command::new("touch").arg(&marker))
                .err()
                .expect("reject before launch");
            assert!(error.to_string().contains("requires a waitable child"));
            assert!(!marker.exists());
        }
        assert_eq!(effective_policy(), before);
    }
}

#[test]
fn credential_command_job_stop_keeps_terminal_access_signals() {
    use super::{job_stop_signal, Signal};
    assert_eq!(job_stop_signal(Some(libc::SIGTTIN)), Signal::TTIN);
    assert_eq!(job_stop_signal(Some(libc::SIGTTOU)), Signal::TTOU);
    for other in [Some(libc::SIGTSTP), Some(libc::SIGSTOP), None] {
        assert_eq!(job_stop_signal(other), Signal::TSTP);
    }
}
