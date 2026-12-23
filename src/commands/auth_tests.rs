#![expect(clippy::unwrap_used, clippy::panic)]

use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::cli::AuthAction;
use crate::commands::runtime::invocation::CommandContext;
use crate::config::{Config, ServerConfig};
use crate::test_helpers::{write_config_to, CapturedIo};
use crate::types::OutputFormat;

fn context(config_path: std::path::PathBuf) -> CommandContext {
    CommandContext::new(Some("test"), OutputFormat::Json, None)
        .with_config_path_override(Some(config_path))
}

fn config_path(tmp: &tempfile::TempDir, url: &str, token: Option<&str>) -> std::path::PathBuf {
    let token = token.map_or_else(String::new, |token| format!("token = \"{token}\"\n"));
    write_config_to(
        tmp,
        &format!(
            "default_server = \"test\"\n\n[servers.test]\nurl = \"{url}\"\napi_mode = \"rest\"\n{token}"
        ),
    )
}

#[test]
fn api_key_source_blocks_token_login() {
    let server = ServerConfig {
        api_key: Some("key".into()),
        ..ServerConfig::default()
    };
    assert!(super::ensure_token_slot(&server, "test").is_err());
}

#[test]
fn empty_server_allows_token_login() {
    assert!(super::ensure_token_slot(&ServerConfig::default(), "test").is_ok());
}

#[test]
fn conditional_config_logout_keeps_a_token_replaced_by_a_concurrent_login() {
    let mut server = ServerConfig {
        token: Some("new-token".into()),
        ..ServerConfig::default()
    };

    assert_eq!(
        super::clear_token_if_matches(&mut server, "old-token"),
        crate::config::ConfigChange::Skip
    );

    assert_eq!(server.token.as_deref(), Some("new-token"));
    assert_eq!(
        super::clear_token_if_matches(&mut server, "new-token"),
        crate::config::ConfigChange::Write
    );
    assert!(server.token.is_none());
}

#[tokio::test]
async fn login_persists_the_returned_token_and_reports_json() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = config_path(&tmp, &mock.uri(), None);
    Mock::given(method("GET"))
        .and(path("/rest/login"))
        .and(query_param("login", "alice@example.test"))
        .and(query_param("password", "secret"))
        .and(query_param("restrict_login", "1"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"token": "saved"})),
        )
        .mount(&mock)
        .await;
    let action = AuthAction::Login {
        password_env: None,
        password_stdin: false,

        email: "alice@example.test".into(),
        password: Some("secret".into()),
        restrict_login: true,
    };
    let mut io = CapturedIo::new();

    super::execute(&action, &context(config_path.clone()), &mut io.writers())
        .await
        .unwrap();

    assert_eq!(
        Config::load_at(Some(&config_path)).unwrap().servers["test"]
            .token
            .as_deref(),
        Some("saved")
    );
    assert_eq!(
        Config::load_at(Some(&config_path)).unwrap().servers["test"]
            .email
            .as_deref(),
        Some("alice@example.test")
    );
    assert_eq!(
        crate::test_helpers::json_envelope_data(io.out_str())["action"],
        "logged-in"
    );
}

#[tokio::test]
async fn login_replaces_a_stale_saved_email() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = config_path(&tmp, &mock.uri(), Some("old-token"));
    Config::update_locked_at(Some(&config_path), |config| {
        config.servers.get_mut("test").unwrap().email = Some("old@example.test".into());
        Ok(())
    })
    .unwrap();
    Mock::given(method("GET"))
        .and(path("/rest/login"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"token": "saved"})),
        )
        .mount(&mock)
        .await;
    let action = AuthAction::Login {
        password_env: None,
        password_stdin: false,

        email: "alice@example.test".into(),
        password: Some("secret".into()),
        restrict_login: false,
    };
    let mut io = CapturedIo::new();

    super::execute(&action, &context(config_path.clone()), &mut io.writers())
        .await
        .unwrap();

    let saved = Config::load_at(Some(&config_path)).unwrap();
    assert_eq!(saved.servers["test"].token.as_deref(), Some("saved"));
    assert_eq!(
        saved.servers["test"].email.as_deref(),
        Some("alice@example.test")
    );
}

#[tokio::test]
async fn failed_login_keeps_the_saved_credential_and_identity_pair() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = config_path(&tmp, &mock.uri(), Some("old-token"));
    Config::update_locked_at(Some(&config_path), |config| {
        config.servers.get_mut("test").unwrap().email = Some("old@example.test".into());
        Ok(())
    })
    .unwrap();
    Mock::given(method("GET"))
        .and(path("/rest/login"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&mock)
        .await;
    let action = AuthAction::Login {
        password_env: None,
        password_stdin: false,

        email: "alice@example.test".into(),
        password: Some("secret".into()),
        restrict_login: false,
    };
    let mut io = CapturedIo::new();

    assert!(
        super::execute(&action, &context(config_path.clone()), &mut io.writers())
            .await
            .is_err()
    );

    let saved = Config::load_at(Some(&config_path)).unwrap();
    assert_eq!(saved.servers["test"].token.as_deref(), Some("old-token"));
    assert_eq!(
        saved.servers["test"].email.as_deref(),
        Some("old@example.test")
    );
}

#[tokio::test]
async fn logout_revokes_then_removes_the_saved_token() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = config_path(&tmp, &mock.uri(), Some("saved"));
    Mock::given(method("GET"))
        .and(path("/rest/logout"))
        .and(query_param("Bugzilla_token", "saved"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({})))
        .mount(&mock)
        .await;
    let mut io = CapturedIo::new();

    super::execute(
        &AuthAction::Logout,
        &context(config_path.clone()),
        &mut io.writers(),
    )
    .await
    .unwrap();

    assert!(Config::load_at(Some(&config_path)).unwrap().servers["test"]
        .token
        .is_none());
    assert_eq!(
        crate::test_helpers::json_envelope_data(io.out_str())["action"],
        "logged-out"
    );
}

#[tokio::test]
async fn failed_logout_retains_the_saved_token() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = config_path(&tmp, &mock.uri(), Some("saved"));
    Mock::given(method("GET"))
        .and(path("/rest/logout"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&mock)
        .await;
    let mut io = CapturedIo::new();

    assert!(super::execute(
        &AuthAction::Logout,
        &context(config_path.clone()),
        &mut io.writers()
    )
    .await
    .is_err());

    assert_eq!(
        Config::load_at(Some(&config_path)).unwrap().servers["test"]
            .token
            .as_deref(),
        Some("saved")
    );
}

#[tokio::test]
async fn login_refuses_to_replace_an_api_key_source() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = config_path(&tmp, &mock.uri(), None);
    Config::update_locked_at(Some(&config_path), |config| {
        config.servers.get_mut("test").unwrap().api_key = Some("key".into());
        Ok(())
    })
    .unwrap();
    let action = AuthAction::Login {
        password_env: None,
        password_stdin: false,

        email: "alice@example.test".into(),
        password: Some("secret".into()),
        restrict_login: false,
    };
    let mut io = CapturedIo::new();

    let error = super::execute(&action, &context(config_path), &mut io.writers())
        .await
        .unwrap_err();

    assert!(error.to_string().contains("API-key credential source"));
}

#[tokio::test]
async fn logout_without_a_saved_token_fails_locally() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = config_path(&tmp, &mock.uri(), None);
    let mut io = CapturedIo::new();

    let error = super::execute(
        &AuthAction::Logout,
        &context(config_path),
        &mut io.writers(),
    )
    .await
    .unwrap_err();

    assert!(error.to_string().contains("no saved login token"));
}

#[tokio::test]
async fn login_detects_rest_when_the_server_has_no_cached_api_mode() {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config_to(
        &tmp,
        &format!(
            "default_server = \"test\"\n\n[servers.test]\nurl = \"{}\"\n",
            mock.uri()
        ),
    );
    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.3.0"})),
        )
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/login"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"token": "saved"})),
        )
        .mount(&mock)
        .await;
    let action = AuthAction::Login {
        password_env: None,
        password_stdin: false,

        email: "alice@example.test".into(),
        password: Some("secret".into()),
        restrict_login: false,
    };
    let mut io = CapturedIo::new();

    super::execute(&action, &context(config_path), &mut io.writers())
        .await
        .unwrap();
}

#[tokio::test]
async fn auth_commands_reject_inline_servers_before_loading_config() {
    let inline = crate::commands::runtime::invocation::InlineServer {
        url: "https://example.test".into(),
        api_key_env: None,
        email: None,
        tls: crate::commands::runtime::invocation::InlineTlsOptions::default(),
    };
    let ctx = CommandContext::new(None, OutputFormat::Json, None).with_inline_server(Some(inline));
    let mut io = CapturedIo::new();

    let error = super::execute(&AuthAction::Logout, &ctx, &mut io.writers())
        .await
        .unwrap_err();

    assert!(error.to_string().contains("require a named server"));
}

#[test]
fn credential_command_blocks_login_without_execution() {
    let server = ServerConfig {
        api_key_command: Some(vec!["fixture-helper".into()]),
        ..ServerConfig::default()
    };
    assert!(super::ensure_token_slot(&server, "work").is_err());
}

async fn login_after_profile_edit(replacement: &str, expected_error: Option<&str>) {
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = config_path(&tmp, &format!("{}/", mock.uri()), Some("old-token"));
    let replacement =
        format!("# Keep replacement formatting.\n{replacement}\n").replace("ENDPOINT", &mock.uri());
    let response_path = config_path.clone();
    let response_config = replacement.clone();
    Mock::given(method("GET"))
        .and(path("/rest/login"))
        .respond_with(move |_: &wiremock::Request| {
            std::fs::write(&response_path, &response_config).unwrap();
            Config::load_at(Some(&response_path)).unwrap();
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"token": "saved"}))
        })
        .expect(1)
        .mount(&mock)
        .await;
    let action = AuthAction::Login {
        password_env: None,
        password_stdin: false,

        email: "alice@example.test".into(),
        password: Some("inert-password".into()),
        restrict_login: false,
    };
    let mut io = CapturedIo::new();

    let result = super::execute(&action, &context(config_path.clone()), &mut io.writers()).await;

    if let Some(expected_error) = expected_error {
        let error = result.unwrap_err();
        assert_eq!(
            std::mem::discriminant(&error),
            std::mem::discriminant(&crate::error::BzrError::config(""))
        );
        let message = error.to_string();
        assert!(message.contains("server 'test'"), "{message}");
        assert!(message.contains(expected_error), "{message}");
        if expected_error == "URL changed" {
            assert!(message.contains("retry auth login"), "{message}");
        }
        assert!(!message.contains("alice@example.test"));
        assert!(!message.contains("inert-password"));
        assert!(!message.contains("saved"));
        assert!(io.out_str().is_empty());
        assert_eq!(std::fs::read(&config_path).unwrap(), replacement.as_bytes());
    } else {
        result.unwrap();
        let saved = Config::load_at(Some(&config_path)).unwrap();
        assert_eq!(saved.servers["test"].token.as_deref(), Some("saved"));
        assert_eq!(
            saved.servers["test"].email.as_deref(),
            Some("alice@example.test")
        );
        assert_eq!(
            crate::test_helpers::json_envelope_data(io.out_str())["action"],
            "logged-in"
        );
    }
}

#[tokio::test]
async fn login_rechecks_profile_before_persisting() {
    for url in [
        "https://replacement.example.test",
        "ENDPOINT/another-instance",
        "http://localhost:9",
    ] {
        let replacement = format!(
            "default_server = 'test'\n[servers.test]\nurl = '{url}'\n\
             token = 'replacement-token'\nemail = 'replacement@example.test'"
        );
        login_after_profile_edit(&replacement, Some("URL changed")).await;
    }
    login_after_profile_edit("# Profile was removed.", Some("removed")).await;
    for url in ["ENDPOINT", "ENDPOINT/", "ENDPOINT///"] {
        let replacement = format!(
            "default_server = 'test'\n[servers.test]\nurl = '{url}'\n\
             email = 'stale@example.test'"
        );
        login_after_profile_edit(&replacement, None).await;
    }
}

#[tokio::test]
async fn login_rechecks_profile_credential_slot_before_persisting() {
    for credential in [
        "api_key = 'inert-key'",
        "api_key_env = 'BZR_INERT_LOGIN_RACE_KEY'",
        "api_key_command = ['fixture-helper-that-must-not-execute']",
        "api_key_keyring = { service = 'inert-service', account = 'inert-account' }",
    ] {
        let replacement = format!(
            "default_server = 'test'\n[servers.test]\nurl = 'ENDPOINT'\n\
             email = 'replacement@example.test'\n{credential}"
        );
        login_after_profile_edit(&replacement, Some("API-key credential source")).await;
    }
}

#[tokio::test]
async fn no_input_tls_default_profile_auth_refusals_keep_resolved_server_and_state() {
    use crate::client::test_helpers::{TlsRefusal, TlsSequence};
    for cached_mode in ["", "api_mode = 'hybrid'\n"] {
        for token in [None, Some("synthetic-token")] {
            let fixture = TlsSequence::new(vec![], TlsRefusal::Pin);
            let tmp = tempfile::tempdir().unwrap();
            let token_line = token.map_or(String::new(), |token| format!("token = '{token}'\n"));
            let config_path = write_config_to(
                &tmp,
                &format!(
                    "default_server = 'resolved-profile'\n[servers.resolved-profile]\nurl = '{}'\n\
                 tls_pin_sha256 = '{}'\n{cached_mode}{token_line}",
                    fixture.url,
                    fixture.tls.pin_sha256.as_deref().unwrap(),
                ),
            );
            let before = std::fs::read(&config_path).unwrap();
            let ctx = CommandContext::new(None, OutputFormat::Json, None)
                .with_config_path_override(Some(config_path.clone()))
                .with_no_input(true)
                .with_retry_max(1);
            let action = if token.is_some() {
                AuthAction::Logout
            } else {
                AuthAction::Login {
                    email: "synthetic@example.test".into(),
                    password: Some("synthetic-secret".into()),
                    password_env: None,
                    password_stdin: false,
                    restrict_login: false,
                }
            };
            let mut io = CapturedIo::new();
            let error = super::execute(&action, &ctx, &mut io.writers())
                .await
                .unwrap_err();
            let crate::error::BzrError::PinMismatch {
                server,
                expected,
                actual,
            } = error
            else {
                panic!("expected typed pin mismatch");
            };
            assert_eq!(server, "resolved-profile");
            assert_ne!(expected, actual);
            assert_eq!(fixture.attempts(), 1);
            assert_eq!(std::fs::read(config_path).unwrap(), before);
            assert!(!io.out_str().contains("synthetic-secret"));
        }
    }
}

#[tokio::test]
async fn mutation_marker_contract_auth() {
    for format in [OutputFormat::Json, OutputFormat::Ndjson] {
        let mock = MockServer::start().await;
        let tmp = tempfile::TempDir::new().unwrap();
        let config_path = config_path(&tmp, &mock.uri(), None);
        Mock::given(method("GET"))
            .and(path("/rest/login"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({"token": "synthetic-login-token"})),
            )
            .mount(&mock)
            .await;
        Mock::given(method("GET"))
            .and(path("/rest/logout"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({})))
            .mount(&mock)
            .await;
        let ctx = CommandContext::new(Some("test"), format, None)
            .with_config_path_override(Some(config_path));
        let login = AuthAction::Login {
            email: "synthetic-user@example.test".into(),
            password: Some("synthetic-password".into()),
            password_env: None,
            password_stdin: false,
            restrict_login: false,
        };
        for (action, verb) in [(&login, "logged-in"), (&AuthAction::Logout, "logged-out")] {
            let mut io = CapturedIo::new();
            super::execute(action, &ctx, &mut io.writers())
                .await
                .unwrap();
            let value: serde_json::Value = if format == OutputFormat::Json {
                crate::test_helpers::json_envelope_data(io.out_str())
            } else {
                assert_eq!(io.out_str().lines().count(), 1);
                serde_json::from_str(io.out_str()).unwrap()
            };
            assert_eq!(
                value,
                serde_json::json!({"server": "test", "resource": "auth", "action": verb})
            );
            for secret in [
                "synthetic-login-token",
                "synthetic-password",
                "synthetic-user@example.test",
            ] {
                assert!(!io.out_str().contains(secret));
                assert!(!io.err_str().contains(secret));
            }
        }
    }
}
