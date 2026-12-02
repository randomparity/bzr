#![expect(clippy::unwrap_used)]

//! Direct tests for the `config rename-server` leaf. Local-only command.

use crate::cli::ConfigAction;
use crate::commands::config::execute;
use crate::commands::runtime::invocation::CommandContext;
use crate::error::BzrError;
use crate::test_helpers::{
    load_config_unvalidated_at, run_config_action_json_at, seed_inline_server_at,
    setup_empty_isolated_env, CapturedIo,
};
use crate::types::output::OutputFormat;

use std::path::Path;

/// A command context pinned to an explicit config path, so config resolution
/// never consults `XDG_CONFIG_HOME` and the test needs no `ENV_LOCK`
/// (ADR-0002).
fn ctx_at(config_path: &Path, format: OutputFormat) -> CommandContext {
    CommandContext::new(None, format, None)
        .with_config_path_override(Some(config_path.to_path_buf()))
}

// One keychain `service` per keyring-touching test. `install_test_store`
// memoizes a single process-global store keyed on `(service, account)`, and
// server names are load-bearing assertions that repeat across these suites
// ("keepme" is also used by the remove tests). With `ENV_LOCK` no longer
// serializing whole test bodies, a unique service is what keeps the keys
// disjoint.
#[cfg(feature = "keyring")]
const RENAME_MOVES_SERVICE: &str = "bzr-834-rename-moves";
#[cfg(feature = "keyring")]
const RENAME_EXPLICIT_SERVICE: &str = "bzr-834-rename-explicit-acct";
#[cfg(feature = "keyring")]
const RENAME_CRED_LESS_SERVICE: &str = "bzr-834-rename-cred-less";

#[tokio::test]
async fn rename_server_preserves_inline_credentials() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    seed_inline_server_at(
        &config_path,
        "stage",
        "https://stage.example.com",
        "secret-key",
    )
    .await;

    let json = run_config_action_json_at(
        &config_path,
        ConfigAction::RenameServer {
            old: "stage".into(),
            new: "staging".into(),
        },
    )
    .await;
    assert_eq!(json["action"], "renamed");
    assert_eq!(json["name"], "staging");
    assert_eq!(json["previous_name"], "stage");

    let config = load_config_unvalidated_at(&config_path);
    assert!(!config.servers.contains_key("stage"));
    let server = &config.servers["staging"];
    assert_eq!(server.url, "https://stage.example.com");
    assert_eq!(server.api_key.as_deref(), Some("secret-key"));
    // Renamed server was the only one, so it stays the default.
    assert_eq!(config.default_server.as_deref(), Some("staging"));
}

#[tokio::test]
async fn rename_server_updates_default_pointer() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    seed_inline_server_at(&config_path, "a", "https://a.example.com", "x").await;
    seed_inline_server_at(&config_path, "b", "https://b.example.com", "y").await;
    // "a" is default; rename it and confirm the pointer follows.
    run_config_action_json_at(
        &config_path,
        ConfigAction::RenameServer {
            old: "a".into(),
            new: "a2".into(),
        },
    )
    .await;
    let config = load_config_unvalidated_at(&config_path);
    assert_eq!(config.default_server.as_deref(), Some("a2"));
    assert!(config.servers.contains_key("a2"));
    assert!(config.servers.contains_key("b"));
}

#[tokio::test]
async fn rename_server_old_missing_errors() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    seed_inline_server_at(&config_path, "real", "https://real.example.com", "x").await;
    let mut io = CapturedIo::new();
    let result = execute(
        &ConfigAction::RenameServer {
            old: "ghost".into(),
            new: "new".into(),
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut io.writers(),
    )
    .await;
    assert!(matches!(result, Err(BzrError::Config(_))));
}

#[tokio::test]
async fn rename_server_new_exists_errors() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    seed_inline_server_at(&config_path, "a", "https://a.example.com", "x").await;
    seed_inline_server_at(&config_path, "b", "https://b.example.com", "y").await;
    let mut io = CapturedIo::new();
    let result = execute(
        &ConfigAction::RenameServer {
            old: "a".into(),
            new: "b".into(),
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut io.writers(),
    )
    .await;
    assert!(matches!(result, Err(BzrError::Config(_))));
    assert!(
        result.unwrap_err().to_string().contains("already exists"),
        "renaming onto an existing alias must report the collision"
    );
}

#[tokio::test]
async fn rename_server_same_name_errors() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    seed_inline_server_at(&config_path, "same", "https://same.example.com", "x").await;
    let mut io = CapturedIo::new();
    let result = execute(
        &ConfigAction::RenameServer {
            old: "same".into(),
            new: "same".into(),
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut io.writers(),
    )
    .await;
    let err = result.unwrap_err();
    assert!(matches!(err, BzrError::Config(_)));
    assert!(err.to_string().contains("must differ"));
    // The server is untouched.
    assert!(load_config_unvalidated_at(&config_path)
        .servers
        .contains_key("same"));
}

#[tokio::test]
async fn rename_server_table_output_reports_human_summary() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    seed_inline_server_at(&config_path, "stage", "https://stage.example.com", "x").await;

    let mut io = CapturedIo::new();
    execute(
        &ConfigAction::RenameServer {
            old: "stage".into(),
            new: "staging".into(),
        },
        &ctx_at(&config_path, OutputFormat::Table),
        &mut io.writers(),
    )
    .await
    .unwrap();

    let out = io.out_str();
    assert!(out.contains("Renamed server 'stage' to 'staging'."));
    assert!(out.contains("Config file:"));
}

#[cfg(feature = "keyring")]
#[tokio::test]
async fn rename_server_moves_keyring_secret() {
    use crate::test_helpers::seed_keyring_secret_at;

    let (_tmp, config_path) = setup_empty_isolated_env();
    crate::credentials::keyring::install_test_store();
    seed_inline_server_at(&config_path, "oldname", "https://kr.example.com", "inline").await;
    seed_keyring_secret_at(&config_path, "oldname", "kr-secret", RENAME_MOVES_SERVICE).await;

    run_config_action_json_at(
        &config_path,
        ConfigAction::RenameServer {
            old: "oldname".into(),
            new: "newname".into(),
        },
    )
    .await;

    let config = load_config_unvalidated_at(&config_path);
    assert!(config.servers.contains_key("newname"));
    assert!(config.servers["newname"].api_key_keyring.is_some());
    // Secret reachable under the new default account, gone under the old.
    assert_eq!(
        crate::credentials::keyring::retrieve(RENAME_MOVES_SERVICE, "newname").unwrap(),
        "kr-secret"
    );
    assert!(crate::credentials::keyring::retrieve(RENAME_MOVES_SERVICE, "oldname").is_err());
}

/// Kill `kr.account.is_none() → true` mutant (rename.rs:39): when the
/// keyring entry uses an **explicit** account the secret belongs to that
/// account, not the server-name default, so the rename must NOT move it.
/// With the mutant (guard always true) the move fires unconditionally,
/// attempting to retrieve from the default account and failing / corrupting.
#[cfg(feature = "keyring")]
#[tokio::test]
async fn rename_server_does_not_move_explicitly_accounted_keyring_secret() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    crate::credentials::keyring::install_test_store();

    // Seed a server with an inline key first, then manually swap it for a
    // keyring entry with an explicit account so the rename guard condition
    // is `account.is_some()` (guard should be false → no move).
    seed_inline_server_at(&config_path, "svc", "https://svc.example.com", "dummy").await;

    // Replace the inline key with a keyring ref that has an explicit account.
    crate::test_helpers::update_config_without_validation_at(&config_path, |config| {
        let srv = config.servers.get_mut("svc").unwrap();
        srv.api_key = None;
        srv.api_key_keyring = Some(crate::config::KeyringRef {
            service: Some(RENAME_EXPLICIT_SERVICE.into()),
            account: Some("explicit-acct".into()),
        });
        Ok(())
    })
    .unwrap();

    // Store the real secret under the explicit account so we can verify
    // it is not disturbed.
    crate::credentials::keyring::store(RENAME_EXPLICIT_SERVICE, "explicit-acct", "explicit-secret")
        .unwrap();

    // Rename — must succeed and must NOT touch the keyring entry.
    let json = run_config_action_json_at(
        &config_path,
        ConfigAction::RenameServer {
            old: "svc".into(),
            new: "svc2".into(),
        },
    )
    .await;
    assert_eq!(json["action"], "renamed");

    // The secret must still be reachable under the original explicit account.
    assert_eq!(
        crate::credentials::keyring::retrieve(RENAME_EXPLICIT_SERVICE, "explicit-acct").unwrap(),
        "explicit-secret",
        "rename must not move a keyring entry that uses an explicit account"
    );
    // And must NOT have been mirrored to the new server name.
    assert!(
        crate::credentials::keyring::retrieve(RENAME_EXPLICIT_SERVICE, "svc2").is_err(),
        "rename must not create a server-name entry when account is explicit"
    );
}

/// Regression (#300): rename must also succeed when an unrelated server is
/// credential-less on disk (same `read_unvalidated` + non-validating write
/// path as remove).
#[cfg(feature = "keyring")]
#[tokio::test]
async fn rename_server_succeeds_with_other_credential_less_server() {
    use crate::test_helpers::seed_keyring_secret_at;

    let (_tmp, config_path) = setup_empty_isolated_env();
    crate::credentials::keyring::install_test_store();
    seed_inline_server_at(&config_path, "keepme", "https://keep.example.com", "k").await;
    seed_inline_server_at(&config_path, "rename-me", "https://r.example.com", "r").await;
    seed_keyring_secret_at(&config_path, "keepme", "s", RENAME_CRED_LESS_SERVICE).await;
    execute(
        &ConfigAction::UnsetKeyring {
            name: "keepme".into(),
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut CapturedIo::new().writers(),
    )
    .await
    .unwrap();

    let mut io = CapturedIo::new();
    let result = execute(
        &ConfigAction::RenameServer {
            old: "rename-me".into(),
            new: "renamed".into(),
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut io.writers(),
    )
    .await;
    assert!(
        result.is_ok(),
        "rename must not fail because an unrelated server is credential-less: {result:?}"
    );
    let config = load_config_unvalidated_at(&config_path);
    assert!(config.servers.contains_key("renamed"));
    assert!(!config.servers.contains_key("rename-me"));
}

/// `rename-server` must still work when an unrelated server is *structurally
/// invalid* — the case the validation bypass exists for. See
/// `remove_server_succeeds_with_other_structurally_invalid_server` for why the
/// credential-less sibling test does not cover this.
#[tokio::test]
async fn rename_server_succeeds_with_other_structurally_invalid_server() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    seed_inline_server_at(&config_path, "broken", "https://broken.example.com", "b").await;
    seed_inline_server_at(&config_path, "rename-me", "https://rename.example.com", "r").await;

    // Hand-edited state: two credential sources on one server.
    crate::test_helpers::update_config_without_validation_at(&config_path, |config| {
        config.servers.get_mut("broken").unwrap().api_key_env = Some("BROKEN_KEY".into());
        Ok(())
    })
    .unwrap();

    let mut io = CapturedIo::new();
    let result = execute(
        &ConfigAction::RenameServer {
            old: "rename-me".into(),
            new: "renamed".into(),
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut io.writers(),
    )
    .await;
    assert!(
        result.is_ok(),
        "rename must not be blocked by an unrelated invalid server: {result:?}"
    );

    let config = load_config_unvalidated_at(&config_path);
    assert!(config.servers.contains_key("renamed"));
    assert!(!config.servers.contains_key("rename-me"));
    assert!(config.servers.contains_key("broken"));
}

#[cfg(feature = "keyring")]
fn rename_keyring_fixture(
    service: &str,
    survivor_account: Option<&str>,
) -> (tempfile::TempDir, std::path::PathBuf) {
    use crate::config::{Config, KeyringRef, ServerConfig};
    crate::credentials::keyring::install_test_store();
    let (tmp, path) = setup_empty_isolated_env();
    Config::update_locked_without_validation_at(Some(&path), |config| {
        config.default_server = Some("old".into());
        config.servers.insert(
            "old".into(),
            ServerConfig {
                url: "https://source.invalid".into(),
                api_key_keyring: Some(KeyringRef {
                    service: Some(service.into()),
                    account: None,
                }),
                ..ServerConfig::default()
            },
        );
        if let Some(account) = survivor_account {
            config.servers.insert(
                "keep".into(),
                ServerConfig {
                    url: "https://survivor.invalid".into(),
                    api_key: Some("invalid-survivor-source".into()),
                    api_key_keyring: Some(KeyringRef {
                        service: Some(service.into()),
                        account: Some(account.into()),
                    }),
                    ..ServerConfig::default()
                },
            );
        }
        Ok(())
    })
    .unwrap();
    (tmp, path)
}

#[cfg(feature = "keyring")]
#[tokio::test]
async fn rename_server_preserves_shared_source() {
    use crate::credentials::keyring;
    let service = "q996-rename-shared";
    let (_tmp, path) = rename_keyring_fixture(service, Some("old"));
    keyring::store(service, "old", "inert-source").unwrap();
    let result = super::handle(
        "old",
        "new",
        &ctx_at(&path, OutputFormat::Json),
        &mut CapturedIo::new().writers(),
    );
    let source = keyring::retrieve(service, "old");
    let destination = keyring::retrieve(service, "new");
    keyring::delete(service, "old").unwrap();
    keyring::delete(service, "new").unwrap();
    result.unwrap();
    assert_eq!(source.unwrap(), "inert-source");
    assert_eq!(destination.unwrap(), "inert-source");
    let config = load_config_unvalidated_at(&path);
    assert!(config.servers.contains_key("new"));
    assert!(!config.servers.contains_key("old"));
    assert!(config.servers["keep"].api_key_keyring.is_some());
    assert_eq!(config.default_server.as_deref(), Some("new"));
}

#[cfg(feature = "keyring")]
#[tokio::test]
async fn rename_server_refuses_occupied_destination_even_for_equal_secret() {
    use crate::credentials::keyring;
    for (service, destination_secret) in [
        ("q996-rename-equal", "inert-source"),
        ("q996-rename-different", "inert-destination"),
    ] {
        let (_tmp, path) = rename_keyring_fixture(service, None);
        let before = std::fs::read(&path).unwrap();
        keyring::store(service, "old", "inert-source").unwrap();
        keyring::store(service, "new", destination_secret).unwrap();
        let result = super::handle(
            "old",
            "new",
            &ctx_at(&path, OutputFormat::Json),
            &mut CapturedIo::new().writers(),
        );
        let source = keyring::retrieve(service, "old");
        let destination = keyring::retrieve(service, "new");
        keyring::delete(service, "old").unwrap();
        keyring::delete(service, "new").unwrap();
        assert!(result.unwrap_err().to_string().contains("already exists"));
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(source.unwrap(), "inert-source");
        assert_eq!(destination.unwrap(), destination_secret);
    }
}

#[cfg(feature = "keyring")]
#[tokio::test]
async fn rename_server_refuses_referenced_destination_before_source_read() {
    let service = "q996-rename-protected";
    let (_tmp, path) = rename_keyring_fixture(service, Some("new"));
    let _fault = crate::credentials::keyring::fail_test_operation(
        service,
        "new",
        crate::credentials::keyring::TestOperation::Read,
    );
    let before = std::fs::read(&path).unwrap();
    // Neither backend entry exists: the reference check must win over missing source.
    let err = super::handle(
        "old",
        "new",
        &ctx_at(&path, OutputFormat::Json),
        &mut CapturedIo::new().writers(),
    )
    .unwrap_err();
    assert!(
        err.to_string()
            .contains("referenced by a configured server"),
        "{err}"
    );
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[cfg(feature = "keyring")]
#[tokio::test]
async fn rename_server_preserves_source_on_backend_failure() {
    use crate::credentials::keyring::{self, TestOperation};
    for (service, account, operation) in [
        ("q996-rename-read-destination", "new", TestOperation::Read),
        ("q996-rename-read-source", "old", TestOperation::Read),
        ("q996-rename-copy", "new", TestOperation::Write),
    ] {
        let (_tmp, path) = rename_keyring_fixture(service, None);
        let before = std::fs::read(&path).unwrap();
        keyring::store(service, "old", "inert-source").unwrap();
        let fault = keyring::fail_test_operation(service, account, operation);
        let result = super::handle(
            "old",
            "new",
            &ctx_at(&path, OutputFormat::Json),
            &mut CapturedIo::new().writers(),
        );
        drop(fault);
        let source = keyring::retrieve(service, "old");
        let destination = keyring::retrieve(service, "new");
        keyring::delete(service, "old").unwrap();
        keyring::delete(service, "new").unwrap();
        assert!(result
            .unwrap_err()
            .to_string()
            .contains(&format!("inert injected {operation:?} failure")));
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(source.unwrap(), "inert-source");
        assert!(destination.is_err());
    }
}

#[cfg(feature = "keyring")]
#[tokio::test]
async fn rename_server_missing_source_does_not_create_destination() {
    use crate::credentials::keyring;
    let service = "q996-rename-missing";
    let (_tmp, path) = rename_keyring_fixture(service, None);
    let before = std::fs::read(&path).unwrap();
    let err = super::handle(
        "old",
        "new",
        &ctx_at(&path, OutputFormat::Json),
        &mut CapturedIo::new().writers(),
    )
    .unwrap_err();
    assert!(err.to_string().contains("no API key found"));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert!(keyring::retrieve(service, "new").is_err());
}

#[cfg(feature = "keyring")]
#[tokio::test]
async fn rename_server_pre_replace_failure_retains_source_and_copy() {
    use crate::credentials::keyring;
    let service = "q996-rename-write-failure";
    let (_tmp, path) = rename_keyring_fixture(service, None);
    let before = std::fs::read(&path).unwrap();
    keyring::store(service, "old", "inert-source").unwrap();
    crate::config::set_fail_after_temp(true);
    let result = super::handle(
        "old",
        "new",
        &ctx_at(&path, OutputFormat::Json),
        &mut CapturedIo::new().writers(),
    );
    crate::config::set_fail_after_temp(false);
    let source = keyring::retrieve(service, "old");
    let destination = keyring::retrieve(service, "new");
    // A retry must refuse the orphan, preserving both secrets and the old config.
    let retry = super::handle(
        "old",
        "new",
        &ctx_at(&path, OutputFormat::Json),
        &mut CapturedIo::new().writers(),
    );
    keyring::delete(service, "old").unwrap();
    keyring::delete(service, "new").unwrap();
    assert!(result
        .unwrap_err()
        .to_string()
        .contains("injected post-temp failure"));
    assert!(retry.unwrap_err().to_string().contains("already exists"));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(source.unwrap(), "inert-source");
    assert_eq!(destination.unwrap(), "inert-source");
}

#[cfg(feature = "keyring")]
#[tokio::test]
async fn rename_server_cleanup_failure_occurs_after_commit() {
    use crate::credentials::keyring::{self, TestOperation};
    let service = "q996-rename-cleanup";
    let (_tmp, path) = rename_keyring_fixture(service, None);
    keyring::store(service, "old", "inert-source").unwrap();
    let fault = keyring::fail_test_operation(service, "old", TestOperation::Delete);
    let result = super::handle(
        "old",
        "new",
        &ctx_at(&path, OutputFormat::Json),
        &mut CapturedIo::new().writers(),
    );
    drop(fault);
    let source = keyring::retrieve(service, "old");
    let destination = keyring::retrieve(service, "new");
    keyring::delete(service, "old").unwrap();
    keyring::delete(service, "new").unwrap();
    assert!(result
        .unwrap_err()
        .to_string()
        .contains("inert injected Delete failure"));
    assert_eq!(source.unwrap(), "inert-source");
    assert_eq!(destination.unwrap(), "inert-source");
    let config = load_config_unvalidated_at(&path);
    assert!(config.servers.contains_key("new"));
    assert!(!config.servers.contains_key("old"));
    assert_eq!(config.default_server.as_deref(), Some("new"));
}

#[cfg(feature = "keyring")]
#[tokio::test]
async fn rename_server_name_collision_precedes_backend_access() {
    use crate::credentials::keyring::{self, TestOperation};
    let service = "q996-rename-name-check";
    let (_tmp, path) = rename_keyring_fixture(service, None);
    crate::config::Config::update_locked_without_validation_at(Some(&path), |config| {
        config
            .servers
            .insert("new".into(), crate::config::ServerConfig::default());
        Ok(())
    })
    .unwrap();
    let before = std::fs::read(&path).unwrap();
    let _fault = keyring::fail_test_operation(service, "new", TestOperation::Read);
    let err = super::handle(
        "old",
        "new",
        &ctx_at(&path, OutputFormat::Json),
        &mut CapturedIo::new().writers(),
    )
    .unwrap_err();
    assert!(err.to_string().contains("server 'new' already exists"));
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[cfg(feature = "keyring")]
#[tokio::test]
async fn rename_server_explicit_account_needs_no_backend_entry() {
    use crate::credentials::keyring::{self, TestOperation};
    let service = "q996-rename-explicit-no-entry";
    let (_tmp, path) = rename_keyring_fixture(service, Some("shared"));
    crate::config::Config::update_locked_without_validation_at(Some(&path), |config| {
        config
            .servers
            .get_mut("old")
            .unwrap()
            .api_key_keyring
            .as_mut()
            .unwrap()
            .account = Some("shared".into());
        Ok(())
    })
    .unwrap();
    let _fault = keyring::fail_test_operation(service, "new", TestOperation::Read);
    super::handle(
        "old",
        "new",
        &ctx_at(&path, OutputFormat::Json),
        &mut CapturedIo::new().writers(),
    )
    .unwrap();
    let config = load_config_unvalidated_at(&path);
    assert_eq!(
        config.servers["new"]
            .api_key_keyring
            .as_ref()
            .unwrap()
            .account
            .as_deref(),
        Some("shared")
    );
    assert!(keyring::retrieve(service, "shared").is_err());
}

#[cfg(feature = "keyring")]
#[tokio::test]
async fn rename_server_compares_effective_pairs_for_source_cleanup() {
    use crate::config::KeyringRef;
    use crate::credentials::keyring::{self, TestOperation};
    let cases = [
        (None, Some("bzr"), "old", true),
        (Some("bzr"), None, "old", true),
        (
            Some("q996-rename-service"),
            Some("q996-other-service"),
            "old",
            false,
        ),
        (
            Some("q996-rename-account"),
            Some("q996-rename-account"),
            "other",
            false,
        ),
    ];
    for (service, survivor_service, account, shared) in cases {
        let service_name = service.unwrap_or("bzr");
        let survivor_service_name = survivor_service.unwrap_or("bzr");
        let (_tmp, path) = rename_keyring_fixture(service_name, Some(account));
        crate::config::Config::update_locked_without_validation_at(Some(&path), |config| {
            config.servers.get_mut("old").unwrap().api_key_keyring = Some(KeyringRef {
                service: service.map(str::to_owned),
                account: None,
            });
            config
                .servers
                .get_mut("keep")
                .unwrap()
                .api_key_keyring
                .as_mut()
                .unwrap()
                .service = survivor_service.map(str::to_owned);
            Ok(())
        })
        .unwrap();
        keyring::store(service_name, "old", "inert-source").unwrap();
        keyring::store(survivor_service_name, account, "inert-source").unwrap();
        let fault = shared
            .then(|| keyring::fail_test_operation(service_name, "old", TestOperation::Delete));
        let result = super::handle(
            "old",
            "new",
            &ctx_at(&path, OutputFormat::Json),
            &mut CapturedIo::new().writers(),
        );
        drop(fault);
        let source = keyring::retrieve(service_name, "old");
        let destination = keyring::retrieve(service_name, "new");
        let survivor = keyring::retrieve(survivor_service_name, account);
        keyring::delete(service_name, "old").unwrap();
        keyring::delete(service_name, "new").unwrap();
        keyring::delete(survivor_service_name, account).unwrap();
        result.unwrap();
        assert_eq!(source.is_ok(), shared);
        assert_eq!(destination.unwrap(), "inert-source");
        assert_eq!(survivor.unwrap(), "inert-source");
    }
}
