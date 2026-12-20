#![expect(clippy::unwrap_used, clippy::panic)]

use super::{hidden_input_error, require_prompt_allowed, resolve_explicit, SecretInput};
use crate::error::BzrError;
use std::io::{Cursor, Read};

struct Failed;
impl Read for Failed {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("synthetic read failure"))
    }
}

struct Unreadable;
impl Read for Unreadable {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("implicit stdin was read"))
    }
}

#[test]
fn no_input_secret_sources_do_not_read_ambient_stdin() {
    for value in [None, Some("synthetic")] {
        let result = resolve_explicit(
            SecretInput {
                value,
                env: None,
                stdin: false,
            },
            &mut Unreadable,
            "--password-env",
        )
        .unwrap();
        assert_eq!(result.as_deref(), value);
    }
    for (no_input, tty, allowed) in [
        (true, true, false),
        (true, false, false),
        (false, false, false),
        (false, true, true),
    ] {
        let result = require_prompt_allowed(no_input, tty, "--password-env");
        assert_eq!(result.is_ok(), allowed);
        if let Err(error) = result {
            assert_eq!(error.exit_code(), 7);
            assert!(error.to_string().contains("--password-env"));
        }
    }
}

#[test]
fn secret_explicit_stdin_preserves_text_except_one_line_ending() {
    for (input, expected) in [
        ("synthetic\n", "synthetic"),
        ("synthetic\r\n", "synthetic"),
        ("  synthetic  ", "  synthetic  "),
        ("synthetic\n\n", "synthetic\n"),
        ("synthetic\r", "synthetic\r"),
    ] {
        let result = resolve_explicit(
            SecretInput {
                value: None,
                env: None,
                stdin: true,
            },
            &mut Cursor::new(input),
            "--password-stdin",
        )
        .unwrap();
        assert_eq!(result.as_deref(), Some(expected));
    }
}

#[test]
fn secret_explicit_stdin_rejects_empty_invalid_and_failed_reads() {
    for input in [b"".as_slice(), b"\n", b"\r\n", b"\xff"] {
        let error = resolve_explicit(
            SecretInput {
                value: None,
                env: None,
                stdin: true,
            },
            &mut Cursor::new(input),
            "--api-key-stdin",
        )
        .unwrap_err();
        assert_eq!(error.exit_code(), 7);
        assert!(error.to_string().contains("--api-key-stdin"));
    }
    assert!(resolve_explicit(
        SecretInput {
            value: None,
            env: None,
            stdin: true
        },
        &mut Failed,
        "--password-stdin"
    )
    .is_err());
}

#[tokio::test]
async fn no_input_secret_environment_requires_selected_nonempty_unicode_value() {
    let _lock = crate::ENV_LOCK.lock().await;
    let name = "BZR_Q1332_SYNTHETIC_SECRET";
    // SAFETY: ENV_LOCK serializes this synthetic fixture and its cleanup.
    unsafe {
        std::env::set_var(name, "synthetic-q1332");
    }
    let result = resolve_explicit(
        SecretInput {
            value: None,
            env: Some(name),
            stdin: false,
        },
        &mut Unreadable,
        "--password-env",
    );
    // SAFETY: restore fixture state before assertions while still holding ENV_LOCK.
    unsafe {
        std::env::remove_var(name);
    }
    assert_eq!(result.unwrap().as_deref(), Some("synthetic-q1332"));
    let error = resolve_explicit(
        SecretInput {
            value: None,
            env: Some(name),
            stdin: false,
        },
        &mut Unreadable,
        "--password-env",
    )
    .unwrap_err();
    assert!(error.to_string().contains("--password-env"));
    // SAFETY: the same ENV_LOCK guard remains held.
    unsafe {
        std::env::set_var(name, "");
    }
    let result = resolve_explicit(
        SecretInput {
            value: None,
            env: Some(name),
            stdin: false,
        },
        &mut Unreadable,
        "--password-env",
    );
    // SAFETY: restore fixture state before assertions while still holding ENV_LOCK.
    unsafe {
        std::env::remove_var(name);
    }
    assert_eq!(result.unwrap_err().exit_code(), 7);
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        // SAFETY: the same ENV_LOCK guard remains held.
        unsafe {
            std::env::set_var(name, std::ffi::OsString::from_vec(vec![0xff]));
        }
        let result = resolve_explicit(
            SecretInput {
                value: None,
                env: Some(name),
                stdin: false,
            },
            &mut Unreadable,
            "--password-env",
        );
        // SAFETY: restore the selected fixture before assertions.
        unsafe {
            std::env::remove_var(name);
        }
        let error = result.unwrap_err();
        assert_eq!(error.exit_code(), 7);
        assert!(error.to_string().contains("--password-env"));
    }
}

#[test]
fn secret_sources_conflict_before_any_read() {
    let error = resolve_explicit(
        SecretInput {
            value: Some("synthetic-never-print"),
            env: None,
            stdin: true,
        },
        &mut Unreadable,
        "--password-stdin",
    )
    .unwrap_err();
    assert_eq!(error.exit_code(), 7);
    assert!(!error.to_string().contains("synthetic-never-print"));
}

#[test]
fn secret_hidden_input_error_keeps_io_category_and_safe_context() {
    let error = hidden_input_error(
        &std::io::Error::new(std::io::ErrorKind::PermissionDenied, "synthetic-secret"),
        "--password-env or --password-stdin",
    );
    assert_eq!(error.exit_code(), 6);
    assert!(error.to_string().contains("--password-stdin"));
    assert!(!error.to_string().contains("synthetic-secret"));
    let BzrError::Io(error) = error else {
        panic!("I/O category was lost");
    };
    assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
}
