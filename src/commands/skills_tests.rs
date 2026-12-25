#![expect(clippy::unwrap_used, clippy::panic)]

use std::cell::Cell;
use std::io;
use std::path::{Path, PathBuf};

use super::{
    execute_install_with, execute_install_with_current_dir, execute_install_with_resolvers,
    resolve_global_home, resolve_scope, TerminalState,
};
use crate::cli::{AgentTarget, InstallArgs};
use crate::error::BzrError;
use crate::output::writers::Writers;
use crate::skills::installer::{InstallOutcome, InstalledDestination};
use crate::types::OutputFormat;

fn missing_scope_args() -> InstallArgs {
    InstallArgs {
        agent: AgentTarget::All,
        global: false,
        project: None,
    }
}

#[test]
fn omitted_scope_at_interactive_terminal_shows_resolved_choices_and_examples() {
    let mut err = Vec::new();
    let result = resolve_scope(
        &missing_scope_args(),
        TerminalState::new(true, true),
        Some(Path::new("/Users/alice")),
        Path::new("/work/project"),
        &mut err,
    );

    let Err(error) = result else {
        panic!("missing scope must fail execution");
    };
    assert_eq!(error.exit_code(), 7);
    let error = String::from_utf8(err).unwrap();
    assert!(error.contains("/Users/alice/.agents/skills"));
    assert!(error.contains("/Users/alice/.claude/skills"));
    assert!(error.contains("/work/project/.agents/skills"));
    assert!(error.contains("/work/project/.claude/skills"));
    assert!(error.contains("bzr skills install --agent all --global"));
    assert!(error.contains("bzr skills install --agent all --project ."));
}

#[test]
fn omitted_scope_without_interactive_terminals_prints_concise_examples_only() {
    let mut err = Vec::new();
    let result = resolve_scope(
        &missing_scope_args(),
        TerminalState::new(false, false),
        Some(Path::new("/Users/alice")),
        Path::new("/work/project"),
        &mut err,
    );

    let Err(BzrError::InputValidation { .. }) = result else {
        panic!("missing scope must be an input-validation error");
    };
    let error = String::from_utf8(err).unwrap();
    assert!(error.contains("bzr skills install --agent all --global"));
    assert!(error.contains("bzr skills install --agent all --project ."));
    assert!(!error.contains("/Users/alice/.agents/skills"));
    assert!(!error.contains("/work/project/.agents/skills"));
}

#[test]
fn explicit_global_resolves_without_reading_filesystem() {
    let args = InstallArgs {
        agent: AgentTarget::Codex,
        global: true,
        project: None,
    };
    let scope = resolve_scope(
        &args,
        TerminalState::new(false, false),
        None,
        Path::new("/work/project"),
        &mut Vec::new(),
    )
    .unwrap();

    assert_eq!(format!("{scope:?}"), "Global");
}

#[test]
fn global_home_rejects_relative_missing_and_non_directory_paths() {
    let temp = tempfile::TempDir::new().unwrap();
    let missing = temp.path().join("missing");
    let file = temp.path().join("file");
    std::fs::write(&file, b"not a directory").unwrap();

    for home in [PathBuf::from("relative-home"), missing, file] {
        let error = resolve_global_home(Some(home)).unwrap_err();
        assert_eq!(error.exit_code(), 7);
    }
    assert_eq!(resolve_global_home(None).unwrap_err().exit_code(), 7);
}

#[test]
fn global_home_canonicalizes_changed_lexical_paths() {
    let temp = tempfile::TempDir::new().unwrap();
    let home = temp.path().join("home");
    let sibling = temp.path().join("sibling");
    std::fs::create_dir(&home).unwrap();
    std::fs::create_dir(&sibling).unwrap();

    let resolved = resolve_global_home(Some(sibling.join("..").join("home"))).unwrap();

    assert_eq!(resolved, home.canonicalize().unwrap());
}

#[cfg(unix)]
#[test]
fn global_home_accepts_a_symlink_alias_and_returns_the_canonical_directory() {
    use std::os::unix::fs::symlink;

    let temp = tempfile::TempDir::new().unwrap();
    let home = temp.path().join("home");
    let alias = temp.path().join("alias");
    std::fs::create_dir(&home).unwrap();
    symlink(&home, &alias).unwrap();

    let resolved = resolve_global_home(Some(alias)).unwrap();

    assert_eq!(resolved, home.canonicalize().unwrap());
}

#[test]
fn global_command_resolves_home_once_for_installation_and_output() {
    let temp = tempfile::TempDir::new().unwrap();
    let home = temp.path().join("home");
    let unused = temp.path().join("unused");
    std::fs::create_dir(&home).unwrap();
    std::fs::create_dir(&unused).unwrap();
    let lexical_home = unused.join("..").join("home");
    let canonical_home = home.canonicalize().unwrap();
    let calls = Cell::new(0);
    let args = InstallArgs {
        agent: AgentTarget::Codex,
        global: true,
        project: None,
    };
    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut writers = Writers::new(&mut out, &mut err);
    let context =
        crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None);

    execute_install_with_resolvers(
        &args,
        &context,
        &mut writers,
        |request| {
            assert_eq!(request.home.as_deref(), Some(canonical_home.as_path()));
            Ok(InstallOutcome {
                destinations: vec![InstalledDestination {
                    layout: "agents",
                    path: request.home.unwrap().join(".agents/skills"),
                    installed: vec!["bzr-reference".into()],
                }],
                warnings: Vec::new(),
            })
        },
        (
            || Err(io::Error::other("current directory must not be queried")),
            || {
                calls.set(calls.get() + 1);
                Some(lexical_home)
            },
        ),
    )
    .unwrap();

    assert_eq!(calls.get(), 1);
    let output = String::from_utf8(out).unwrap();
    let data = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(
        data["destinations"][0]["path"],
        canonical_home.join(".agents/skills").display().to_string()
    );
    assert!(err.is_empty());
}

#[test]
fn explicit_global_command_does_not_resolve_current_directory() {
    let args = InstallArgs {
        agent: AgentTarget::Codex,
        global: true,
        project: None,
    };
    let called = Cell::new(false);
    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut writers = Writers::new(&mut out, &mut err);
    let context =
        crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None);

    execute_install_with_current_dir(
        &args,
        &context,
        &mut writers,
        |_| {
            Ok(InstallOutcome {
                destinations: Vec::new(),
                warnings: Vec::new(),
            })
        },
        || {
            called.set(true);
            Err(io::Error::other("injected current-dir failure"))
        },
    )
    .unwrap();

    assert!(!called.get());
}

#[test]
fn absolute_project_command_does_not_resolve_current_directory() {
    let project = tempfile::TempDir::new().unwrap();
    let args = project_args(project.path());
    let called = Cell::new(false);
    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut writers = Writers::new(&mut out, &mut err);
    let context =
        crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None);

    execute_install_with_current_dir(
        &args,
        &context,
        &mut writers,
        |_| {
            Ok(InstallOutcome {
                destinations: Vec::new(),
                warnings: Vec::new(),
            })
        },
        || {
            called.set(true);
            Err(io::Error::other("injected current-dir failure"))
        },
    )
    .unwrap();

    assert!(!called.get());
}

#[test]
fn relative_project_command_reports_current_directory_failure() {
    let args = project_args(Path::new("relative-project"));
    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut writers = Writers::new(&mut out, &mut err);
    let context =
        crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None);

    let error = execute_install_with_current_dir(
        &args,
        &context,
        &mut writers,
        |_| panic!("installer must not run when project resolution fails"),
        || Err(io::Error::other("injected current-dir failure")),
    )
    .unwrap_err();

    assert_eq!(error.exit_code(), 7);
    assert!(error.to_string().contains(
        "could not resolve the current directory for relative skill-install project \
         'relative-project': injected current-dir failure"
    ));
    assert!(out.is_empty());
    assert!(err.is_empty());
}

#[test]
fn explicit_project_resolves_to_a_canonical_absolute_root() {
    let project = tempfile::TempDir::new().unwrap();
    let args = InstallArgs {
        agent: AgentTarget::Claude,
        global: false,
        project: Some(PathBuf::from(".")),
    };
    let scope = resolve_scope(
        &args,
        TerminalState::new(false, false),
        None,
        project.path(),
        &mut Vec::new(),
    )
    .unwrap();

    assert_eq!(
        scope,
        super::InstallScope::Project(project.path().canonicalize().unwrap())
    );
}

#[test]
fn project_scope_rejects_nonexistent_and_non_directory_roots() {
    let temp = tempfile::TempDir::new().unwrap();
    let file = temp.path().join("file");
    std::fs::write(&file, b"not a project directory").unwrap();
    for project in [temp.path().join("missing"), file] {
        let args = InstallArgs {
            agent: AgentTarget::Standard,
            global: false,
            project: Some(project),
        };
        let error = resolve_scope(
            &args,
            TerminalState::new(false, false),
            None,
            temp.path(),
            &mut Vec::new(),
        )
        .unwrap_err();
        assert_eq!(error.exit_code(), 7);
    }
}

#[cfg(unix)]
#[test]
fn project_scope_accepts_a_root_symlink_alias_but_returns_the_canonical_root() {
    use std::os::unix::fs::symlink;

    let temp = tempfile::TempDir::new().unwrap();
    let project = temp.path().join("project");
    let alias = temp.path().join("alias");
    std::fs::create_dir(&project).unwrap();
    symlink(&project, &alias).unwrap();
    let args = InstallArgs {
        agent: AgentTarget::Claude,
        global: false,
        project: Some(alias),
    };

    let scope = resolve_scope(
        &args,
        TerminalState::new(false, false),
        None,
        temp.path(),
        &mut Vec::new(),
    )
    .unwrap();

    assert_eq!(
        scope,
        super::InstallScope::Project(project.canonicalize().unwrap())
    );
}

fn project_args(project: &Path) -> InstallArgs {
    InstallArgs {
        agent: AgentTarget::All,
        global: false,
        project: Some(project.to_path_buf()),
    }
}

fn successful_outcome(project: &Path, warnings: Vec<String>) -> InstallOutcome {
    InstallOutcome {
        destinations: vec![
            InstalledDestination {
                layout: "agents",
                path: project.join(".agents/skills"),
                installed: vec!["bzr-bulk-triage".into(), "bzr-file-bug".into()],
            },
            InstalledDestination {
                layout: "claude",
                path: project.join(".claude/skills"),
                installed: vec!["bzr-bulk-triage".into(), "bzr-file-bug".into()],
            },
        ],
        warnings,
    }
}

fn complete_project_table() -> &'static str {
    concat!(
        "+-----------------+-------------------------+\n",
        "| Skill           | Destination             |\n",
        "+-----------------+-------------------------+\n",
        "| bzr-bulk-triage | /project/.agents/skills |\n",
        "+-----------------+-------------------------+\n",
        "| bzr-file-bug    | /project/.agents/skills |\n",
        "+-----------------+-------------------------+\n",
        "| bzr-bulk-triage | /project/.claude/skills |\n",
        "+-----------------+-------------------------+\n",
        "| bzr-file-bug    | /project/.claude/skills |\n",
        "+-----------------+-------------------------+\n",
    )
}

fn assert_install_error_is_silent(message: &str) {
    let project = tempfile::TempDir::new().unwrap();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut writers = Writers::new(&mut out, &mut err);
    let context =
        crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None);

    let result = execute_install_with(
        &project_args(project.path()),
        &context,
        &mut writers,
        |_| Err(BzrError::DataIntegrity(message.into())),
    );

    let Err(error @ BzrError::DataIntegrity(_)) = result else {
        panic!("installer failure must retain its classification");
    };
    assert_eq!(error.error_type(), "data_integrity");
    let BzrError::DataIntegrity(actual) = error else {
        unreachable!("variant was checked above");
    };
    assert_eq!(actual, message);
    assert!(out.is_empty());
    assert!(err.is_empty());
}

#[test]
fn partial_activation_error_retains_classification_and_emits_nothing() {
    assert_install_error_is_silent(
        "activate '/project/bzr-file-bug' failed; installed before failure: \
         bzr-bulk-triage -> /project/.agents/skills",
    );
}

#[test]
fn failed_restore_error_retains_recovery_paths_and_emits_nothing() {
    assert_install_error_is_silent(
        "activate '/project/bzr-bulk-triage' failed; restore failed: injected Restore; \
         previous content remains at '/project/.bzr-skill.old'; staged content remains at \
         '/project/.bzr-skill.stage'",
    );
}

#[test]
fn lock_cleanup_warning_emits_complete_json_and_exact_recovery_stderr() {
    let project = tempfile::TempDir::new().unwrap();
    let canonical = project.path().canonicalize().unwrap();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut writers = Writers::new(&mut out, &mut err);
    let context =
        crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None);
    let warning = "installation completed but could not release lock \
                   '/project/.bzr-skill.lock.release.42': injected ReleaseLock; verify no bzr \
                   skills install process is using it before removing it";

    execute_install_with(
        &project_args(project.path()),
        &context,
        &mut writers,
        |_| Ok(successful_outcome(&canonical, vec![warning.into()])),
    )
    .unwrap();

    let output = String::from_utf8(out).unwrap();
    let data = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(
        data,
        serde_json::json!({
            "resource": "skills",
            "action": "install",
            "agent": "all",
            "scope": "project",
            "project": canonical.display().to_string(),
            "destinations": [
                {
                    "layout": "agents",
                    "path": canonical.join(".agents/skills").display().to_string(),
                    "installed": ["bzr-bulk-triage", "bzr-file-bug"]
                },
                {
                    "layout": "claude",
                    "path": canonical.join(".claude/skills").display().to_string(),
                    "installed": ["bzr-bulk-triage", "bzr-file-bug"]
                }
            ]
        })
    );
    assert_eq!(String::from_utf8(err).unwrap(), format!("{warning}\n"));
}

#[test]
fn aside_cleanup_warning_emits_complete_table_and_exact_recovery_stderr() {
    let project = tempfile::TempDir::new().unwrap();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut writers = Writers::new(&mut out, &mut err);
    let context =
        crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Table, None);

    let warning = "installed 'bzr-bulk-triage' at '/project/.agents/skills/bzr-bulk-triage' \
                   but could not remove residual aside '/project/.agents/skills/.bzr-skill.old': \
                   injected RemoveAside; verify the installed target, then remove the aside";

    execute_install_with(
        &project_args(project.path()),
        &context,
        &mut writers,
        |_| {
            Ok(successful_outcome(
                Path::new("/project"),
                vec![warning.into()],
            ))
        },
    )
    .unwrap();

    let output = String::from_utf8(out).unwrap();
    assert_eq!(output, complete_project_table());
    assert_eq!(String::from_utf8(err).unwrap(), format!("{warning}\n"));
}

#[test]
fn missing_scope_in_machine_formats_has_no_guidance_or_installation() {
    for format in [OutputFormat::Json, OutputFormat::Ndjson] {
        let ctx = crate::commands::runtime::invocation::CommandContext::new(None, format, None);
        let mut io = crate::test_helpers::CapturedIo::new();
        let installed = Cell::new(false);
        let error = execute_install_with(&missing_scope_args(), &ctx, &mut io.writers(), |_| {
            installed.set(true);
            Err(BzrError::input("unexpected installer call".into()))
        })
        .unwrap_err();
        assert_eq!(error.exit_code(), 7);
        assert!(!installed.get());
        assert!(io.err_str().is_empty());
        assert!(io.out_str().is_empty());
    }
}

#[test]
fn validation_field_global_home_is_not_a_cli_project() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("home-is-a-file");
    std::fs::write(&file, "").unwrap();
    let error = resolve_global_home(Some(file)).unwrap_err();
    assert!(!error.structured_detail().contains_key("field"));
    assert!(!error.structured_detail().contains_key("value"));
    assert_eq!(error.exit_code(), 7);
}

#[test]
fn skills_list_never_calls_installation_or_root_resolvers() {
    let context =
        crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None);
    let mut io = crate::test_helpers::CapturedIo::new();
    super::execute_with_resolvers(
        &crate::cli::SkillsAction::List(crate::cli::SkillsListArgs::default()),
        &context,
        &mut io.writers(),
        |_| panic!("list must not install"),
        (
            || panic!("list must not resolve current directory"),
            || panic!("list must not resolve home"),
        ),
    )
    .unwrap();
    assert!(!crate::test_helpers::json_envelope_data(io.out_str())
        .as_array()
        .unwrap()
        .is_empty());
    assert!(io.err_str().is_empty());
}

#[test]
fn skills_list_resolves_only_selected_root() {
    use crate::cli::{SkillsAction, SkillsListArgs};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let context =
        crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None);
    let mut io = crate::test_helpers::CapturedIo::new();
    let absolute = SkillsListArgs {
        agent: Some(AgentTarget::All),
        global: false,
        project: Some(root.clone()),
    };
    super::execute_with_resolvers(
        &SkillsAction::List(absolute),
        &context,
        &mut io.writers(),
        |_| panic!("list must not install"),
        (
            || panic!("absolute project must not resolve cwd"),
            || panic!("project must not resolve home"),
        ),
    )
    .unwrap();
    let records = crate::test_helpers::json_envelope_data(io.out_str());
    assert!(records[0]["installations"][0]["path"]
        .as_str()
        .unwrap()
        .starts_with(root.to_str().unwrap()));
    let global = SkillsListArgs {
        agent: Some(AgentTarget::Codex),
        global: true,
        project: None,
    };
    let mut io = crate::test_helpers::CapturedIo::new();
    super::execute_with_resolvers(
        &SkillsAction::List(global),
        &context,
        &mut io.writers(),
        |_| panic!("list must not install"),
        (
            || panic!("global must not resolve cwd"),
            || Some(root.clone()),
        ),
    )
    .unwrap();
    let relative = SkillsListArgs {
        agent: Some(AgentTarget::Codex),
        global: false,
        project: Some(PathBuf::from("missing-project")),
    };
    let mut io = crate::test_helpers::CapturedIo::new();
    super::execute_with_resolvers(
        &SkillsAction::List(relative),
        &context,
        &mut io.writers(),
        |_| panic!("list must not install"),
        (
            || Ok(root.clone()),
            || panic!("project must not resolve home"),
        ),
    )
    .unwrap();
    let records = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(records[0]["installations"][0]["status"], "missing");
    assert!(!root.join("missing-project").exists());
}

#[cfg(windows)]
#[test]
fn skills_list_windows_parent_project_matches_direct() {
    use crate::cli::{SkillsAction, SkillsListArgs};
    let temp = tempfile::tempdir().unwrap();
    let canonical = temp.path().canonicalize().unwrap();
    let root = PathBuf::from(canonical.to_str().unwrap().strip_prefix(r"\\?\").unwrap());
    crate::skills::installer::install(crate::skills::installer::InstallRequest {
        agent: AgentTarget::Codex,
        scope: super::InstallScope::Project(root.clone()),
        home: None,
    })
    .unwrap();
    let nested = root.join("nested");
    std::fs::create_dir(&nested).unwrap();
    let context =
        crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None);
    let list = |project: PathBuf, cwd: PathBuf| {
        let args = SkillsListArgs {
            agent: Some(AgentTarget::Codex),
            global: false,
            project: Some(project),
        };
        let mut io = crate::test_helpers::CapturedIo::new();
        super::execute_with_resolvers(
            &SkillsAction::List(args),
            &context,
            &mut io.writers(),
            |_| panic!("listing must not install"),
            (|| Ok(cwd), || panic!("project must not resolve home")),
        )
        .unwrap();
        crate::test_helpers::json_envelope_data(io.out_str())
            .as_array()
            .unwrap()
            .iter()
            .map(|record| record["installations"][0]["status"].clone())
            .collect::<Vec<_>>()
    };
    let direct = list(root.clone(), root.clone());
    assert!(!direct.is_empty());
    assert!(direct.iter().all(|status| status == "installed"));
    assert_eq!(list(PathBuf::from(".."), nested), direct);
}

#[cfg(unix)]
#[test]
fn skills_list_rejects_non_unicode_current_directory() {
    use crate::cli::{SkillsAction, SkillsListArgs};
    use std::os::unix::ffi::OsStringExt as _;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join(std::ffi::OsString::from_vec(vec![0xff]));
    let args = SkillsListArgs {
        agent: Some(AgentTarget::Codex),
        global: false,
        project: Some(PathBuf::from(".")),
    };
    let context =
        crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None);
    let mut io = crate::test_helpers::CapturedIo::new();
    let error = super::execute_with_resolvers(
        &SkillsAction::List(args),
        &context,
        &mut io.writers(),
        |_| panic!("listing must not install"),
        (
            || Ok(root.clone()),
            || panic!("project must not resolve home"),
        ),
    )
    .unwrap_err();
    assert_eq!(error.exit_code(), 7);
    assert!(error.to_string().contains("Unicode"));
    assert!(io.out_str().is_empty());
    assert!(!root.exists());
}

#[test]
fn skills_list_input_errors_preserve_roots_and_context() {
    use crate::cli::{SkillsAction, SkillsListArgs};
    let context =
        crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None);
    for args in [
        SkillsListArgs {
            agent: None,
            global: true,
            project: None,
        },
        SkillsListArgs {
            agent: Some(AgentTarget::All),
            global: false,
            project: None,
        },
        SkillsListArgs {
            agent: Some(AgentTarget::All),
            global: true,
            project: Some(PathBuf::from("project")),
        },
    ] {
        let mut io = crate::test_helpers::CapturedIo::new();
        let error = super::execute_with_resolvers(
            &SkillsAction::List(args),
            &context,
            &mut io.writers(),
            |_| panic!("must not install"),
            (
                || panic!("invalid selectors must not resolve cwd"),
                || panic!("invalid selectors must not resolve home"),
            ),
        )
        .unwrap_err();
        assert_eq!(error.error_type(), "input");
        assert!(io.out_str().is_empty() && io.err_str().is_empty());
    }
    for home in [None, Some(PathBuf::from("relative-home"))] {
        let mut io = crate::test_helpers::CapturedIo::new();
        let args = SkillsListArgs {
            agent: Some(AgentTarget::All),
            global: true,
            project: None,
        };
        let error = super::execute_with_resolvers(
            &SkillsAction::List(args),
            &context,
            &mut io.writers(),
            |_| panic!("must not install"),
            (|| panic!("global must not resolve cwd"), || home),
        )
        .unwrap_err();
        assert_eq!(error.error_type(), "input");
    }
    let mut io = crate::test_helpers::CapturedIo::new();
    let args = SkillsListArgs {
        agent: Some(AgentTarget::All),
        global: false,
        project: Some(PathBuf::from("relative-project")),
    };
    let error = super::execute_with_resolvers(
        &SkillsAction::List(args),
        &context,
        &mut io.writers(),
        |_| panic!("must not install"),
        (
            || {
                Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "fixture cwd error",
                ))
            },
            || panic!("project must not resolve home"),
        ),
    )
    .unwrap_err()
    .to_string();
    assert!(
        error.contains("relative-project") && error.contains("absolute --project"),
        "{error}"
    );
}

fn run_preview(args: &InstallArgs, format: OutputFormat) -> (crate::error::Result<()>, String) {
    let ctx = crate::commands::runtime::invocation::CommandContext::new(None, format, None)
        .with_dry_run(true);
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = execute_install_with(args, &ctx, &mut io.writers(), |_| {
        panic!("a preview must not install")
    });
    (result, io.out_str().to_string())
}

#[test]
fn skills_install_preview_reports_without_installing() {
    let temp = tempfile::TempDir::new().unwrap();
    let (result, output) = run_preview(&project_args(temp.path()), OutputFormat::Json);

    result.unwrap();
    let report: serde_json::Value = serde_json::from_str(&output).unwrap();
    let root = temp.path().canonicalize().unwrap();
    assert_eq!(report["data"]["project"], root.to_str().unwrap());
    assert_eq!(report["data"]["refused"], false);
    assert_eq!(report["data"]["destinations"][0]["action"], "create");
    assert!(std::fs::read_dir(temp.path()).unwrap().next().is_none());
}

#[test]
fn skills_install_preview_prints_the_report_before_the_refusal() {
    let temp = tempfile::TempDir::new().unwrap();
    std::fs::create_dir_all(temp.path().join(".agents/skills/bzr-reference")).unwrap();
    for format in [
        OutputFormat::Table,
        OutputFormat::Json,
        OutputFormat::Ndjson,
    ] {
        let (result, output) = run_preview(&project_args(temp.path()), format);
        let error = result.unwrap_err();
        assert_eq!(error.exit_code(), 10);
        assert!(error.to_string().ends_with("dry run: nothing was written"));
        assert!(output.contains("ownership sentinel is invalid"), "{output}");
    }
}

#[test]
fn skills_install_preview_examples_stay_previews() {
    let mut err = Vec::new();
    let mut terminal = TerminalState::new(false, false);
    terminal.dry_run = true;
    let cwd = Path::new("/work");
    resolve_scope(&missing_scope_args(), terminal, None, cwd, &mut err).unwrap_err();
    assert_eq!(
        String::from_utf8(err).unwrap(),
        concat!(
            "Examples:\n",
            "  bzr skills install --agent all --global --dry-run\n",
            "  bzr skills install --agent all --project . --dry-run\n",
        )
    );
}
