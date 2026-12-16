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

/// Parse a fixture program path, quoted as one word, with the native grammar.
fn native_command(program: &std::path::Path) -> super::EditorCommand {
    let value = crate::test_helpers::editor_value(program.to_str().unwrap());
    super::parse_editor(&value, super::Grammar::NATIVE).unwrap()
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
    let lock = crate::ENV_LOCK.blocking_lock();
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

    let _editor = crate::test_helpers::ScopedEditor::program(&lock, &script);

    let result = super::launch("initial body\n", "test launch", false).unwrap();
    let expected = if cfg!(windows) {
        "edited content\r\n"
    } else {
        "edited content\n"
    };
    assert_eq!(result, expected);

    let draft = std::fs::read_to_string(script_dir.path().join("editor.draft-path")).unwrap();
    // create_tempfile puts drafts directly in temp_dir; Rust preserves the Unicode root.
    #[cfg(windows)]
    let draft = std::env::temp_dir().join(draft);
    #[cfg(unix)]
    let draft = PathBuf::from(draft);
    assert!(!draft.exists());
}

#[test]
fn quiet_editor_preserves_stderr_and_edited_draft() {
    const CHILD_MODE: &str = "BZR_TEST_EDITOR_STREAMS_CHILD";
    if let Ok(mode) = std::env::var(CHILD_MODE) {
        #[cfg(unix)]
        let script =
            "#!/bin/sh\necho stdout-marker\necho stderr-marker >&2\necho edited > \"$1\"\n";
        #[cfg(windows)]
        let script = "@echo off\r\necho stdout-marker\r\n1>&2 echo stderr-marker\r\n> \"%~1\" echo edited\r\n";
        let (_dir, editor) = install_fake_editor(script);
        let draft = super::create_tempfile("stream-test", "initial").unwrap();
        let result = super::edit_file(&native_command(&editor), &draft, mode == "quiet").unwrap();
        assert_eq!(result.trim_end(), "edited");
        return;
    }

    let name = concat!(
        module_path!(),
        "::quiet_editor_preserves_stderr_and_edited_draft"
    );
    // libtest's exact name omits the crate prefix supplied by module_path!().
    let (_, test_name) = name.split_once("::").unwrap();
    for mode in ["ordinary", "quiet"] {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test_name, "--nocapture"])
            .env(CHILD_MODE, mode)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stdout} {stderr}");
        assert!(stderr.contains("stderr-marker"), "{stderr}");
        assert_eq!(
            stdout.contains("stdout-marker"),
            mode == "ordinary",
            "{stdout}"
        );
    }
}

#[test]
fn launch_error_names_editor_command() {
    let lock = crate::ENV_LOCK.blocking_lock();
    let missing_editor =
        std::env::temp_dir().join(format!("bzr-missing-editor-{}", std::process::id()));
    let _editor = crate::test_helpers::ScopedEditor::program(&lock, &missing_editor);

    let err = super::launch("initial\n", "test-missing-editor", false)
        .unwrap_err()
        .to_string();

    let missing_editor = missing_editor.to_string_lossy();

    assert!(
        err.contains("launch editor") && err.contains(missing_editor.as_ref()),
        "error should name editor command, got: {err}"
    );
}

#[test]
fn launch_propagates_editor_failure_as_input_validation() {
    let lock = crate::ENV_LOCK.blocking_lock();
    #[cfg(unix)]
    let contents = "#!/bin/sh\nprintf '%s' \"$1\" > \"$0.draft-path\"\nexit 1\n";
    #[cfg(windows)]
    let contents = concat!(
        "@echo off\r\n",
        "> \"%~dp0editor.draft-path\" <nul set /p \"=%~nx1\"\r\n",
        "exit /b 1\r\n",
    );
    let (script_dir, script) = install_fake_editor(contents);

    let _editor = crate::test_helpers::ScopedEditor::program(&lock, &script);

    let result = super::launch("initial\n", "test fail", false);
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
        super::launch("initial\n", "test-failed-cleanup", false)
    });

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
    let editor = super::parse_editor("true", super::Grammar::NATIVE).unwrap();
    #[cfg(windows)]
    let (_script_dir, script) = install_fake_editor("@echo off\r\nexit /b 0\r\n");
    #[cfg(windows)]
    let editor = native_command(&script);
    let err = super::edit_file(&editor, &draft, false).unwrap_err();
    assert!(matches!(&err, crate::error::BzrError::Io(cause)
        if cause.kind() == std::io::ErrorKind::InvalidData));
    let message = err.to_string();
    assert!(message.contains("failed to read editor temp file"));
    assert!(message.contains(&*draft.to_string_lossy()));
}

fn words(value: &str, grammar: super::Grammar) -> Vec<String> {
    let command = super::parse_editor(value, grammar).unwrap();
    std::iter::once(command.program)
        .chain(command.args)
        .collect()
}

#[test]
fn posix_grammar_splits_without_expansion() {
    for (value, expected) in [
        ("vi", &["vi"][..]),
        (" code\t--wait \n", &["code", "--wait"]),
        ("'/opt/My Editor/ed' -n", &["/opt/My Editor/ed", "-n"]),
        (
            r#""/opt/My Editor/ed" "a b""#,
            &["/opt/My Editor/ed", "a b"],
        ),
        (r"/opt/My\ Editor/ed", &["/opt/My Editor/ed"]),
        ("ed '' x", &["ed", "", "x"]),
        (r#"ed "q\"b\\c\$d\e\`""#, &["ed", r#"q"b\c$d\e`"#]),
        (r"ed 'a\b' a\'b", &["ed", r"a\b", "a'b"]),
        ("ed a\\\nb \"c\\\nd\"", &["ed", "ab", "cd"]),
        ("ed a'b c'\"d\"", &["ed", "ab cd"]),
        (
            "ed $HOME ~ * %P% '|' ;",
            &["ed", "$HOME", "~", "*", "%P%", "|", ";"],
        ),
        ("éditeur 'données brutes'", &["éditeur", "données brutes"]),
    ] {
        assert_eq!(words(value, super::Grammar::Posix), expected, "{value:?}");
    }
}

#[test]
fn windows_grammar_follows_c_runtime_rules() {
    for (value, expected) in [
        (r"C:\tools\ed.exe", &[r"C:\tools\ed.exe"][..]),
        (
            r#""C:\Program Files\Ed\ed.exe" -n"#,
            &[r"C:\Program Files\Ed\ed.exe", "-n"],
        ),
        (r#"C:\Pro" "gram\ed.exe x"#, &[r"C:\Pro gram\ed.exe", "x"]),
        (r#"C:\dir\"ed".exe"#, &[r"C:\dir\ed.exe"]),
        ("ed \"a b\"\tc", &["ed", "a b", "c"]),
        (r#"ed a\\\"b"#, &["ed", r#"a\"b"#]),
        (r#"ed a\\"b c""#, &["ed", r"a\b c"]),
        (r#"ed a\"b"#, &["ed", r#"a"b"#]),
        (r"ed a\\b\", &["ed", r"a\\b\"]),
        (r#"ed "a""b" """#, &["ed", r#"a"b"#, ""]),
        (
            "ed %P% $HOME ~ 'a b'",
            &["ed", "%P%", "$HOME", "~", "'a", "b'"],
        ),
    ] {
        assert_eq!(words(value, super::Grammar::Windows), expected, "{value:?}");
    }
}

#[test]
fn malformed_editor_values_are_input_errors() {
    use super::Grammar::{Posix, Windows};
    for (value, grammar) in [
        ("", Posix),
        (" \t\n", Posix),
        ("'' -n", Posix),
        ("'/opt/ed", Posix),
        ("ed \"a", Posix),
        ("ed a\\", Posix),
        ("ed \"a\\", Posix),
        ("", Windows),
        (" \t", Windows),
        (r#""" -n"#, Windows),
        (r#""C:\ed.exe"#, Windows),
        (r#"ed "a"#, Windows),
        (r#"ed a\\"b"#, Windows),
    ] {
        let err = super::parse_editor(value, grammar).unwrap_err();
        assert!(
            matches!(&err, crate::error::BzrError::InputValidation { message, .. }
                if message.contains(&format!("EDITOR value '{value}'"))
                    && message.contains("quote a program path that contains spaces")),
            "{value:?}: {err:?}"
        );
    }
}

#[test]
fn editor_value_round_trips_a_fixture_path() {
    let path = "/tmp/a b/it's";
    let command = native_command(std::path::Path::new(path));
    assert_eq!((command.program.as_str(), command.args.len()), (path, 0));
}

#[test]
fn launch_passes_editor_arguments_before_draft() {
    let lock = crate::ENV_LOCK.blocking_lock();
    #[cfg(unix)]
    let contents = concat!(
        "#!/bin/sh\n",
        "[ \"$#\" -eq 3 ] || exit 9\n",
        "printf '[%s] [%s]' \"$1\" \"$2\" > \"$0.argv\"\n",
        "printf 'edited\\n' > \"$3\"\n",
    );
    #[cfg(windows)]
    let contents = concat!(
        "@echo off\r\n",
        "if not \"%~4\"==\"\" exit /b 9\r\n",
        "> \"%~dp0editor.argv\" <nul set /p \"=[%~1] [%~2]\"\r\n",
        "> \"%~3\" echo edited\r\n",
    );
    let (dir, script) = install_fake_editor(contents);
    let quoted_words = if cfg!(windows) {
        "\"two words\""
    } else {
        "'two words'"
    };
    let value = format!(
        "{} --flag {quoted_words}",
        crate::test_helpers::editor_value(script.to_str().unwrap())
    );
    let _editor =
        crate::test_helpers::ScopedEditor::replace(&lock, Some(std::ffi::OsStr::new(&value)));

    let edited = super::launch("initial\n", "test-argv", false).unwrap();

    assert_eq!(edited.trim_end(), "edited");
    let argv = std::fs::read_to_string(dir.path().join("editor.argv")).unwrap();
    assert_eq!(argv, "[--flag] [two words]");
}

#[test]
fn launch_accepts_unset_editor_before_draft_creation() {
    let lock = crate::ENV_LOCK.blocking_lock();
    let _editor = crate::test_helpers::ScopedEditor::replace(&lock, None);

    // Stop at draft creation so this test cannot open the user's vi.
    let err = super::launch("", "missing-parent/test-unset", false).unwrap_err();
    assert!(err.to_string().contains("create editor temp file"), "{err}");
}

#[cfg(unix)]
#[test]
fn launch_rejects_non_unicode_editor() {
    use std::os::unix::ffi::OsStrExt;

    let lock = crate::ENV_LOCK.blocking_lock();
    let value = std::ffi::OsStr::from_bytes(b"private-\xff");
    let _editor = crate::test_helpers::ScopedEditor::replace(&lock, Some(value));

    let err = super::launch("", "missing-parent/test-encoding", false).unwrap_err();
    assert_eq!(err.exit_code(), 7);
    assert!(
        matches!(&err, crate::error::BzrError::InputValidation { message, .. }
            if message == "EDITOR must be valid UTF-8"),
        "{err:?}"
    );
}

#[test]
fn launch_rejects_malformed_editor_without_draft() {
    let lock = crate::ENV_LOCK.blocking_lock();
    let _editor =
        crate::test_helpers::ScopedEditor::replace(&lock, Some(std::ffi::OsStr::new("\"vi")));

    // This prefix makes draft creation fail with an I/O error (see
    // `tempfile_create_error_names_temp_path`), so an input error proves the
    // value was rejected before any draft was attempted.
    let err = super::launch("initial\n", "missing-parent/test-malformed", false).unwrap_err();

    assert!(
        matches!(&err, crate::error::BzrError::InputValidation { message, .. }
            if message.contains("unterminated quote")),
        "{err:?}"
    );
}

#[test]
fn launch_hints_quoting_when_a_spaced_path_fails_to_spawn() {
    let lock = crate::ENV_LOCK.blocking_lock();
    let missing = std::env::temp_dir()
        .join(format!("bzr missing {}", std::process::id()))
        .join("editor");
    let value = missing.to_str().unwrap().to_owned();
    let _editor =
        crate::test_helpers::ScopedEditor::replace(&lock, Some(std::ffi::OsStr::new(&value)));

    let err = super::launch("initial\n", "test-spaced-spawn", false).unwrap_err();

    let message = err.to_string();
    assert!(
        matches!(err, crate::error::BzrError::Io(_)),
        "spawn failure must stay I/O: {err:?}"
    );
    assert!(
        message.contains(&format!("failed to launch editor '{value}'")),
        "{message}"
    );
    assert!(message.contains(" as program '"), "{message}");
    assert!(
        message.contains("quote a program path that contains spaces"),
        "{message}"
    );
    let quoted = format!("{} --wait", crate::test_helpers::editor_value(&value));
    let _quoted =
        crate::test_helpers::ScopedEditor::replace(&lock, Some(std::ffi::OsStr::new(&quoted)));
    let message = super::launch("initial\n", "test-quoted-spawn", false)
        .unwrap_err()
        .to_string();
    assert!(message.contains("failed to launch editor"), "{message}");
    assert!(!message.contains("quote a program path"), "{message}");
}
