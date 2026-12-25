#![expect(clippy::unwrap_used, clippy::panic)]

use crate::cli::{Cli, Commands};
use crate::commands::runtime::invocation::CommandContext;
use crate::config::{Config, KeyringRef, ServerConfig, AUTH_METHOD_SOURCE_PINNED};
use crate::test_helpers::{
    setup_empty_isolated_env, update_config_without_validation_at, CapturedIo,
};
use crate::types::{transport::AuthMethod, OutputFormat};
use clap::Parser as _;
use std::io::{self, Write};
use std::path::Path;

fn fixture(server: ServerConfig) -> (tempfile::TempDir, std::path::PathBuf) {
    let (tmp, path) = setup_empty_isolated_env();
    update_config_without_validation_at(&path, |config| {
        config.servers.insert("test".into(), server);
        config.servers.insert(
            "other".into(),
            ServerConfig {
                url: "https://other.example.test".into(),
                ..Default::default()
            },
        );
        config.default_server = Some("other".into());
        Ok(())
    })
    .unwrap();
    (tmp, path)
}

fn server() -> ServerConfig {
    ServerConfig {
        url: "https://a.example.test/team".into(),
        ..Default::default()
    }
}

async fn run(path: &Path, flags: &[&str], dry: bool) -> (crate::error::Result<()>, CapturedIo) {
    let cli = Cli::try_parse_from(
        ["bzr", "config", "update-server", "test"]
            .into_iter()
            .chain(flags.iter().copied()),
    )
    .unwrap();
    let Commands::Config { action } = cli.command else {
        panic!("expected config")
    };
    let ctx = CommandContext::new(None, OutputFormat::Json, None)
        .with_config_path_override(Some(path.to_owned()))
        .with_dry_run(dry);
    let mut io = CapturedIo::new();
    let result = crate::commands::config::execute(&action, &ctx, &mut io.writers()).await;
    (result, io)
}

fn read(path: &Path) -> ServerConfig {
    Config::load_at(Some(path))
        .unwrap()
        .servers
        .remove("test")
        .unwrap()
}

async fn assert_success_omits_saved_url(format: OutputFormat) {
    let url = "https://user:url-secret@output.example.test/path?token=query-secret";
    let (_tmp, path) = fixture(ServerConfig {
        url: url.into(),
        ..server()
    });
    let mut args = pin_args(None);
    args.tls_pin_now = false;
    args.email = Some("new@example.test");
    let ctx = CommandContext::new(None, format, None)
        .with_config_path_override(Some(path.clone()))
        .with_no_input(true);
    let mut io = CapturedIo::new();
    super::handle(&args, &ctx, &mut io.writers()).await.unwrap();
    let data = if format == OutputFormat::Json {
        crate::test_helpers::json_envelope_data(io.out_str())
    } else {
        serde_json::from_str(io.out_str()).unwrap()
    };
    assert_eq!(data["name"], "test");
    assert_eq!(data["resource"], "server");
    assert_eq!(data["action"], "updated");
    assert_eq!(data["is_default"], false);
    assert_eq!(data["config_file"], path.to_str().unwrap());
    assert!(data.get("url").is_none());
    assert!(!io.out_str().contains("url-secret"));
    assert!(!io.out_str().contains("query-secret"));
    assert_eq!(read(&path).url, url);
    assert_eq!(read(&path).email.as_deref(), Some("new@example.test"));
}

#[tokio::test]
async fn update_server_success_json_omits_saved_url() {
    assert_success_omits_saved_url(OutputFormat::Json).await;
}

#[tokio::test]
async fn update_server_success_ndjson_omits_saved_url() {
    assert_success_omits_saved_url(OutputFormat::Ndjson).await;
}

#[tokio::test]
async fn update_server_preserves_omissions_and_other_profiles() {
    let (_tmp, path) = fixture(ServerConfig {
        api_key: Some("synthetic-secret".into()),
        tls_insecure: true,
        tls_insecure_acknowledged: true,
        ..server()
    });
    let (result, io) = run(&path, &["--email", "new@example.test"], false).await;
    result.unwrap();
    let config = Config::load_at(Some(&path)).unwrap();
    let s = &config.servers["test"];
    assert_eq!(s.api_key.as_deref(), Some("synthetic-secret"));
    assert!(s.tls_insecure && s.tls_insecure_acknowledged);
    assert_eq!(s.email.as_deref(), Some("new@example.test"));
    assert_eq!(config.default_server.as_deref(), Some("other"));
    assert_eq!(config.servers.len(), 2);
    let data = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(data["action"], "updated");
    assert_eq!(data["resource"], "server");
    assert!(!io.out_str().contains("synthetic-secret"));
}

#[tokio::test]
async fn update_server_atomically_replaces_five_credential_sources() {
    for kind in 0..5 {
        let mut s = server();
        match kind {
            0 => s.api_key = Some("synthetic-secret".into()),
            1 => s.api_key_env = Some("NEVER_RESOLVE_SYNTHETIC".into()),
            2 => s.api_key_command = Some(vec!["never-execute-synthetic-helper".into()]),
            3 => s.api_key_keyring = Some(KeyringRef::default()),
            4 => s.token = Some("synthetic-token".into()),
            _ => panic!("invalid test fixture"),
        }
        let (_tmp, path) = fixture(s);
        run(&path, &["--api-key-env", "NEW_SYNTHETIC_KEY"], false)
            .await
            .0
            .unwrap();
        let s = read(&path);
        assert_eq!(s.api_key_env.as_deref(), Some("NEW_SYNTHETIC_KEY"));
        assert!(s.api_key.is_none() && s.api_key_command.is_none());
        assert!(s.api_key_keyring.is_none() && s.token.is_none());
        run(&path, &["--clear", "credentials"], false)
            .await
            .0
            .unwrap();
        assert!(read(&path).credential_source().unwrap().is_none());
    }
}

#[tokio::test]
async fn update_server_combined_edit_preserves_explicit_api_mode() {
    let (_tmp, path) = fixture(ServerConfig {
        api_key: Some("old-synthetic".into()),
        tls_pin_sha256: Some(PIN.into()),
        api_mode: Some(crate::types::transport::ApiMode::XmlRpc),
        ..server()
    });
    run(
        &path,
        &["--api-key-env", "NEW_KEY", "--clear", "tls-pin-sha256"],
        false,
    )
    .await
    .0
    .unwrap();
    let saved = read(&path);
    assert_eq!(saved.api_key_env.as_deref(), Some("NEW_KEY"));
    assert!(saved.api_key.is_none() && saved.tls_pin_sha256.is_none());
    assert_eq!(
        saved.api_mode,
        Some(crate::types::transport::ApiMode::XmlRpc)
    );
}

#[tokio::test]
async fn update_server_rejects_invalid_changes_without_writes() {
    for flags in [
        vec![],
        vec!["--clear", "credentials", "--api-key", "synthetic"],
        vec!["--clear", "email", "--email", "value"],
        vec!["--tls-insecure-acknowledged"],
        vec!["--tls-pin-sha256", "invalid"],
        vec!["--api-key-command", "invalid-json"],
        vec!["--api-key-command", "[]"],
        vec!["--tls-ca-cert", "/nonexistent/synthetic-ca.pem"],
    ] {
        let (_tmp, path) = fixture(server());
        let before = std::fs::read(&path).unwrap();
        let (result, io) = run(&path, &flags, false).await;
        assert!(result.is_err(), "{flags:?}");
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert!(io.out_str().is_empty());
    }
}

#[tokio::test]
async fn update_server_missing_name_has_exit_two_without_creation() {
    let (_tmp, path) = setup_empty_isolated_env();
    for dry in [false, true] {
        let result = run(&path, &["--email", "x@example.test"], dry).await.0;
        assert_eq!(result.unwrap_err().exit_code(), 2);
        assert!(!path.exists());
    }
}

#[tokio::test]
async fn update_server_endpoint_change_requires_credentials_and_trust_disposition() {
    for s in [
        ServerConfig {
            api_key: Some("synthetic".into()),
            ..server()
        },
        ServerConfig {
            token: Some("synthetic".into()),
            ..server()
        },
        ServerConfig {
            api_key_keyring: Some(KeyringRef::default()),
            ..server()
        },
        ServerConfig {
            api_key_env: Some("SYNTHETIC".into()),
            ..server()
        },
        ServerConfig {
            api_key_command: Some(vec!["never-run-helper".into()]),
            ..server()
        },
        ServerConfig {
            tls_insecure: true,
            ..server()
        },
    ] {
        let (_tmp, path) = fixture(s);
        let before = std::fs::read(&path).unwrap();
        for dry in [false, true] {
            assert!(run(&path, &["--url", "https://b.example.test"], dry)
                .await
                .0
                .is_err());
            assert_eq!(std::fs::read(&path).unwrap(), before);
        }
        run(
            &path,
            &[
                "--url",
                "https://b.example.test",
                "--clear",
                "credentials",
                "--clear",
                "tls-insecure",
            ],
            false,
        )
        .await
        .0
        .unwrap();
        let s = read(&path);
        assert_eq!(s.url, "https://b.example.test");
        assert!(s.credential_source().unwrap().is_none());
        assert!(!s.tls_insecure);
    }
}

#[tokio::test]
async fn update_server_slash_identity_and_insecure_restatement_keep_acknowledgement() {
    let (_tmp, path) = fixture(ServerConfig {
        tls_insecure: true,
        tls_insecure_acknowledged: true,
        ..server()
    });
    run(
        &path,
        &["--url", "https://a.example.test/team///", "--tls-insecure"],
        false,
    )
    .await
    .0
    .unwrap();
    assert!(read(&path).tls_insecure_acknowledged);
    run(
        &path,
        &["--url", "https://b.example.test", "--tls-insecure"],
        false,
    )
    .await
    .0
    .unwrap();
    assert!(!read(&path).tls_insecure_acknowledged);
    run(&path, &["--tls-insecure-acknowledged"], false)
        .await
        .0
        .unwrap();
    assert!(read(&path).tls_insecure_acknowledged);
    run(&path, &["--clear", "tls-insecure"], false)
        .await
        .0
        .unwrap();
    assert!(!read(&path).tls_insecure_acknowledged);
}

#[tokio::test]
async fn update_server_invalid_acknowledgement_needs_explicit_repair() {
    for dry in [true, false] {
        let (_tmp, path) = fixture(ServerConfig {
            tls_insecure_acknowledged: true,
            ..server()
        });
        let before = std::fs::read(&path).unwrap();
        assert!(run(&path, &["--email", "new@example.test"], dry)
            .await
            .0
            .is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        for field in ["tls-insecure-acknowledged", "tls-insecure"] {
            run(&path, &["--clear", field], true).await.0.unwrap();
            assert_eq!(std::fs::read(&path).unwrap(), before);
        }
        run(&path, &["--clear", "tls-insecure-acknowledged"], false)
            .await
            .0
            .unwrap();
        assert!(!read(&path).tls_insecure_acknowledged);
    }
}

#[tokio::test]
async fn update_server_enabling_insecure_requires_fresh_acknowledgement() {
    for acknowledged in [false, true] {
        let (_tmp, path) = fixture(ServerConfig {
            tls_insecure_acknowledged: true,
            ..server()
        });
        let before = std::fs::read(&path).unwrap();
        let mut flags = vec!["--tls-insecure"];
        if acknowledged {
            flags.push("--tls-insecure-acknowledged");
        }
        run(&path, &flags, true).await.0.unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), before);
        run(&path, &flags, false).await.0.unwrap();
        let saved = read(&path);
        assert!(saved.tls_insecure);
        assert_eq!(saved.tls_insecure_acknowledged, acknowledged);
    }
}

#[tokio::test]
async fn update_server_auth_method_persistence_preserves_detection_underneath() {
    let mut s = server();
    let url = s.url.clone();
    let d = s.discovery_mut(&url).unwrap();
    d.auth_method = Some(AuthMethod::QueryParam);
    d.auth_method_source = Some(crate::config::AUTH_METHOD_SOURCE_DETECTED.into());
    let (_tmp, path) = fixture(s);
    run(&path, &["--auth-method", "header"], false)
        .await
        .0
        .unwrap();
    let s = read(&path);
    assert_eq!(
        s.auth_method_source.as_deref(),
        Some(AUTH_METHOD_SOURCE_PINNED)
    );
    assert_eq!(s.reusable_auth_method(), Some(AuthMethod::Header));
    run(&path, &["--clear", "auth-method"], false)
        .await
        .0
        .unwrap();
    assert_eq!(
        read(&path).reusable_auth_method(),
        Some(AuthMethod::QueryParam)
    );
}

#[tokio::test]
async fn update_server_preview_is_offline_secret_free_and_exact() {
    let (_tmp, path) = fixture(ServerConfig {
        token: Some("synthetic-secret-token".into()),
        ..server()
    });
    let before = std::fs::read(&path).unwrap();
    let (result, io) = run(&path, &["--api-key-env", "NEW_SYNTHETIC"], true).await;
    result.unwrap();
    let data = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(data["resource"], "server");
    assert_eq!(data["ids"], serde_json::json!([]));
    assert_eq!(
        data["changes"]["updated_fields"],
        serde_json::json!(["api-key-env"])
    );
    assert_eq!(data["changes"]["cleared_fields"], serde_json::json!([]));
    assert_eq!(data["changes"]["discovery_invalidated"], false);
    assert!(!io.out_str().contains("synthetic-secret-token"));
    assert!(!io.out_str().contains("NEW_SYNTHETIC"));
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

const PIN: &str = "sha256//AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";

fn pin_args(url: Option<&str>) -> super::UpdateServerArgs<'_> {
    super::UpdateServerArgs {
        name: "test",
        url,
        api_key: None,
        api_key_env: None,
        api_key_command: None,
        email: None,
        auth_method: None,
        tls_insecure: false,
        tls_insecure_acknowledged: false,
        tls_ca_cert: None,
        tls_pin_sha256: None,
        tls_pin_now: true,
        clear: &[],
    }
}

fn context(path: &Path) -> CommandContext {
    CommandContext::new(None, OutputFormat::Table, None)
        .with_config_path_override(Some(path.to_owned()))
}

#[tokio::test]
async fn update_server_pending_capture_is_offline_and_creates_no_lock() {
    let (_tmp, path) = fixture(server());
    std::fs::remove_file(path.parent().unwrap().join("config.lock")).unwrap();
    let before = std::fs::read(&path).unwrap();
    let called = std::cell::Cell::new(false);
    let mut io = CapturedIo::new();
    let ctx = context(&path).with_dry_run(true).with_no_input(true);
    super::handle_with_capture(
        &pin_args(None),
        &ctx,
        &mut io.writers(),
        |_, _| {
            called.set(true);
            async { Err(crate::error::BzrError::config("unexpected capture")) }
        },
        || {
            called.set(true);
            Ok(false)
        },
    )
    .await
    .unwrap();
    assert!(!called.get());
    assert!(io.out_str().contains("tls-pin-now"));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert!(!path.parent().unwrap().join("config.lock").exists());
}

#[tokio::test]
async fn update_server_capture_refuses_no_input_before_external_work() {
    let (_tmp, path) = fixture(server());
    let before = std::fs::read(&path).unwrap();
    let called = std::cell::Cell::new(false);
    let mut io = CapturedIo::new();
    let result = super::handle_with_capture(
        &pin_args(None),
        &context(&path).with_no_input(true),
        &mut io.writers(),
        |_, _| {
            called.set(true);
            async { Err(crate::error::BzrError::config("unexpected capture")) }
        },
        || {
            called.set(true);
            Ok(true)
        },
    )
    .await;
    assert_eq!(result.unwrap_err().exit_code(), 7);
    assert!(!called.get());
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[tokio::test]
async fn update_server_capture_failure_and_cancel_leave_bytes_untouched() {
    for fail_capture in [false, true] {
        let (_tmp, path) = fixture(server());
        let before = std::fs::read(&path).unwrap();
        let mut io = CapturedIo::new();
        let result = super::handle_with_capture(
            &pin_args(None),
            &context(&path),
            &mut io.writers(),
            |_, _| async move {
                if fail_capture {
                    return Err(crate::error::BzrError::config("synthetic failure"));
                }
                Ok((PIN.into(), "issuer".into(), None))
            },
            || Ok(false),
        )
        .await;
        assert!(result.is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
}

#[tokio::test]
async fn update_server_capture_uses_proposed_origin_and_preserves_saved_url() {
    let (_tmp, path) = fixture(server());
    let target = "https://b.example.test:8443/team?synthetic=value#fragment";
    let mut io = CapturedIo::new();
    super::handle_with_capture(
        &pin_args(Some(target)),
        &context(&path),
        &mut io.writers(),
        |origin, _| async move {
            assert_eq!(origin, "https://b.example.test:8443");
            Ok((
                PIN.into(),
                "issuer\nFAKE fingerprint\u{202e}".into(),
                Some("synthetic-der".into()),
            ))
        },
        || Ok(true),
    )
    .await
    .unwrap();
    let s = read(&path);
    assert_eq!(s.url, target);
    assert_eq!(s.tls_pin_sha256.as_deref(), Some(PIN));
    assert_eq!(s.tls_pin_issuer_der.as_deref(), Some("synthetic-der"));
    assert!(io.err_str().contains("https://b.example.test:8443"));
    assert!(io.err_str().contains(PIN));
    assert!(!io.err_str().contains("synthetic=value"));
    assert!(!io.err_str().contains("FAKE"));
    assert!(!io.err_str().contains('\u{202e}'));
}

#[tokio::test]
async fn update_server_capture_revalidates_each_trust_field_and_endpoint() {
    for field in [
        "url", "insecure", "ack", "ca", "pin", "issuer", "der", "removed",
    ] {
        let (_tmp, path) = fixture(server());
        let ca = path.parent().unwrap().join("synthetic-ca.pem");
        std::fs::write(&ca, "synthetic").unwrap();
        let mut changed_bytes = Vec::new();
        let mut io = CapturedIo::new();
        let result = super::handle_with_capture(
            &pin_args(None),
            &context(&path),
            &mut io.writers(),
            |_, _| {
                update_config_without_validation_at(&path, |config| {
                    if field == "removed" {
                        config.servers.remove("test");
                        return Ok(());
                    }
                    let s = config.servers.get_mut("test").unwrap();
                    match field {
                        "url" => s.url = "https://c.example.test".into(),
                        "insecure" => s.tls_insecure = true,
                        "ack" => s.tls_insecure_acknowledged = true,
                        "ca" => s.tls_ca_cert = Some(ca.clone()),
                        "pin" => s.tls_pin_sha256 = Some(PIN.into()),
                        "issuer" => s.tls_pin_issuer = Some("changed".into()),
                        "der" => s.tls_pin_issuer_der = Some("changed".into()),
                        _ => panic!("invalid fixture"),
                    }
                    Ok(())
                })
                .unwrap();
                changed_bytes = std::fs::read(&path).unwrap();
                async { Ok((PIN.into(), "issuer".into(), None)) }
            },
            || Ok(true),
        )
        .await;
        let expected_code = if field == "removed" { 2 } else { 3 };
        assert_eq!(result.unwrap_err().exit_code(), expected_code, "{field}");
        assert_eq!(std::fs::read(&path).unwrap(), changed_bytes, "{field}");
    }
}

#[tokio::test]
async fn update_server_capture_preserves_unrelated_concurrent_updates() {
    let (_tmp, path) = fixture(server());
    let mut io = CapturedIo::new();
    super::handle_with_capture(
        &pin_args(None),
        &context(&path),
        &mut io.writers(),
        |_, _| {
            update_config_without_validation_at(&path, |config| {
                config.servers.get_mut("test").unwrap().email =
                    Some("concurrent@example.test".into());
                Ok(())
            })
            .unwrap();
            async { Ok((PIN.into(), "issuer".into(), None)) }
        },
        || Ok(true),
    )
    .await
    .unwrap();
    assert_eq!(
        read(&path).email.as_deref(),
        Some("concurrent@example.test")
    );
    assert_eq!(read(&path).tls_pin_sha256.as_deref(), Some(PIN));
}

#[tokio::test]
async fn update_server_endpoint_invalidation_preserves_explicit_overrides() {
    let mut s = server();
    s.auth_method = Some(AuthMethod::Header);
    s.auth_method_source = Some(AUTH_METHOD_SOURCE_PINNED.into());
    s.api_mode = Some(crate::types::transport::ApiMode::XmlRpc);
    s.tls_pin_issuer = Some("stale issuer".into());
    s.tls_pin_issuer_der = Some("stale DER".into());
    let url = s.url.clone();
    s.discovery_mut(&url).unwrap().bug_field_names = Some(vec!["synthetic_field".into()]);
    let (_tmp, path) = fixture(s);
    run(&path, &["--url", "https://b.example.test"], false)
        .await
        .0
        .unwrap();
    let s = read(&path);
    assert!(s.discovery.is_none());
    assert!(s.tls_pin_issuer.is_none() && s.tls_pin_issuer_der.is_none());
    assert_eq!(s.reusable_auth_method(), Some(AuthMethod::Header));
    assert_eq!(s.api_mode, Some(crate::types::transport::ApiMode::XmlRpc));
}

#[tokio::test]
async fn update_server_new_sources_and_tls_replacement_need_no_resolution() {
    for flags in [
        vec!["--api-key", "replacement-synthetic"],
        vec![
            "--api-key-command",
            "[\"never-execute-synthetic-helper\",\"arg\"]",
        ],
    ] {
        let (_tmp, path) = fixture(ServerConfig {
            token: Some("old-synthetic".into()),
            ..server()
        });
        run(&path, &flags, false).await.0.unwrap();
        let s = read(&path);
        assert!(s.token.is_none());
        assert!(s.api_key.is_some() || s.api_key_command.is_some());
    }
    let (_tmp, path) = fixture(ServerConfig {
        tls_insecure: true,
        tls_insecure_acknowledged: true,
        ..server()
    });
    run(
        &path,
        &["--url", "https://b.example.test", "--tls-pin-sha256", PIN],
        false,
    )
    .await
    .0
    .unwrap();
    let s = read(&path);
    assert!(!s.tls_insecure && !s.tls_insecure_acknowledged);
    assert_eq!(s.tls_pin_sha256.as_deref(), Some(PIN));
    assert!(s.tls_pin_issuer.is_none() && s.tls_pin_issuer_der.is_none());
}

#[tokio::test]
async fn update_server_endpoint_guards_ca_and_pin_and_accepts_explicit_clear() {
    for trust in ["tls-ca-cert", "tls-pin-sha256"] {
        let (_tmp, path) = fixture(server());
        let ca = path.parent().unwrap().join("synthetic-ca.pem");
        std::fs::write(&ca, "synthetic CA fixture").unwrap();
        update_config_without_validation_at(&path, |c| {
            let s = c.servers.get_mut("test").unwrap();
            if trust == "tls-ca-cert" {
                s.tls_ca_cert = Some(ca.clone());
            } else {
                s.tls_pin_sha256 = Some(PIN.into());
            }
            s.tls_pin_issuer = Some("old issuer".into());
            s.tls_pin_issuer_der = Some("old DER".into());
            Ok(())
        })
        .unwrap();
        assert!(run(&path, &["--url", "https://b.example.test"], false)
            .await
            .0
            .is_err());
        run(
            &path,
            &["--url", "https://b.example.test", "--clear", trust],
            false,
        )
        .await
        .0
        .unwrap();
        let s = read(&path);
        assert!(s.tls_ca_cert.is_none() && s.tls_pin_sha256.is_none());
        assert!(s.tls_pin_issuer.is_none() && s.tls_pin_issuer_der.is_none());
    }
}

#[tokio::test]
async fn update_server_preview_and_write_validate_repaired_final_config() {
    let (_tmp, path) = fixture(ServerConfig {
        api_key: Some("synthetic".into()),
        token: Some("synthetic".into()),
        ..server()
    });
    let before = std::fs::read(&path).unwrap();
    run(&path, &["--clear", "credentials"], true)
        .await
        .0
        .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);
    run(&path, &["--clear", "credentials"], false)
        .await
        .0
        .unwrap();
    assert!(read(&path).credential_source().unwrap().is_none());
    update_config_without_validation_at(&path, |c| {
        c.servers.get_mut("other").unwrap().api_key_command = Some(Vec::new());
        Ok(())
    })
    .unwrap();
    let before = std::fs::read(&path).unwrap();
    for dry in [false, true] {
        assert!(run(&path, &["--email", "new@example.test"], dry)
            .await
            .0
            .is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
}

#[tokio::test]
async fn update_server_pin_confirmation_error_does_not_write() {
    let (_tmp, path) = fixture(server());
    let before = std::fs::read(&path).unwrap();
    let mut io = CapturedIo::new();
    let result = super::handle_with_capture(
        &pin_args(None),
        &context(&path),
        &mut io.writers(),
        |_, _| async { Ok((PIN.into(), "issuer".into(), None)) },
        || {
            Err(crate::error::BzrError::config(
                "synthetic confirmation I/O failure",
            ))
        },
    )
    .await;
    assert!(result.is_err());
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[tokio::test]
async fn update_server_preview_sorts_unique_operations_and_marks_uncached_repoint() {
    let (_tmp, path) = fixture(server());
    let (result, io) = run(
        &path,
        &[
            "--clear",
            "email",
            "--clear",
            "auth-method",
            "--clear",
            "email",
            "--url",
            "https://b.example.test",
        ],
        true,
    )
    .await;
    result.unwrap();
    let data = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(
        data["changes"]["updated_fields"],
        serde_json::json!(["url"])
    );
    assert_eq!(
        data["changes"]["cleared_fields"],
        serde_json::json!(["auth-method", "email"])
    );
    assert_eq!(data["changes"]["discovery_invalidated"], true);
    assert_eq!(data["changes"]["pending_pin_capture"], false);
    assert!(!io.out_str().contains("https://b.example.test"));
}

#[derive(PartialEq, Eq)]
enum DisplayFailure {
    Origin,
    Fingerprint,
    Flush,
}

struct FailingDisplay {
    failure: DisplayFailure,
    bytes: Vec<u8>,
}

impl Write for FailingDisplay {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.failure == DisplayFailure::Origin
            || (self.failure == DisplayFailure::Fingerprint && self.bytes.contains(&b'\n'))
        {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "synthetic display failure",
            ));
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.failure == DisplayFailure::Flush {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "synthetic flush failure",
            ));
        }
        Ok(())
    }
}

#[tokio::test]
async fn update_server_capture_display_failure_prevents_confirmation_and_write() {
    for failure in [
        DisplayFailure::Origin,
        DisplayFailure::Fingerprint,
        DisplayFailure::Flush,
    ] {
        let (_tmp, path) = fixture(server());
        let before = std::fs::read(&path).unwrap();
        let confirmed = std::cell::Cell::new(false);
        let mut out = Vec::new();
        let mut err = FailingDisplay {
            failure,
            bytes: Vec::new(),
        };
        let result = super::handle_with_capture(
            &pin_args(None),
            &context(&path),
            &mut crate::output::writers::Writers::new(&mut out, &mut err),
            |_, _| async { Ok((PIN.into(), "issuer".into(), None)) },
            || {
                confirmed.set(true);
                Ok(true)
            },
        )
        .await;
        assert_eq!(result.unwrap_err().exit_code(), 6);
        assert!(!confirmed.get());
        assert!(out.is_empty());
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
}

#[tokio::test]
async fn update_server_refuses_logins_and_keeps_config() {
    let (_tmp, path) = fixture(server());
    let before = std::fs::read(&path).unwrap();
    for dry in [false, true] {
        for url in [
            "https://USR:PWD@b.example.test",
            "https://USR@a.example.test/team",
        ] {
            let (result, io) = run(&path, &["--url", url], dry).await;
            let error = result.unwrap_err();
            assert_eq!((error.exit_code(), error.error_type()), (7, "input"));
            let detail = serde_json::Value::from(error.structured_detail()).to_string();
            for text in [&error.to_string(), &detail, io.out_str(), io.err_str()] {
                assert!(!text.contains("USR") && !text.contains("PWD"), "{text}");
            }
            assert_eq!(std::fs::read(&path).unwrap(), before);
        }
    }
}
