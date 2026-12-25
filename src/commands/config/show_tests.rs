#![expect(clippy::unwrap_used)]

//! Direct tests for the `config show` leaf. Read-only, local-only command.

use std::path::Path;

use crate::cli::ConfigAction;
use crate::commands::config::execute;
use crate::commands::runtime::invocation::CommandContext;
use crate::test_helpers::{
    run_cli_at, run_config_action_json_at, seed_inline_server_at, setup_empty_isolated_env,
    write_config_to, CapturedIo,
};
use crate::types::output::OutputFormat;
use crate::types::transport::AuthMethod;

/// A command context pinned to an explicit config path, so config resolution
/// never consults `XDG_CONFIG_HOME` and the test needs no `ENV_LOCK`
/// (ADR-0002).
fn ctx_at(config_path: &Path, format: OutputFormat) -> CommandContext {
    CommandContext::new(None, format, None)
        .with_config_path_override(Some(config_path.to_path_buf()))
}

#[tokio::test]
async fn show_json_includes_populated_server_details() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    let mut io = CapturedIo::new();
    execute(
        &ConfigAction::SetServer {
            name: "prod".into(),
            url: "https://prod.example.com".into(),
            api_key: Some("abcdef1234567890".into()),
            api_key_env: None,
            api_key_command: None,
            email: Some("admin@example.com".into()),
            auth_method: Some(AuthMethod::Header),
            tls_insecure: true,
            tls_insecure_acknowledged: false,
            tls_ca_cert: None,
            tls_pin_sha256: None,
            tls_pin_now: false,
            tls_pin_clear: false,
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut io.writers(),
    )
    .await
    .unwrap();

    let parsed = run_config_action_json_at(
        &config_path,
        ConfigAction::Show {
            projection: crate::cli::ProjectionArgs::default(),
        },
    )
    .await;
    assert_eq!(parsed["default_server"], "prod");
    assert_eq!(parsed["servers"]["prod"]["url"], "https://prod.example.com");
    assert_eq!(parsed["servers"]["prod"]["email"], "admin@example.com");
    assert_eq!(parsed["servers"]["prod"]["auth_method"], "header");
    assert_eq!(parsed["servers"]["prod"]["tls_insecure"], true);
    assert_eq!(parsed["servers"]["prod"]["api_key"], "***");
    assert_eq!(parsed["servers"]["prod"]["api_key_source"], "inline");
}

#[tokio::test]
async fn show_empty_config_json_has_no_servers() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    let parsed = run_config_action_json_at(
        &config_path,
        ConfigAction::Show {
            projection: crate::cli::ProjectionArgs::default(),
        },
    )
    .await;
    assert!(parsed["default_server"].is_null());
    assert!(
        parsed["servers"]
            .as_object()
            .is_none_or(serde_json::Map::is_empty),
        "expected no servers in an empty config: {parsed}"
    );
}

#[tokio::test]
async fn show_empty_config_table_reports_no_servers() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    let mut io = CapturedIo::new();
    execute(
        &ConfigAction::Show {
            projection: crate::cli::ProjectionArgs::default(),
        },
        &ctx_at(&config_path, OutputFormat::Table),
        &mut io.writers(),
    )
    .await
    .unwrap();

    let out = io.out_str();
    assert!(out.contains("Config file:"));
    assert!(out.contains("No servers configured."));
}

#[tokio::test]
async fn show_table_lists_configured_server() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    seed_inline_server_at(
        &config_path,
        "prod",
        "https://prod.example.com",
        "abcdef1234567890",
    )
    .await;

    let mut io = CapturedIo::new();
    execute(
        &ConfigAction::Show {
            projection: crate::cli::ProjectionArgs::default(),
        },
        &ctx_at(&config_path, OutputFormat::Table),
        &mut io.writers(),
    )
    .await
    .unwrap();

    let out = io.out_str();
    assert!(out.contains("Default server: prod"));
    assert!(out.contains("https://prod.example.com"));
    assert!(out
        .lines()
        .any(|line| line.split_whitespace().eq(["API", "Key", "***"])));
}

// ── --fields / --exclude-fields (#1468) ──────────────────────────────

const SECRETS: &str = r#"
default_server = "inline"
[servers.inline]
url = "https://one.example"
api_key = "inline-secret"
[servers.login]
url = "https://two.example"
token = "token-secret"
"#;

async fn show(config: &str, format: OutputFormat, flags: &[&str]) -> (String, String, i32) {
    let (tmp, _) = setup_empty_isolated_env();
    let args = [&["config", "show"], flags].concat();
    run_cli_at(&write_config_to(&tmp, config), format, &args).await
}

#[tokio::test]
async fn show_default_bytes() {
    let (tmp, _) = setup_empty_isolated_env();
    let path = write_config_to(&tmp, "[servers.a]\nurl = \"https://a.example\"\n");
    let file = serde_json::to_string(path.to_str().unwrap()).unwrap();
    let expected = format!(
        r#"{{"config_file":{file},"default_server":null,"servers":{{"a":{{"url":"https://a.example","email":null,"api_key":"none","api_key_source":"none"}}}}}}"#
    );
    let (out, _, _) = run_cli_at(&path, OutputFormat::Ndjson, &["config", "show"]).await;
    assert_eq!(out, format!("{expected}\n"));
    let version = crate::output::SCHEMA_VERSION;
    let envelope = format!(r#"{{"schema_version":"{version}","data":{expected}}}"#);
    let envelope: serde_json::Value = serde_json::from_str(&envelope).unwrap();
    let (out, _, _) = run_cli_at(&path, OutputFormat::Json, &["config", "show"]).await;
    assert_eq!(out, format!("{envelope:#}\n"));
}

#[tokio::test]
async fn show_selection_projects_and_keeps_secrets_masked() {
    let default_only = serde_json::json!({"default_server": "inline"});
    let servers_only = serde_json::json!({"servers": {
        "inline": {"url": "https://one.example", "email": null, "api_key": "***", "api_key_source": "inline"},
        "login": {"url": "https://two.example", "email": null, "api_key": "***", "api_key_source": "token"},
    }});
    for (flags, expected) in [
        (["--fields", "default_server"], &default_only),
        (["--exclude-fields", "config_file,servers"], &default_only),
        (["--fields", "servers"], &servers_only),
        (
            ["--exclude-fields", "default_server,config_file"],
            &servers_only,
        ),
    ] {
        let (json, err, exit) = show(SECRETS, OutputFormat::Json, &flags).await;
        assert_eq!((exit, err.as_str()), (0, ""));
        assert_eq!(&crate::test_helpers::json_envelope_data(&json), expected);
        let (ndjson, _, _) = show(SECRETS, OutputFormat::Ndjson, &flags).await;
        assert_eq!(ndjson.lines().count(), 1);
        let line: serde_json::Value = serde_json::from_str(&ndjson).unwrap();
        assert_eq!(&line, expected);
        assert!(!(json + &ndjson).contains("-secret"));
    }
}

/// The config is malformed, so exit 7 shows that the selection is checked first.
#[tokio::test]
async fn show_selection_rejected_before_config_is_read() {
    for flags in [
        &["--fields", "nope"][..],
        // Keys inside a server cannot be selected.
        &["--fields", "url"],
        &["--exclude-fields", "api_key"],
        &["--exclude-fields", "config_file,default_server,servers"],
        &["--fields", "servers", "--exclude-fields", "servers"],
    ] {
        for format in [OutputFormat::Json, OutputFormat::Ndjson] {
            let (out, _, exit) = show("not toml", format, flags).await;
            assert_eq!((exit, out.as_str()), (7, ""), "{flags:?}");
        }
    }
}

#[tokio::test]
async fn show_selection_table_warns_and_is_ignored() {
    let (tmp, _) = setup_empty_isolated_env();
    let path = write_config_to(&tmp, SECRETS);
    let (plain, _, _) = run_cli_at(&path, OutputFormat::Table, &["config", "show"]).await;
    let args = ["config", "show", "--fields", "default_server"];
    let (out, err, exit) = run_cli_at(&path, OutputFormat::Table, &args).await;
    assert_eq!((exit, out), (0, plain));
    assert_eq!(err.lines().count(), 1, "{err}");
    assert!(err.contains("ignoring for table output"));
}
