#![expect(clippy::unwrap_used, clippy::panic)]

use super::ConfigAction;
use crate::cli::{Cli, Commands};
use crate::types::transport::AuthMethod;
use clap::error::ErrorKind;
use clap::CommandFactory as _;
use clap::Parser as _;

fn config_action(args: &[&str]) -> ConfigAction {
    match Cli::try_parse_from(args).unwrap().command {
        Commands::Config { action } => action,
        _ => panic!("expected Commands::Config"),
    }
}

#[test]
fn parse_config_import_bugzillarc_path() {
    match config_action(&["bzr", "config", "import-bugzillarc", "--path", "fixture.rc"]) {
        ConfigAction::ImportBugzillarc { path } => {
            assert_eq!(path.as_deref(), Some(std::path::Path::new("fixture.rc")));
        }
        _ => panic!("expected ImportBugzillarc"),
    }
}

/// Parse arguments expected to fail and return the clap error kind, so
/// negative tests pin *why* parsing was rejected rather than accepting any
/// failure (which would mask argv drift in the test itself).
fn parse_error_kind(args: &[&str]) -> ErrorKind {
    Cli::try_parse_from(args).err().unwrap().kind()
}

#[test]
fn parse_config_set_server_minimal_defaults() {
    match config_action(&[
        "bzr",
        "config",
        "set-server",
        "prod",
        "--url",
        "https://bz.example.com",
    ]) {
        ConfigAction::SetServer {
            name,
            url,
            api_key,
            api_key_env,
            api_key_command,
            email,
            auth_method,
            tls_insecure,
            tls_insecure_acknowledged,
            tls_ca_cert,
            tls_pin_sha256,
            tls_pin_now,
            tls_pin_clear,
        } => {
            assert_eq!(name, "prod");
            assert_eq!(url, "https://bz.example.com");
            assert!(api_key.is_none());
            assert!(api_key_env.is_none());
            assert!(api_key_command.is_none());
            assert!(email.is_none());
            assert!(auth_method.is_none());
            assert!(!tls_insecure);
            assert!(!tls_insecure_acknowledged);
            assert!(tls_ca_cert.is_none());
            assert!(tls_pin_sha256.is_none());
            assert!(!tls_pin_now);
            assert!(!tls_pin_clear);
        }
        _ => panic!("expected SetServer"),
    }
}

#[test]
fn set_server_email_help_names_supported_whoami_arms() {
    let mut cmd = Cli::command();
    let set_server = cmd
        .find_subcommand_mut("config")
        .and_then(|config| config.find_subcommand_mut("set-server"))
        .unwrap_or_else(|| panic!("bzr config set-server subcommand must exist"));
    let help = set_server.render_long_help().to_string();
    assert!(help.contains("Bugzilla 5.0/5.2 whoami fallback"), "{help}");
    assert!(help.contains("5.3+/BMO-derived"), "{help}");
}

#[test]
fn parse_config_set_server_requires_url() {
    assert_eq!(
        parse_error_kind(&["bzr", "config", "set-server", "prod"]),
        ErrorKind::MissingRequiredArgument
    );
}

#[test]
fn parse_config_set_server_requires_name() {
    assert_eq!(
        parse_error_kind(&["bzr", "config", "set-server", "--url", "https://bz"]),
        ErrorKind::MissingRequiredArgument
    );
}

#[test]
fn parse_config_set_server_binds_credentials() {
    match config_action(&[
        "bzr",
        "config",
        "set-server",
        "prod",
        "--url",
        "https://bz",
        "--api-key-env",
        "BZR_API_KEY",
        "--email",
        "me@example.com",
    ]) {
        ConfigAction::SetServer {
            api_key_env, email, ..
        } => {
            assert_eq!(api_key_env.as_deref(), Some("BZR_API_KEY"));
            assert_eq!(email.as_deref(), Some("me@example.com"));
        }
        _ => panic!("expected SetServer"),
    }
}

#[test]
fn parse_config_set_server_rejects_api_key_with_api_key_env() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "config",
            "set-server",
            "prod",
            "--url",
            "https://bz",
            "--api-key",
            "secret",
            "--api-key-env",
            "BZR_API_KEY",
        ]),
        ErrorKind::ArgumentConflict
    );
}

#[test]
fn parse_config_set_server_auth_method_header() {
    match config_action(&[
        "bzr",
        "config",
        "set-server",
        "prod",
        "--url",
        "https://bz",
        "--auth-method",
        "header",
    ]) {
        ConfigAction::SetServer { auth_method, .. } => {
            assert_eq!(auth_method, Some(AuthMethod::Header));
        }
        _ => panic!("expected SetServer"),
    }
}

#[test]
fn parse_config_set_server_auth_method_query_param() {
    match config_action(&[
        "bzr",
        "config",
        "set-server",
        "prod",
        "--url",
        "https://bz",
        "--auth-method",
        "query-param",
    ]) {
        ConfigAction::SetServer { auth_method, .. } => {
            assert_eq!(auth_method, Some(AuthMethod::QueryParam));
        }
        _ => panic!("expected SetServer"),
    }
}

#[test]
fn parse_config_set_server_rejects_invalid_auth_method() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "config",
            "set-server",
            "prod",
            "--url",
            "https://bz",
            "--auth-method",
            "basic",
        ]),
        ErrorKind::ValueValidation
    );
}

#[test]
fn parse_config_set_server_tls_pin_now_alone() {
    match config_action(&[
        "bzr",
        "config",
        "set-server",
        "prod",
        "--url",
        "https://bz",
        "--tls-pin-now",
    ]) {
        ConfigAction::SetServer { tls_pin_now, .. } => assert!(tls_pin_now),
        _ => panic!("expected SetServer"),
    }
}

#[test]
fn parse_config_set_server_rejects_tls_insecure_with_ca_cert() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "config",
            "set-server",
            "prod",
            "--url",
            "https://bz",
            "--tls-insecure",
            "--tls-ca-cert",
            "/etc/ca.pem",
        ]),
        ErrorKind::ArgumentConflict
    );
}

#[test]
fn parse_config_set_server_rejects_tls_insecure_with_pin_now() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "config",
            "set-server",
            "prod",
            "--url",
            "https://bz",
            "--tls-insecure",
            "--tls-pin-now",
        ]),
        ErrorKind::ArgumentConflict
    );
}

#[test]
fn parse_config_set_server_rejects_pin_sha256_with_pin_now() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "config",
            "set-server",
            "prod",
            "--url",
            "https://bz",
            "--tls-pin-sha256",
            "sha256//abc",
            "--tls-pin-now",
        ]),
        ErrorKind::ArgumentConflict
    );
}

#[test]
fn parse_config_set_server_rejects_pin_clear_with_pin_now() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "config",
            "set-server",
            "prod",
            "--url",
            "https://bz",
            "--tls-pin-clear",
            "--tls-pin-now",
        ]),
        ErrorKind::ArgumentConflict
    );
}

#[test]
fn parse_config_set_server_rejects_pin_clear_with_api_key() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "config",
            "set-server",
            "prod",
            "--url",
            "https://bz",
            "--tls-pin-clear",
            "--api-key",
            "secret",
        ]),
        ErrorKind::ArgumentConflict
    );
}

#[test]
fn parse_config_set_server_rejects_pin_clear_with_api_key_env() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "config",
            "set-server",
            "prod",
            "--url",
            "https://bz",
            "--tls-pin-clear",
            "--api-key-env",
            "BZR_API_KEY",
        ]),
        ErrorKind::ArgumentConflict
    );
}

#[test]
fn parse_config_set_server_rejects_pin_clear_with_email() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "config",
            "set-server",
            "prod",
            "--url",
            "https://bz",
            "--tls-pin-clear",
            "--email",
            "me@example.com",
        ]),
        ErrorKind::ArgumentConflict
    );
}

#[test]
fn parse_config_set_server_rejects_pin_clear_with_auth_method() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "config",
            "set-server",
            "prod",
            "--url",
            "https://bz",
            "--tls-pin-clear",
            "--auth-method",
            "header",
        ]),
        ErrorKind::ArgumentConflict
    );
}

#[test]
fn parse_config_set_server_rejects_pin_clear_with_tls_insecure() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "config",
            "set-server",
            "prod",
            "--url",
            "https://bz",
            "--tls-pin-clear",
            "--tls-insecure",
        ]),
        ErrorKind::ArgumentConflict
    );
}

#[test]
fn parse_config_set_server_rejects_pin_clear_with_ca_cert() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "config",
            "set-server",
            "prod",
            "--url",
            "https://bz",
            "--tls-pin-clear",
            "--tls-ca-cert",
            "/tmp/none",
        ]),
        ErrorKind::ArgumentConflict
    );
}

#[test]
fn set_server_pin_clear_help_names_exclusivity() {
    let mut cmd = Cli::command();
    let set_server = cmd
        .find_subcommand_mut("config")
        .and_then(|config| config.find_subcommand_mut("set-server"))
        .unwrap_or_else(|| panic!("bzr config set-server subcommand must exist"));
    let help = set_server.render_long_help().to_string();
    let lines: Vec<&str> = help.lines().collect();
    let start = lines
        .iter()
        .position(|line| line.trim_start().starts_with("--tls-pin-clear"))
        .unwrap_or_else(|| panic!("--tls-pin-clear missing from help:\n{help}"));
    let section = lines[start + 1..]
        .iter()
        .take_while(|line| !line.trim_start().starts_with("--"))
        .copied()
        .collect::<Vec<_>>()
        .join("\n");
    for flag in [
        "`--api-key`",
        "`--api-key-env`",
        "`--email`",
        "`--auth-method`",
        "`--tls-insecure`",
        "`--tls-ca-cert`",
        "`--tls-pin-sha256`",
        "`--tls-pin-now`",
    ] {
        assert!(
            section.contains(flag),
            "pin-clear help missing {flag}:\n{section}"
        );
    }
}

#[test]
fn parse_config_set_default_binds_name() {
    match config_action(&["bzr", "config", "set-default", "prod"]) {
        ConfigAction::SetDefault { name } => assert_eq!(name, "prod"),
        _ => panic!("expected SetDefault"),
    }
}

#[test]
fn parse_config_show() {
    assert!(matches!(
        config_action(&["bzr", "config", "show"]),
        ConfigAction::Show { .. }
    ));
}

#[test]
fn parse_config_set_keyring_with_service_and_account() {
    match config_action(&[
        "bzr",
        "config",
        "set-keyring",
        "shared",
        "--service",
        "bzr-team",
        "--account",
        "ci",
    ]) {
        ConfigAction::SetKeyring {
            name,
            service,
            account,
            api_key_env,
            api_key_stdin,
        } => {
            assert!(api_key_env.is_none());
            assert!(!api_key_stdin);
            assert_eq!(name, "shared");
            assert_eq!(service.as_deref(), Some("bzr-team"));
            assert_eq!(account.as_deref(), Some("ci"));
        }
        _ => panic!("expected SetKeyring"),
    }
}

#[test]
fn parse_config_set_keyring_defaults_service_account_none() {
    match config_action(&["bzr", "config", "set-keyring", "prod"]) {
        ConfigAction::SetKeyring {
            service, account, ..
        } => {
            assert!(service.is_none());
            assert!(account.is_none());
        }
        _ => panic!("expected SetKeyring"),
    }
}

#[test]
fn parse_config_unset_keyring_binds_name() {
    match config_action(&["bzr", "config", "unset-keyring", "prod"]) {
        ConfigAction::UnsetKeyring { name } => assert_eq!(name, "prod"),
        _ => panic!("expected UnsetKeyring"),
    }
}

#[test]
fn parse_config_migrate_to_keyring_defaults_yes_false() {
    let cli = Cli::try_parse_from(["bzr", "config", "migrate-to-keyring", "prod"]).unwrap();
    assert!(!cli.yes);
    let Commands::Config {
        action: ConfigAction::MigrateToKeyring { name, .. },
    } = cli.command
    else {
        panic!("expected migration");
    };
    assert_eq!(name, "prod");
}

#[test]
fn parse_config_remove_server_binds_name() {
    match config_action(&["bzr", "config", "remove-server", "staging"]) {
        ConfigAction::RemoveServer { name } => assert_eq!(name, "staging"),
        _ => panic!("expected RemoveServer"),
    }
}

#[test]
fn parse_config_rename_server_binds_old_and_new() {
    match config_action(&["bzr", "config", "rename-server", "stage", "staging"]) {
        ConfigAction::RenameServer { old, new } => {
            assert_eq!(old, "stage");
            assert_eq!(new, "staging");
        }
        _ => panic!("expected RenameServer"),
    }
}

#[test]
fn parse_config_rename_server_requires_two_positionals() {
    assert_eq!(
        parse_error_kind(&["bzr", "config", "rename-server", "stage"]),
        ErrorKind::MissingRequiredArgument
    );
}

#[test]
fn tls_insecure_acknowledgment_cli_contract() {
    let base = [
        "bzr",
        "config",
        "set-server",
        "test",
        "--url",
        "https://example.com",
    ];
    let mut args = base.to_vec();
    args.extend(["--tls-insecure", "--tls-insecure-acknowledged"]);
    assert!(Cli::try_parse_from(&args).is_ok());
    for conflict in ["--tls-pin-now", "--tls-pin-clear"] {
        let mut conflicting = args.clone();
        conflicting.push(conflict);
        assert_eq!(parse_error_kind(&conflicting), ErrorKind::ArgumentConflict);
    }
    let mut missing = base.to_vec();
    missing.push("--tls-insecure-acknowledged");
    assert_eq!(
        parse_error_kind(&missing),
        ErrorKind::MissingRequiredArgument
    );
}

#[test]
fn credential_command_rejects_other_source_and_clear_flags() {
    for conflicting in [
        vec!["--api-key", "fixture"],
        vec!["--api-key-env", "FIXTURE_KEY"],
        vec!["--tls-pin-clear"],
    ] {
        let mut args = vec![
            "bzr",
            "config",
            "set-server",
            "work",
            "--url",
            "https://example.test",
            "--api-key-command",
            r#"["fixture","--flag",""]"#,
        ];
        assert!(Cli::try_parse_from(&args).is_ok());
        args.extend(conflicting);
        assert!(Cli::try_parse_from(args).is_err());
    }
}

#[test]
fn cli_alias_constraints_key_sources() {
    let sources = [
        ("--api-key", "synthetic"),
        ("--api-key-env", "SYNTHETIC_KEY"),
        ("--api-key-command", "[\"synthetic-helper\"]"),
    ];
    let base = [
        "bzr",
        "config",
        "set-server",
        "t",
        "--url",
        "https://example.invalid",
    ];
    for (flag, value) in sources {
        let mut args = base.to_vec();
        args.extend([flag, value]);
        assert!(Cli::try_parse_from(&args).is_ok());
        for (other, other_value) in sources {
            if other == flag {
                continue;
            }
            let mut pair = args.clone();
            pair.extend([other, other_value]);
            assert_eq!(parse_error_kind(&pair), ErrorKind::ArgumentConflict);
        }
    }
}

#[test]
fn update_server_accepts_partial_fields_and_repeated_clears() {
    let parsed = Cli::try_parse_from([
        "bzr",
        "config",
        "update-server",
        "test",
        "--email",
        "new@example.test",
        "--clear",
        "credentials",
        "--clear",
        "tls-insecure-acknowledged",
    ]);
    assert!(parsed.is_ok(), "partial update grammar must parse");
}

#[test]
fn update_server_pin_preview_accepts_no_input_without_url() {
    assert!(Cli::try_parse_from([
        "bzr",
        "--no-input",
        "--dry-run",
        "config",
        "update-server",
        "test",
        "--tls-pin-now",
    ])
    .is_ok());
}

#[test]
fn update_server_rejects_multiple_new_credentials_and_tls_modes() {
    for flags in [
        ["--api-key", "synthetic", "--api-key-env", "SYNTHETIC_KEY"],
        ["--tls-ca-cert", "ca.pem", "--tls-pin-sha256", "synthetic"],
    ] {
        let args = ["bzr", "config", "update-server", "test"];
        let error = Cli::try_parse_from(args.into_iter().chain(flags))
            .err()
            .unwrap();
        assert_eq!(error.kind(), ErrorKind::ArgumentConflict);
    }
}

#[test]
fn update_server_rejects_unknown_clear_names() {
    let error = Cli::try_parse_from([
        "bzr",
        "config",
        "update-server",
        "test",
        "--clear",
        "api_key",
    ])
    .err()
    .unwrap();
    assert_eq!(error.kind(), ErrorKind::InvalidValue);
}
