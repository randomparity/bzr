#![expect(clippy::unwrap_used)]

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

#[test]
fn tempfile_writes_initial_content_and_cleans_up_on_drop() {
    let path: PathBuf;
    {
        let tf = super::create_tempfile("test-tempfile", "hello\n").unwrap();
        path = tf.to_path_buf();
        #[cfg(unix)]
        assert_eq!(
            std::fs::metadata(&tf).unwrap().permissions().mode() & 0o077,
            0
        );
        let content = std::fs::read_to_string(&tf).unwrap();
        assert_eq!(content, "hello\n");
    }
    assert!(!path.exists(), "tempfile should be removed on drop");
}

#[test]
fn tempfile_uses_unique_paths_for_live_files_with_same_prefix() {
    let first = super::create_tempfile("test-tempfile-unique", "first\n").unwrap();
    let second = super::create_tempfile("test-tempfile-unique", "second\n").unwrap();

    assert_ne!(first.to_path_buf(), second.to_path_buf());
    assert_eq!(std::fs::read_to_string(&first).unwrap(), "first\n");
    assert_eq!(std::fs::read_to_string(&second).unwrap(), "second\n");
}

#[test]
fn tempfile_create_error_names_temp_path() {
    let result = super::create_tempfile("missing-parent/test-tempfile", "hello\n");
    assert!(result.is_err(), "expected tempfile creation to fail");
    let err = result.err().unwrap().to_string();

    assert!(
        err.contains("create editor temp file") && err.contains("missing-parent"),
        "error should name temp file path, got: {err}"
    );
}

fn install_fake_editor(contents: &str) -> (tempfile::TempDir, PathBuf) {
    let mut builder = tempfile::Builder::new();
    builder.prefix("bzr éditeur fixture ");
    #[cfg(unix)]
    builder.permissions(std::fs::Permissions::from_mode(0o700));
    let dir = builder.tempdir().unwrap();
    let script = dir.path().join(if cfg!(windows) {
        "editor.cmd"
    } else {
        "editor"
    });
    std::fs::write(&script, contents).unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
    (dir, script)
}

#[cfg(unix)]
#[test]
fn fake_editor_executable_is_owner_only() {
    let (_dir, script) = install_fake_editor("#!/bin/sh\nexit 0\n");
    let mode = std::fs::metadata(script).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
}

#[test]
fn launch_returns_post_edit_content_via_fake_editor() {
    let _guard = crate::ENV_LOCK.blocking_lock();
    #[cfg(unix)]
    let contents = r#"#!/bin/sh
set -eu
printf 'edited content\n' > "$0.edited"
mv "$0.edited" "$1"
printf '%s' "$1" > "$0.draft-path"
"#;
    // The controlled ASCII draft filename avoids cmd's output code page.
    #[cfg(windows)]
    let contents = concat!(
        "@echo off\r\n",
        "> \"%~dp0editor.edited\" echo edited content\r\n",
        "move /y \"%~dp0editor.edited\" \"%~1\" >nul\r\n",
        "> \"%~dp0editor.draft-path\" <nul set /p \"=%~nx1\"\r\n",
        "exit /b 0\r\n",
    );
    let (script_dir, script) = install_fake_editor(contents);

    let prev = std::env::var("EDITOR").ok();
    // SAFETY: ENV_LOCK guarantees no other thread is reading or writing the environment for the lifetime of `_guard`.
    unsafe { std::env::set_var("EDITOR", &script) };

    let result = super::launch("initial body\n", "test launch").unwrap();
    let expected = if cfg!(windows) {
        "edited content\r\n"
    } else {
        "edited content\n"
    };
    assert_eq!(result, expected);

    // SAFETY: ENV_LOCK guarantees no other thread is reading or writing the environment for the lifetime of `_guard`.
    unsafe {
        if let Some(p) = prev {
            std::env::set_var("EDITOR", p);
        } else {
            std::env::remove_var("EDITOR");
        }
    }
    let draft = std::fs::read_to_string(script_dir.path().join("editor.draft-path")).unwrap();
    // create_tempfile puts drafts directly in temp_dir; Rust preserves the Unicode root.
    #[cfg(windows)]
    let draft = std::env::temp_dir().join(draft);
    #[cfg(unix)]
    let draft = PathBuf::from(draft);
    assert!(!draft.exists());
}

#[test]
fn launch_error_names_editor_command() {
    let _guard = crate::ENV_LOCK.blocking_lock();
    let missing_editor =
        std::env::temp_dir().join(format!("bzr-missing-editor-{}", std::process::id()));
    let prev = std::env::var("EDITOR").ok();
    // SAFETY: ENV_LOCK guarantees no other thread is reading or writing the environment for the lifetime of `_guard`.
    unsafe { std::env::set_var("EDITOR", &missing_editor) };

    let err = super::launch("initial\n", "test-missing-editor")
        .unwrap_err()
        .to_string();

    // SAFETY: ENV_LOCK guarantees no other thread is reading or writing the environment for the lifetime of `_guard`.
    unsafe {
        if let Some(p) = prev {
            std::env::set_var("EDITOR", p);
        } else {
            std::env::remove_var("EDITOR");
        }
    }
    let missing_editor = missing_editor.to_string_lossy();

    assert!(
        err.contains("launch editor") && err.contains(missing_editor.as_ref()),
        "error should name editor command, got: {err}"
    );
}

#[test]
fn launch_propagates_editor_failure_as_input_validation() {
    let _guard = crate::ENV_LOCK.blocking_lock();
    #[cfg(unix)]
    let contents = "#!/bin/sh\nprintf '%s' \"$1\" > \"$0.draft-path\"\nexit 1\n";
    #[cfg(windows)]
    let contents = concat!(
        "@echo off\r\n",
        "> \"%~dp0editor.draft-path\" <nul set /p \"=%~nx1\"\r\n",
        "exit /b 1\r\n",
    );
    let (script_dir, script) = install_fake_editor(contents);

    let prev = std::env::var("EDITOR").ok();
    // SAFETY: ENV_LOCK guarantees no other thread is reading or writing the environment for the lifetime of `_guard`.
    unsafe { std::env::set_var("EDITOR", &script) };

    let result = super::launch("initial\n", "test fail");
    let draft = std::fs::read_to_string(script_dir.path().join("editor.draft-path")).unwrap();
    // create_tempfile puts drafts directly in temp_dir; Rust preserves the Unicode root.
    #[cfg(windows)]
    let draft = std::env::temp_dir().join(draft);
    #[cfg(unix)]
    let draft = PathBuf::from(draft);

    #[cfg(unix)]
    let contents = "#!/bin/sh\nrm \"$1\"\nexit 1\n";
    #[cfg(windows)]
    let contents = "@echo off\r\ndel \"%~1\"\r\nexit /b 1\r\n";
    std::fs::write(&script, contents).unwrap();
    let log = script_dir.path().join("cleanup.log");
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::DEBUG)
        .with_writer(std::fs::File::create(&log).unwrap())
        .finish();
    let cleanup_failure = tracing::subscriber::with_default(subscriber, || {
        super::launch("initial\n", "test-failed-cleanup")
    });

    // SAFETY: ENV_LOCK guarantees no other thread is reading or writing the environment for the lifetime of `_guard`.
    unsafe {
        if let Some(p) = prev {
            std::env::set_var("EDITOR", p);
        } else {
            std::env::remove_var("EDITOR");
        }
    }
    assert!(!draft.exists());
    for result in [result, cleanup_failure] {
        let err = result.unwrap_err();
        assert!(
            matches!(&err, crate::error::BzrError::InputValidation { message: m, .. } if m.contains("exited with error")),
            "got {err:?}"
        );
    }
    assert!(std::fs::read_to_string(log)
        .unwrap()
        .contains("failed to remove editor temp file"));
}

#[test]
fn edit_file_reports_invalid_utf8_in_saved_draft() {
    let draft = super::create_tempfile("invalid-utf8", "draft").unwrap();
    std::fs::write(&draft, [0xff]).unwrap();

    #[cfg(unix)]
    let contents = "#!/bin/sh\nexit 0\n";
    #[cfg(windows)]
    let contents = "@echo off\r\nexit /b 0\r\n";
    let (_script_dir, script) = install_fake_editor(contents);
    let err = super::edit_file(script.to_str().unwrap(), &draft).unwrap_err();
    assert!(matches!(&err, crate::error::BzrError::Io(cause)
        if cause.kind() == std::io::ErrorKind::InvalidData));
    let message = err.to_string();
    assert!(message.contains("failed to read editor temp file"));
    assert!(message.contains(&*draft.to_string_lossy()));
}
