#![expect(clippy::disallowed_methods, clippy::unwrap_used)]

use clap::Parser;
use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::sync::Arc;
use std::time::{Duration, Instant};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::test_helpers::dispatch;
use crate::test_helpers::{setup_isolated_env, write_config_to};
use crate::types::OutputFormat;

/// Parse a CLI invocation that selects config by explicit `--config <path>`
/// (after the `bzr` arg0), so dispatch resolves config without `XDG_CONFIG_HOME`
/// and the test needs no `ENV_LOCK`. `args` are the post-`bzr` arguments.
fn cli_with_config(config_path: &std::path::Path, args: &[&str]) -> cli::Cli {
    let config = config_path.to_string_lossy();
    let mut argv = vec!["bzr", "--config", config.as_ref()];
    argv.extend_from_slice(args);
    cli::Cli::try_parse_from(argv).unwrap()
}

#[tokio::test]
async fn dispatch_clears_stale_redaction_key_at_entry() {
    let _guard = crate::bugzilla_auth::active_api_key_test_guard(Some("STALEKEY"));
    let cli = cli::Cli::try_parse_from(["bzr", "--dry-run", "whoami"]).unwrap();
    let mut io = crate::test_helpers::CapturedIo::new();

    let err = dispatch(&cli, OutputFormat::Json, &mut io.writers())
        .await
        .unwrap_err();

    assert!(err.to_string().contains("--dry-run is only supported"));
    assert_eq!(crate::bugzilla_auth::redact_api_key("STALEKEY"), "STALEKEY");
}

#[tokio::test]
async fn dispatch_clears_active_redaction_key_on_success() {
    let _guard = crate::bugzilla_auth::active_api_key_test_guard(None);
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": 1,
            "name": "admin@example.com",
            "real_name": "Admin User"
        })))
        .mount(&mock)
        .await;
    let cli = cli_with_config(&config_path, &["--server", "test", "--json", "whoami"]);
    let mut io = crate::test_helpers::CapturedIo::new();

    dispatch(&cli, OutputFormat::Json, &mut io.writers())
        .await
        .unwrap();

    assert_eq!(crate::bugzilla_auth::redact_api_key("test-key"), "test-key");
}

#[tokio::test]
async fn dispatch_discarded_error_releases_credential_without_formatting() {
    let _guard = crate::bugzilla_auth::active_api_key_test_guard(None);
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42"))
        .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
            "error": true, "code": 32000, "message": "invalid test-key"
        })))
        .mount(&mock)
        .await;
    let cli = cli_with_config(&config_path, &["--server", "test", "bug", "view", "42"]);
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = dispatch(&cli, OutputFormat::Json, &mut io.writers()).await;
    assert!(result.is_err());
    drop(result);
    assert_eq!(crate::bugzilla_auth::redact_api_key("test-key"), "test-key");
}

#[tokio::test]
async fn dispatch_cancellation_releases_registered_credential() {
    use std::future::Future as _;
    use std::task::{Context, Poll, Waker};

    let _guard = crate::bugzilla_auth::active_api_key_test_guard(None);
    let (_mock, _tmp, config_path) = setup_isolated_env().await;
    let cli = cli_with_config(&config_path, &["--server", "test", "bug", "view", "42"]);
    let mut io = crate::test_helpers::CapturedIo::new();
    let mut writers = io.writers();
    let mut dispatch = Box::pin(dispatch(&cli, OutputFormat::Json, &mut writers));
    let mut context = Context::from_waker(Waker::noop());
    assert!(matches!(
        dispatch.as_mut().poll(&mut context),
        Poll::Pending
    ));
    assert_eq!(
        crate::bugzilla_auth::redact_api_key("test-key"),
        "[REDACTED]"
    );
    drop(dispatch);
    assert_eq!(crate::bugzilla_auth::redact_api_key("test-key"), "test-key");
}

#[tokio::test]
async fn dispatch_whoami_defaults_to_show_action() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": 1,
            "name": "admin@example.com",
            "real_name": "Admin User"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let cli = cli_with_config(&config_path, &["--server", "test", "--json", "whoami"]);
    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = dispatch(&cli, OutputFormat::Json, &mut __io.writers()).await;
    let output = __io.out_str().to_string();
    assert!(result.is_ok(), "dispatch failed: {result:?}");

    let parsed = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["name"], "admin@example.com");
}

#[tokio::test]
async fn dispatch_routes_local_query_commands() {
    let (_mock, _tmp, config_path) = setup_isolated_env().await;

    let cli = cli_with_config(
        &config_path,
        &[
            "--json",
            "query",
            "save",
            "firefox-new",
            "--product",
            "Firefox",
        ],
    );
    let mut __io2 = crate::test_helpers::CapturedIo::new();
    let result = dispatch(&cli, OutputFormat::Json, &mut __io2.writers()).await;
    let output = __io2.out_str().to_string();
    assert!(result.is_ok(), "dispatch failed: {result:?}");

    let parsed = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["name"], "firefox-new");
    assert_eq!(parsed["action"], "saved");
}

#[tokio::test]
async fn dispatch_applies_config_flag_without_global_override() {
    // Retains ENV_LOCK (ADR-0002): this test asserts that `--config` wins over
    // `XDG_CONFIG_HOME`, so setting both *is* the subject and there is no
    // explicit-path-only form of it. The lock orders this test against the
    // other ENV_LOCK participants; std's own env lock orders these writes
    // against every `std::env` reader.
    let _lock = ENV_LOCK.lock().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let xdg_home = tmp.path().join("xdg");
    let explicit_dir = tmp.path().join("explicit");
    std::fs::create_dir_all(&explicit_dir).unwrap();
    let explicit_config = explicit_dir.join("config.toml");
    std::fs::write(
        &explicit_config,
        r#"
default_server = "alternate"

[servers.alternate]
url = "https://bugzilla.example.test"
api_key = "secret"
"#,
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        std::fs::set_permissions(&explicit_dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::set_permissions(&explicit_config, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    // SAFETY: ordered against the other ENV_LOCK participants by the guard at
    // the top of this test, and against every `std::env` reader by std's own
    // env lock. No libc-side reader of these two variables runs in this
    // process.
    unsafe {
        std::env::remove_var("BZR_CONFIG");
        std::env::set_var("XDG_CONFIG_HOME", xdg_home);
    };

    let config_arg = explicit_config.to_string_lossy().into_owned();
    let cli = cli::Cli::try_parse_from([
        "bzr",
        "--config",
        config_arg.as_str(),
        "--json",
        "config",
        "show",
    ])
    .unwrap();
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = dispatch(&cli, OutputFormat::Json, &mut io.writers()).await;
    let output = io.out_str().to_string();

    assert!(result.is_ok(), "dispatch failed: {result:?}");
    let parsed = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["config_file"], explicit_config.display().to_string());
    assert_eq!(parsed["default_server"], "alternate");
    assert_eq!(
        parsed["servers"]["alternate"]["url"],
        "https://bugzilla.example.test"
    );
}

#[tokio::test]
async fn dispatch_rejects_dry_run_on_unsupported_command() {
    let (_mock, _tmp, config_path) = setup_isolated_env().await;

    // --dry-run on a non-mutation command is rejected before any network I/O,
    // so a silently-ignored preview can never turn into a real write.
    let cli = cli_with_config(&config_path, &["--server", "test", "--dry-run", "whoami"]);
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = dispatch(&cli, OutputFormat::Json, &mut io.writers()).await;

    let err = result.unwrap_err();
    assert_eq!(err.error_type(), "input");
    let msg = err.to_string();
    assert!(msg.contains("--dry-run"));
}

#[tokio::test]
async fn dispatch_allows_dry_run_on_bug_update() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("PUT"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&mock)
        .await;

    let cli = cli_with_config(
        &config_path,
        &[
            "--server",
            "test",
            "--json",
            "--dry-run",
            "bug",
            "update",
            "5",
            "--status",
            "RESOLVED",
        ],
    );
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = dispatch(&cli, OutputFormat::Json, &mut io.writers()).await;
    let output = io.out_str().to_string();

    assert!(result.is_ok(), "dry-run dispatch failed: {result:?}");
    let parsed = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["action"], "dry-run");
    assert_eq!(parsed["ids"], serde_json::json!([5]));
}

#[tokio::test]
async fn dispatch_allows_dry_run_on_admin_create() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&mock)
        .await;

    let cli = cli_with_config(
        &config_path,
        &[
            "--server",
            "test",
            "--json",
            "--dry-run",
            "product",
            "create",
            "--name",
            "DryRun",
            "--description",
            "Preview",
        ],
    );
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = dispatch(&cli, OutputFormat::Json, &mut io.writers()).await;
    let output = io.out_str().to_string();

    assert!(result.is_ok(), "dry-run dispatch failed: {result:?}");
    let parsed = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["resource"], "product");
    assert_eq!(parsed["action"], "dry-run");
}

#[tokio::test]
async fn dispatch_allows_credentialless_dry_run_before_connect() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_public_config(&tmp, &mock.uri());

    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&mock)
        .await;

    let cli = cli_with_config(
        &config_path,
        &[
            "--server",
            "public",
            "--json",
            "--dry-run",
            "product",
            "create",
            "--name",
            "DryRun",
            "--description",
            "Preview",
        ],
    );
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = dispatch(&cli, OutputFormat::Json, &mut io.writers()).await;
    let output = io.out_str().to_string();

    assert!(result.is_ok(), "credentialless dry-run failed: {result:?}");
    let parsed = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["resource"], "product");
    assert_eq!(parsed["action"], "dry-run");
}

#[tokio::test]
async fn dispatch_validates_mutation_args_before_credentials() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_public_config(&tmp, &mock.uri());
    let json_path = tmp.path().join("product.json");
    std::fs::write(&json_path, "{}").unwrap();
    let json_arg = json_path.to_string_lossy().into_owned();

    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&mock)
        .await;

    let cli = cli_with_config(
        &config_path,
        &[
            "--server",
            "public",
            "product",
            "create",
            "--from-json",
            json_arg.as_str(),
        ],
    );
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = dispatch(&cli, OutputFormat::Json, &mut io.writers()).await;

    let err = result.unwrap_err();
    assert_eq!(err.error_type(), "input");
    let msg = err.to_string();
    assert!(msg.contains("'name' is required"));
}

#[tokio::test]
async fn dispatch_rejects_dry_run_on_template_save() {
    let (_mock, _tmp, config_path) = setup_isolated_env().await;

    let cli = cli_with_config(
        &config_path,
        &[
            "--server",
            "test",
            "--dry-run",
            "template",
            "save",
            "triage",
            "--product",
            "P",
        ],
    );
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = dispatch(&cli, OutputFormat::Json, &mut io.writers()).await;

    let err = result.unwrap_err();
    assert_eq!(err.error_type(), "input");
    let msg = err.to_string();
    assert!(
        msg.contains("product create")
            && msg.contains("group create")
            && msg.contains("group update")
    );
}

#[test]
fn command_capabilities_cover_each_admin_write_arm() {
    // A write under each top-level command must require credentials. Deleting
    // any command capability arm would drop it to anonymous and let the write
    // run unauthenticated. One write per command pins its arm.
    let cases: &[&[&str]] = &[
        &["bzr", "attachment", "update", "67890", "--summary", "x"],
        &[
            "bzr",
            "product",
            "create",
            "--name",
            "P",
            "--description",
            "d",
        ],
        &[
            "bzr",
            "component",
            "create",
            "--product",
            "P",
            "--name",
            "C",
            "--description",
            "d",
            "--default-assignee",
            "dev@example.com",
        ],
        &[
            "bzr",
            "user",
            "create",
            "--email",
            "a@b.c",
            "--full-name",
            "Alice",
        ],
        &[
            "bzr",
            "group",
            "create",
            "--name",
            "G",
            "--description",
            "d",
        ],
    ];
    for argv in cases {
        let cli = cli::Cli::try_parse_from(*argv).unwrap();
        let capabilities = command_capabilities(&cli.command);
        assert!(
            capabilities.credential_requirement().is_some(),
            "{argv:?} is a write and must require credentials"
        );
    }
}

#[test]
fn command_capabilities_cover_each_explicit_anonymous_top_level_arm() {
    let cases: &[&[&str]] = &[
        &["bzr", "config", "show"],
        &["bzr", "field", "aliases"],
        &["bzr", "server", "info"],
        &["bzr", "classification", "list"],
        &["bzr", "template", "list"],
        &["bzr", "query", "list"],
        &["bzr", "completion", "bash"],
        &["bzr", "schema"],
        &["bzr", "skills", "list"],
    ];
    for argv in cases {
        let cli = cli::Cli::try_parse_from(*argv).unwrap();
        let capabilities = command_capabilities(&cli.command);
        assert!(
            capabilities.credential_requirement().is_none(),
            "{argv:?} is intentionally anonymous"
        );
        assert!(
            !capabilities.supports_dry_run(),
            "{argv:?} should not accept global --dry-run"
        );
    }
}

#[test]
fn dry_run_inventory_matches_dispatch_help_and_refusal() {
    use clap::CommandFactory as _;
    use std::collections::BTreeSet;

    let fixtures = [
        "bug create",
        "bug update 1",
        "bug undo saved.jsonl",
        "bug clone 1",
        "bug resolve 1",
        "bug close 1",
        "bug reopen 1",
        "bug dup 1 2",
        "bug tag 1 --add t",
        "comment add 1 --body b",
        "comment tag 1 --add t",
        "attachment upload 1 f",
        "attachment update 1 --obsolete",
        "group add-user --group G --user a@b.c",
        "group remove-user --group G --user a@b.c",
        "bug external-bug add 1 --tracker 7 --external-id e --status NEW --description test",
        "bug external-bug update 1 --tracker 7 --external-id e --status NEW --description test",
        "bug external-bug remove 1 --tracker 7 --external-id e",
        "product create --name P --description d",
        "product update P",
        "component create --product P --name C --description d --default-assignee a@b.c",
        "component update --product P --component C",
        "user create --email a@b.c --full-name A",
        "user update a@b.c",
        "group create --name G --description d",
        "group update G",
        "config update-server test --email new@example.test",
        "skills install --agent all --global",
    ];
    let mut supported = BTreeSet::new();
    for fixture in fixtures {
        let args = fixture.split_ascii_whitespace();
        let name = args.clone().take(2).collect::<Vec<_>>().join(" ");
        let cli = cli::Cli::try_parse_from(["bzr", "--dry-run"].into_iter().chain(args)).unwrap();
        let capabilities = command_capabilities(&cli.command);
        assert!(
            ensure_dry_run_supported(&cli, capabilities).is_ok(),
            "{fixture}"
        );
        let expected_credential =
            if ["config update-server", "skills install"].contains(&name.as_str()) {
                None
            } else {
                Some(name.as_str())
            };
        assert_eq!(capabilities.credential_requirement(), expected_credential);
        supported.insert(name);
    }

    let command = cli::Cli::command();
    let help = command
        .get_arguments()
        .find(|arg| arg.get_id() == "dry_run")
        .unwrap()
        .get_long_help()
        .unwrap()
        .to_string();
    let cli = cli::Cli::try_parse_from(["bzr", "--dry-run", "server", "info"]).unwrap();
    let refusal = ensure_dry_run_supported(&cli, command_capabilities(&cli.command))
        .unwrap_err()
        .to_string();
    for (text, prefix) in [
        (&help, "Supported commands: "),
        (&refusal, "only supported for "),
    ] {
        let (_, list) = text.split_once(prefix).unwrap();
        assert_eq!(
            list.split(", ").map(str::to_owned).collect::<BTreeSet<_>>(),
            supported
        );
    }
}

#[test]
fn ensure_dry_run_supported_covers_admin_create_arms() {
    // product/component/user/group create accept --dry-run. Deleting any command
    // capability arm would reject the preview with an InputValidation error.
    let cases: &[&[&str]] = &[
        &[
            "bzr",
            "--dry-run",
            "product",
            "create",
            "--name",
            "P",
            "--description",
            "d",
        ],
        &[
            "bzr",
            "--dry-run",
            "component",
            "create",
            "--product",
            "P",
            "--name",
            "C",
            "--description",
            "d",
            "--default-assignee",
            "dev@example.com",
        ],
        &[
            "bzr",
            "--dry-run",
            "user",
            "create",
            "--email",
            "a@b.c",
            "--full-name",
            "Alice",
        ],
        &[
            "bzr",
            "--dry-run",
            "group",
            "create",
            "--name",
            "G",
            "--description",
            "d",
        ],
    ];
    for argv in cases {
        let cli = cli::Cli::try_parse_from(*argv).unwrap();
        let capabilities = command_capabilities(&cli.command);
        assert!(
            ensure_dry_run_supported(&cli, capabilities).is_ok(),
            "{argv:?} must support --dry-run"
        );
    }
}

#[tokio::test]
async fn dispatch_rejects_write_without_credentials_before_network() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_public_config(&tmp, &mock.uri());

    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&mock)
        .await;

    let cli = cli_with_config(
        &config_path,
        &[
            "--server", "public", "comment", "add", "1", "--body", "test",
        ],
    );
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = dispatch(&cli, OutputFormat::Json, &mut io.writers()).await;

    let err = result.unwrap_err();
    assert_eq!(err.error_type(), "config");
    let msg = err.to_string();
    assert!(msg.contains("comment add") && msg.contains("credentials"));
}

#[tokio::test]
async fn dispatch_rejects_bug_my_without_credentials() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_public_config(&tmp, &mock.uri());

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&mock)
        .await;

    let cli = cli_with_config(&config_path, &["--server", "public", "bug", "my"]);
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = dispatch(&cli, OutputFormat::Json, &mut io.writers()).await;

    let err = result.unwrap_err();
    assert_eq!(err.error_type(), "config");
    let msg = err.to_string();
    assert!(msg.contains("bug my") && msg.contains("credentials"));
}

#[tokio::test]
async fn dispatch_rejects_whoami_without_credentials() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_public_config(&tmp, &mock.uri());

    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&mock)
        .await;

    let cli = cli_with_config(&config_path, &["--server", "public", "whoami"]);
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = dispatch(&cli, OutputFormat::Json, &mut io.writers()).await;

    let err = result.unwrap_err();
    assert_eq!(err.error_type(), "config");
    let msg = err.to_string();
    assert!(msg.contains("whoami") && msg.contains("credentials"));
}

#[tokio::test]
async fn dispatch_uses_current_invocation_context_for_validation_errors() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_public_config(&tmp, &mock.uri());

    let cli = cli_with_config(&config_path, &["--server", "public", "whoami"]);
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = dispatch(&cli, OutputFormat::Json, &mut io.writers()).await;

    let err = result.unwrap_err();
    assert_eq!(err.error_type(), "config");
    let msg = err.to_string();
    assert!(msg.contains("whoami") && msg.contains("credentials"));
}

#[tokio::test]
async fn dispatch_rejects_inline_write_without_api_key_env_before_network() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    // Inline --server-url errors at credential validation before any
    // connect/DNS, so no ENV_LOCK is needed. Point --config at an isolated
    // (nonexistent) path so resolution can never touch the developer's config.
    let config_path = tmp.path().join("bzr").join("config.toml");

    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&mock)
        .await;

    let uri = mock.uri();
    let cli = cli_with_config(
        &config_path,
        &[
            "--server-url",
            &uri,
            "comment",
            "add",
            "1",
            "--body",
            "test",
        ],
    );
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = dispatch(&cli, OutputFormat::Json, &mut io.writers()).await;

    let err = result.unwrap_err();
    assert_eq!(err.error_type(), "config");
    let msg = err.to_string();
    assert!(msg.contains("comment add") && msg.contains("--server-api-key-env"));
}

#[tokio::test]
async fn dispatch_allows_public_server_info_without_credentials() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_public_config(&tmp, &mock.uri());

    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.1.2"})),
        )
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/extensions"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"extensions": {}})),
        )
        .mount(&mock)
        .await;

    let cli = cli_with_config(
        &config_path,
        &["--server", "public", "--json", "server", "info"],
    );
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = dispatch(&cli, OutputFormat::Json, &mut io.writers()).await;

    assert!(result.is_ok(), "public server info failed: {result:?}");
}

#[tokio::test]
async fn dispatch_inline_tls_insecure_connects_to_self_signed_server_without_config() {
    assert_self_signed_inline_server_info_succeeds(3, |_server, _tmp| {
        vec!["--server-tls-insecure".into()]
    })
    .await;
}

#[tokio::test]
async fn dispatch_inline_tls_pin_sha256_connects_to_self_signed_server_without_config() {
    assert_self_signed_inline_server_info_succeeds(3, |server, _tmp| {
        vec!["--server-tls-pin-sha256".into(), server.pin_sha256.clone()]
    })
    .await;
}

#[tokio::test]
async fn dispatch_inline_tls_pin_now_connects_to_self_signed_server_without_config() {
    assert_self_signed_inline_server_info_succeeds(4, |_server, _tmp| {
        vec!["--server-tls-pin-now".into()]
    })
    .await;
}

#[tokio::test]
async fn dispatch_inline_tls_ca_cert_connects_to_self_signed_server_without_config() {
    assert_self_signed_inline_server_info_succeeds(3, |server, tmp| {
        let ca_path = tmp.path().join("ca.pem");
        std::fs::write(&ca_path, &server.ca_pem).unwrap();
        vec!["--server-tls-ca-cert".into(), ca_path.display().to_string()]
    })
    .await;
}

async fn assert_self_signed_inline_server_info_succeeds(
    expected_requests: usize,
    build_tls_args: impl FnOnce(&SelfSignedBugzillaServer, &tempfile::TempDir) -> Vec<String>,
) {
    // No ENV_LOCK (ADR-0002). This connects to https://127.0.0.1, a numeric
    // address, so no libc `getaddrinfo` runs and nothing here reads the
    // environment outside std's own env lock. Config is selected by explicit
    // --config; no XDG_CONFIG_HOME mutation happens here. Keep the cert SAN,
    // the listener bind address and this URL on the same numeric address: a
    // hostname in any of the three reintroduces the resolver, and with it the
    // unenforced lock pairing ADR-0002 removed.
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = tmp.path().join("bzr").join("config.toml");

    let server = spawn_self_signed_bugzilla_server(expected_requests);
    let mut argv = vec![
        "bzr".into(),
        "--config".into(),
        config_path.to_string_lossy().into_owned(),
        "--server-url".into(),
        server.url.clone(),
    ];
    argv.extend(build_tls_args(&server, &tmp));
    argv.extend(["--json".into(), "server".into(), "info".into()]);
    let argv = argv.iter().map(String::as_str).collect::<Vec<_>>();
    let cli = cli::Cli::try_parse_from(argv).unwrap();
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = dispatch(&cli, OutputFormat::Json, &mut io.writers()).await;
    server.handle.join().unwrap();

    assert!(
        result.is_ok(),
        "ad-hoc TLS settings should connect to a self-signed server: {result:?}"
    );
    assert!(
        !config_path.exists(),
        "an inline TLS connect must not create or write the config file"
    );
}

fn write_public_config(tmp: &tempfile::TempDir, server_url: &str) -> std::path::PathBuf {
    let config_content = format!(
        r#"
default_server = "public"

[servers.public]
url = "{server_url}"
"#,
    );
    write_config_to(tmp, &config_content)
}

struct SelfSignedBugzillaServer {
    url: String,
    pin_sha256: String,
    ca_pem: String,
    handle: std::thread::JoinHandle<()>,
}

fn spawn_self_signed_bugzilla_server(expected_requests: usize) -> SelfSignedBugzillaServer {
    let params = rcgen::CertificateParams::new(vec!["127.0.0.1".to_owned()]).unwrap();
    let key_pair = rcgen::KeyPair::generate().unwrap();
    let cert = params.self_signed(&key_pair).unwrap();
    let cert_der_bytes = cert.der().to_vec();
    let pin_sha256 = crate::tls::fingerprint::compute_fingerprint(&cert_der_bytes);
    let ca_pem = cert.pem();
    let cert_der = rustls::pki_types::CertificateDer::from(cert_der_bytes);
    let key_der = rustls::pki_types::PrivateKeyDer::Pkcs8(
        rustls::pki_types::PrivatePkcs8KeyDer::from(key_pair.serialize_der()),
    );
    let config = rustls::ServerConfig::builder_with_provider(crate::tls::default_provider())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert_der], key_der)
        .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        let config = Arc::new(config);
        // Hang guard, not a timing assumption: this is the total budget for all
        // `expected_requests` accepts, and it starts here — before the client has
        // parsed argv, loaded config, resolved auth and built its rustls stack. On
        // success the thread serves every request and exits long before this fires,
        // so the value only costs wall-clock when the client is genuinely broken.
        // It must stay far above any plausible scheduling delay: when it expires,
        // `accept_until` returns Err and this thread returns, dropping the listener
        // it owns and closing the port, so a late connect is refused rather than
        // served. Do not tighten it to "about how long a connect should take".
        let deadline = Instant::now() + Duration::from_secs(120);
        for _ in 0..expected_requests {
            let Ok(tcp) = accept_until(&listener, deadline) else {
                return;
            };
            let Ok(connection) = rustls::ServerConnection::new(Arc::clone(&config)) else {
                return;
            };
            let mut stream = rustls::StreamOwned::new(connection, tcp);
            let Ok(request) = read_http_request(&mut stream) else {
                return;
            };
            if write_bugzilla_response(&mut stream, &request).is_err() {
                return;
            }
        }
    });

    SelfSignedBugzillaServer {
        url: format!("https://127.0.0.1:{port}"),
        pin_sha256,
        ca_pem,
        handle,
    }
}

fn accept_until(listener: &TcpListener, deadline: Instant) -> std::io::Result<std::net::TcpStream> {
    loop {
        match listener.accept() {
            Ok((tcp, _addr)) => {
                tcp.set_nonblocking(false)?;
                return Ok(tcp);
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return Err(e);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(e),
        }
    }
}

fn read_http_request(
    stream: &mut rustls::StreamOwned<rustls::ServerConnection, std::net::TcpStream>,
) -> std::io::Result<String> {
    let mut bytes = Vec::new();
    let mut buf = [0_u8; 512];
    loop {
        let n = stream.read(&mut buf)?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buf[..n]);
        if bytes.windows(4).any(|window| window == b"\r\n\r\n") {
            break;
        }
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn write_bugzilla_response(
    stream: &mut rustls::StreamOwned<rustls::ServerConnection, std::net::TcpStream>,
    request: &str,
) -> std::io::Result<()> {
    let mut parts = request
        .lines()
        .next()
        .unwrap_or_default()
        .split_whitespace();
    let method = parts.next().unwrap_or_default();
    let path = parts.next().unwrap_or_default();
    let body = match path {
        "/rest/version" => r#"{"version":"5.1.2"}"#,
        "/rest/extensions" => r#"{"extensions":{}}"#,
        _ => "{}",
    };
    let body = if method == "HEAD" { "" } else { body };
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    stream.write_all(response.as_bytes())?;
    stream.flush()
}

#[tokio::test]
async fn global_server_selection_dispatch_rejects_constructed_conflicts() {
    let (_tmp, config_path) = crate::test_helpers::setup_empty_isolated_env();
    for command in [
        vec!["config", "show"],
        vec!["query", "list"],
        vec!["bug", "list"],
    ] {
        let mut args = vec!["bzr"];
        args.extend(command);
        let mut cli = cli::Cli::try_parse_from(args).unwrap();
        cli.config = Some(config_path.clone());
        cli.server = Some("named".into());
        cli.server_url = Some("not a URL".into());
        let mut io = crate::test_helpers::CapturedIo::new();
        let error = dispatch(&cli, OutputFormat::Json, &mut io.writers())
            .await
            .unwrap_err();
        assert_eq!(error.error_type(), "input");
        assert_eq!(error.exit_code(), 7);
        assert!(error
            .to_string()
            .contains("--server cannot be used with --server-url"));
        assert!(io.out_str().is_empty());
    }
}

#[tokio::test]
async fn no_input_discovery_callers_preserve_pin_and_issuer_refusals() {
    for kind in ["anonymous", "token", "login", "pinned", "version"] {
        for issuer_change in [false, true] {
            let (url, tls, thread) =
                crate::client::test_helpers::pin_refusal_server(kind == "version", issuer_change);
            let tmp = tempfile::tempdir().unwrap();
            let path = tmp.path().join("config.toml");
            let credential = if kind == "token" {
                "token = \"synthetic-token\"\n"
            } else if kind == "pinned" {
                "api_key = \"synthetic\"\n\
                 auth_method = \"header\"\n\
                 auth_method_source = \"pinned\"\n"
            } else if kind == "version" {
                "api_key = \"synthetic\"\n"
            } else {
                ""
            };
            let issuer = if issuer_change {
                "tls_pin_issuer_der = \"AA==\"\n"
            } else {
                ""
            };
            let contents = format!(
                "default_server = \"test\"\n\
                [servers.test]\n\
                url = {url:?}\n\
                tls_pin_sha256 = {:?}\n\
                {credential}{issuer}",
                tls.pin_sha256.unwrap()
            );
            std::fs::write(&path, &contents).unwrap();
            let args = if kind == "login" {
                vec![
                    "--no-input",
                    "auth",
                    "login",
                    "--email",
                    "a@example.test",
                    "--password",
                    "synthetic",
                ]
            } else {
                vec!["--no-input", "bug", "view", "1"]
            };
            let cli = cli_with_config(&path, &args);
            let mut io = crate::test_helpers::CapturedIo::new();
            let result = dispatch(&cli, OutputFormat::Json, &mut io.writers()).await;
            thread.join().unwrap();
            let error = result.unwrap_err();
            assert_eq!(error.exit_code(), 13, "{kind}: {error}");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), contents);
        }
    }
}

#[tokio::test]
async fn dispatch_update_server_dry_run_is_anonymous_and_does_not_write() {
    use clap::Parser as _;
    let (_tmp, config_path) = crate::test_helpers::setup_empty_isolated_env();
    crate::test_helpers::update_config_without_validation_at(&config_path, |config| {
        config.servers.insert(
            "test".into(),
            crate::config::ServerConfig {
                url: "https://example.test".into(),
                ..Default::default()
            },
        );
        Ok(())
    })
    .unwrap();
    let cli = cli::Cli::try_parse_from([
        "bzr",
        "--json",
        "--dry-run",
        "--config",
        config_path.to_str().unwrap(),
        "config",
        "update-server",
        "test",
        "--email",
        "new@example.test",
    ])
    .unwrap();
    assert_eq!(
        command_capabilities(&cli.command).credential_requirement(),
        None
    );
    let before = std::fs::read(&config_path).unwrap();
    let mut io = crate::test_helpers::CapturedIo::new();
    dispatch(&cli, OutputFormat::Json, &mut io.writers())
        .await
        .unwrap();
    assert_eq!(
        crate::test_helpers::json_envelope_data(io.out_str())["action"],
        "dry-run"
    );
    assert_eq!(std::fs::read(&config_path).unwrap(), before);
}
