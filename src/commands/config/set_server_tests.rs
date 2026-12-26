#![expect(clippy::unwrap_used)]

//! Direct tests for the `config set-server` leaf. Local-only command: no
//! network client is constructed, so these never start a mock server.

use crate::cli::ConfigAction;
use crate::commands::config::execute;
use crate::commands::runtime::invocation::CommandContext;
use crate::config::ServerConfig;
use crate::test_helpers::{
    load_config_at, seed_inline_server_at, setup_empty_isolated_env,
    update_config_without_validation_at, CapturedIo,
};
use crate::types::output::OutputFormat;
use crate::types::transport::AuthMethod;

use std::path::Path;

/// A command context pinned to an explicit config path, so config resolution
/// never consults `XDG_CONFIG_HOME` and the test needs no `ENV_LOCK`
/// (ADR-0002).
fn ctx_at(config_path: &Path, format: OutputFormat) -> CommandContext {
    CommandContext::new(None, format, None)
        .with_config_path_override(Some(config_path.to_path_buf()))
}

/// Owned, all-defaulted view of the `SetServer` operands so each test can
/// override only the fields it cares about via `..Default::default()` (the
/// enum variant itself does not support record-update syntax).
#[expect(
    clippy::struct_excessive_bools,
    reason = "mirrors the independent set-server CLI switches"
)]
#[derive(Default)]
struct Sv {
    name: String,
    url: String,
    api_key: Option<String>,
    api_key_env: Option<String>,
    api_key_command: Option<String>,
    email: Option<String>,
    auth_method: Option<AuthMethod>,
    tls_insecure: bool,
    tls_insecure_acknowledged: bool,
    tls_pin_sha256: Option<String>,
    tls_pin_now: bool,
    tls_pin_clear: bool,
}

impl Sv {
    fn new(name: &str, url: &str) -> Self {
        Self {
            name: name.into(),
            url: url.into(),
            ..Self::default()
        }
    }

    fn into_action(self) -> ConfigAction {
        ConfigAction::SetServer {
            name: self.name,
            url: self.url,
            api_key: self.api_key,
            api_key_env: self.api_key_env,
            api_key_command: self.api_key_command,
            email: self.email,
            auth_method: self.auth_method,
            tls_insecure: self.tls_insecure,
            tls_insecure_acknowledged: self.tls_insecure_acknowledged,
            tls_ca_cert: None,
            tls_pin_sha256: self.tls_pin_sha256,
            tls_pin_now: self.tls_pin_now,
            tls_pin_clear: self.tls_pin_clear,
        }
    }
}

#[tokio::test]
async fn first_set_server_auto_sets_default() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    let mut io = CapturedIo::new();
    let action = Sv {
        api_key: Some("first-key-1234567890".into()),
        ..Sv::new("first", "https://first.example.com")
    }
    .into_action();
    execute(
        &action,
        &ctx_at(&config_path, OutputFormat::Json),
        &mut io.writers(),
    )
    .await
    .unwrap();

    let config = load_config_at(&config_path);
    assert_eq!(config.default_server.as_deref(), Some("first"));
    assert!(config.servers.contains_key("first"));

    // The first server set must report `is_default: true` and `created`,
    // since there was no prior default to take precedence.
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(parsed["is_default"], true);
    assert_eq!(parsed["action"], "created");
}

#[tokio::test]
async fn second_set_server_does_not_override_default() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    seed_inline_server_at(
        &config_path,
        "first",
        "https://first.example.com",
        "first-key-1234567890",
    )
    .await;
    seed_inline_server_at(
        &config_path,
        "second",
        "https://second.example.com",
        "second-key-1234567890",
    )
    .await;

    let config = load_config_at(&config_path);
    assert_eq!(
        config.default_server.as_deref(),
        Some("first"),
        "second server should not override existing default"
    );
    assert_eq!(config.servers.len(), 2);
}

#[tokio::test]
async fn set_server_update_preserves_existing_default() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    for (name, url) in [
        ("first", "https://first.example.com"),
        ("second", "https://second.example.com"),
    ] {
        seed_inline_server_at(&config_path, name, url, &format!("{name}-key-1234567890")).await;
    }

    let mut io = CapturedIo::new();
    let action = Sv {
        api_key: Some("updated-key-1234567890".into()),
        email: Some("ops@example.com".into()),
        auth_method: Some(AuthMethod::QueryParam),
        tls_insecure: true,
        ..Sv::new("second", "https://updated.example.com")
    }
    .into_action();
    execute(
        &action,
        &ctx_at(&config_path, OutputFormat::Json),
        &mut io.writers(),
    )
    .await
    .unwrap();

    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(parsed["name"], "second");
    assert_eq!(parsed["action"], "updated");

    let config = load_config_at(&config_path);
    assert_eq!(config.default_server.as_deref(), Some("first"));
    let server = &config.servers["second"];
    assert_eq!(server.url, "https://updated.example.com");
    assert_eq!(server.email.as_deref(), Some("ops@example.com"));
    assert_eq!(server.auth_method, Some(AuthMethod::QueryParam));
    // An explicit --auth-method is a deliberate pin, stamped so that no later
    // connect re-detects over it (ADR-0066).
    assert_eq!(
        server.auth_method_source.as_deref(),
        Some(crate::config::AUTH_METHOD_SOURCE_PINNED)
    );
    assert!(server.auth_method_is_trusted());
    assert!(server.tls_insecure);
}

#[tokio::test]
async fn set_server_without_auth_method_leaves_the_provenance_stamp_unset() {
    // Without the flag there is no pin to record, and no detection has run, so
    // the entry must stay unstamped and let the first connect detect and stamp.
    let (_tmp, config_path) = setup_empty_isolated_env();
    seed_inline_server_at(
        &config_path,
        "plain",
        "https://plain.example.com",
        "plain-key-1234567890",
    )
    .await;

    let server = &load_config_at(&config_path).servers["plain"];
    assert_eq!(server.auth_method, None);
    assert_eq!(server.auth_method_source, None);
    assert!(!server.auth_method_is_trusted());
}

#[tokio::test]
async fn set_server_with_env_var_persists_env_source() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    let mut io = CapturedIo::new();
    let action = Sv {
        api_key_env: Some("BZR_API_KEY".into()),
        ..Sv::new("prod", "https://prod.example.com")
    }
    .into_action();
    execute(
        &action,
        &ctx_at(&config_path, OutputFormat::Json),
        &mut io.writers(),
    )
    .await
    .unwrap();

    let config = load_config_at(&config_path);
    let server = &config.servers["prod"];
    assert_eq!(server.api_key, None);
    assert_eq!(server.api_key_env.as_deref(), Some("BZR_API_KEY"));
}

#[tokio::test]
async fn set_server_allows_url_without_api_key_source() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    let mut io = CapturedIo::new();
    let result = execute(
        &Sv::new("public", "https://public.example.com").into_action(),
        &ctx_at(&config_path, OutputFormat::Json),
        &mut io.writers(),
    )
    .await;

    assert!(result.is_ok(), "set-server failed: {result:?}");
    let config = load_config_at(&config_path);
    let server = &config.servers["public"];
    assert!(server.api_key.is_none());
    assert!(server.api_key_env.is_none());
    assert!(server.api_key_keyring.is_none());
    assert!(server.credential_source().unwrap().is_none());
}

#[tokio::test]
async fn set_server_rejects_both_api_key_and_env() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    let mut io = CapturedIo::new();
    let action = Sv {
        api_key: Some("inline-secret".into()),
        api_key_env: Some("BZR_API_KEY".into()),
        ..Sv::new("dual", "https://dual.example.com")
    }
    .into_action();
    let result = execute(
        &action,
        &ctx_at(&config_path, OutputFormat::Json),
        &mut io.writers(),
    )
    .await;

    let err = result.unwrap_err();
    assert!(matches!(
        err,
        crate::error::BzrError::InputValidation { .. }
    ));
    assert!(err.to_string().contains("at most one"));
    // Nothing was written for the rejected server.
    assert!(!config_path.exists() || !load_config_at(&config_path).servers.contains_key("dual"));
}

#[tokio::test]
async fn set_server_table_output_reports_human_summary() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    let mut io = CapturedIo::new();
    let action = Sv {
        api_key: Some("inline-secret-key".into()),
        ..Sv::new("prod", "https://prod.example.com")
    }
    .into_action();
    execute(
        &action,
        &ctx_at(&config_path, OutputFormat::Table),
        &mut io.writers(),
    )
    .await
    .unwrap();

    let out = io.out_str();
    assert!(out.contains("Server 'prod' configured at https://prod.example.com"));
    assert!(out.contains("Set as default server."));
    assert!(out.contains("API key source: inline config value"));
    assert!(out.contains("Config file:"));
}

#[tokio::test]
async fn set_server_tls_pin_clear_missing_server_errors() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    let mut io = CapturedIo::new();
    let action = Sv {
        tls_pin_clear: true,
        ..Sv::new("ghost", "https://ghost.example.com")
    }
    .into_action();
    let result = execute(
        &action,
        &ctx_at(&config_path, OutputFormat::Json),
        &mut io.writers(),
    )
    .await;

    let err = result.unwrap_err();
    assert!(matches!(err, crate::error::BzrError::Config(_)));
    assert!(err.to_string().contains("nothing to clear"));
}

#[tokio::test]
async fn set_server_tls_pin_clear_removes_pin_fields() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    // Seed a server that already carries a certificate pin, bypassing the
    // interactive `--tls-pin-now` probe.
    update_config_without_validation_at(&config_path, |config| {
        config.servers.insert(
            "pinned".into(),
            ServerConfig {
                url: "https://pinned.example.com".into(),
                api_key: Some("inline-secret-key".into()),
                tls_pin_sha256: Some("AA:BB:CC".into()),
                tls_pin_issuer: Some("CN=Example".into()),
                ..ServerConfig::default()
            },
        );
        config.default_server = Some("pinned".into());
        Ok(())
    })
    .unwrap();

    let mut io = CapturedIo::new();
    let action = Sv {
        tls_pin_clear: true,
        ..Sv::new("pinned", "https://pinned.example.com")
    }
    .into_action();
    execute(
        &action,
        &ctx_at(&config_path, OutputFormat::Table),
        &mut io.writers(),
    )
    .await
    .unwrap();

    assert!(io
        .err_str()
        .contains("Certificate pin cleared for server 'pinned'."));
    let server = &load_config_at(&config_path).servers["pinned"];
    assert!(server.tls_pin_sha256.is_none());
    assert!(server.tls_pin_issuer.is_none());
}

#[tokio::test]
async fn tls_insecure_acknowledgment_replacement() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    seed_inline_server_at(&config_path, "other", "https://example.org", "other-key").await;
    for acknowledged in [true, false] {
        let action = Sv {
            tls_insecure: true,
            tls_insecure_acknowledged: acknowledged,
            api_key: Some("test-key".into()),
            ..Sv::new("test", "https://example.com")
        }
        .into_action();
        execute(
            &action,
            &ctx_at(&config_path, OutputFormat::Json),
            &mut CapturedIo::new().writers(),
        )
        .await
        .unwrap();
        let config = load_config_at(&config_path);
        assert_eq!(
            config.servers["test"].tls_insecure_acknowledged,
            acknowledged
        );
        assert!(config.servers["test"].tls_insecure);
        assert_eq!(config.servers["test"].api_key.as_deref(), Some("test-key"));
        assert_eq!(
            config.servers["other"].api_key.as_deref(),
            Some("other-key")
        );
        assert!(!config.servers["other"].tls_insecure_acknowledged);
    }
    let before = std::fs::read(&config_path).unwrap();
    let invalid = Sv {
        tls_insecure_acknowledged: true,
        ..Sv::new("test", "https://example.com")
    }
    .into_action();
    let err = execute(
        &invalid,
        &ctx_at(&config_path, OutputFormat::Json),
        &mut CapturedIo::new().writers(),
    )
    .await
    .unwrap_err();
    assert!(err.to_string().contains("requires tls_insecure"));
    assert_eq!(std::fs::read(&config_path).unwrap(), before);
}

#[tokio::test]
async fn credential_command_set_show_and_migration_are_passive() {
    let (_tmp, path) = setup_empty_isolated_env();
    let ctx = ctx_at(&path, OutputFormat::Json);
    let argv = r#"["never-execute-bzr-fixture","--value","two words",""]"#;
    let action = Sv {
        api_key_command: Some(argv.into()),
        ..Sv::new("work", "https://example.test")
    }
    .into_action();
    let mut io = CapturedIo::new();
    execute(&action, &ctx, &mut io.writers()).await.unwrap();
    let saved = load_config_at(&path);
    assert_eq!(
        saved.servers["work"].api_key_command.as_ref().unwrap()[3],
        ""
    );
    let mut io = CapturedIo::new();
    execute(
        &ConfigAction::Show {
            projection: crate::cli::ProjectionArgs::default(),
        },
        &ctx,
        &mut io.writers(),
    )
    .await
    .unwrap();
    assert!(io.out_str().contains("never-execute-bzr-fixture"));
    let show: serde_json::Value = serde_json::from_str(io.out_str()).unwrap();
    assert_eq!(show["data"]["servers"]["work"]["api_key_source"], "command");
    let migration = ConfigAction::MigrateToKeyring {
        name: "work".into(),
        service: None,
        account: None,
    };
    let err = execute(&migration, &ctx.with_assume_yes(true), &mut io.writers())
        .await
        .unwrap_err();
    assert!(err.to_string().contains("dynamic api_key_command"));
}

#[tokio::test]
async fn credential_command_invalid_json_does_not_create_server() {
    let (_tmp, path) = setup_empty_isolated_env();
    let action = Sv {
        api_key_command: Some("invalid".into()),
        ..Sv::new("work", "https://example.test")
    }
    .into_action();
    let mut io = CapturedIo::new();
    let err = execute(
        &action,
        &ctx_at(&path, OutputFormat::Json),
        &mut io.writers(),
    )
    .await
    .unwrap_err();
    assert!(err.to_string().contains("JSON array of strings"));
    assert!(!path.exists());
}

#[tokio::test]
async fn set_server_refuses_logins_before_saving() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    for tls_pin_now in [false, true] {
        let mut io = CapturedIo::new();
        let action = Sv {
            tls_pin_now,
            ..Sv::new("x", "https://https://USR:PWD@x.example.test")
        }
        .into_action();
        let error = execute(
            &action,
            &ctx_at(&config_path, OutputFormat::Json),
            &mut io.writers(),
        )
        .await
        .unwrap_err();
        assert_eq!(error.exit_code(), 7);
        assert!(error.to_string().contains("must not contain credentials"));
        assert!(!load_config_at(&config_path).servers.contains_key("x"));
    }
}

#[tokio::test]
async fn set_server_saves_a_query_and_only_marks_it_in_output() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    let url = "https://x.example.test/?token=SEC#SEC";
    for format in [OutputFormat::Table, OutputFormat::Json] {
        let mut io = CapturedIo::new();
        execute(
            &Sv::new("x", url).into_action(),
            &ctx_at(&config_path, format),
            &mut io.writers(),
        )
        .await
        .unwrap();
        let shown = io.out_str();
        assert!(shown.contains("https://x.example.test/?...#..."), "{shown}");
        assert!(!shown.contains("SEC"), "{shown}");
        assert_eq!(load_config_at(&config_path).servers["x"].url, url);
    }
}
