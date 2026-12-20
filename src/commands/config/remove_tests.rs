#![expect(clippy::unwrap_used)]

//! Direct tests for the `config remove-server` leaf. Local-only command.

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

// One keychain `service` per keyring-touching test; see the note in
// `rename_tests.rs`. `remove_server_deletes_the_entry_named_by_the_removed_server`
// deliberately keeps the DEFAULT service for its decoy — proving the command
// reads the entry's explicit coordinates instead of falling back to defaults is
// the property under test — so the sibling that also used ("bzr", "dropme")
// moves here instead.
#[cfg(feature = "keyring")]
const REMOVE_DELETES_ENTRY_SERVICE: &str = "bzr-834-remove-deletes-entry";
#[cfg(feature = "keyring")]
const REMOVE_CRED_LESS_SERVICE: &str = "bzr-834-remove-cred-less";
#[cfg(feature = "keyring")]
const REMOVE_WRITE_FAILS_SERVICE: &str = "bzr-834-remove-write-fails";

#[tokio::test]
async fn remove_server_deletes_non_default_entry() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    seed_inline_server_at(&config_path, "keep", "https://keep.example.com", "k").await;
    seed_inline_server_at(&config_path, "drop", "https://drop.example.com", "d").await;
    // "keep" is the default (first added).

    let json = run_config_action_json_at(
        &config_path,
        ConfigAction::RemoveServer {
            name: "drop".into(),
        },
    )
    .await;
    assert_eq!(json["action"], "removed");
    assert_eq!(json["name"], "drop");
    assert_eq!(json["resource"], "server");

    let config = load_config_unvalidated_at(&config_path);
    assert!(!config.servers.contains_key("drop"));
    assert!(config.servers.contains_key("keep"));
    assert_eq!(config.default_server.as_deref(), Some("keep"));
}

#[tokio::test]
async fn remove_server_missing_errors() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    seed_inline_server_at(&config_path, "only", "https://only.example.com", "x").await;

    let mut io = CapturedIo::new();
    let result = execute(
        &ConfigAction::RemoveServer {
            name: "ghost".into(),
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut io.writers(),
    )
    .await;
    assert!(matches!(result, Err(BzrError::Config(_))));
}

#[tokio::test]
async fn remove_server_default_with_others_refuses() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    seed_inline_server_at(&config_path, "a", "https://a.example.com", "x").await;
    seed_inline_server_at(&config_path, "b", "https://b.example.com", "y").await;
    // "a" is the default (first added); removing it while "b" remains is refused.

    let mut io = CapturedIo::new();
    let result = execute(
        &ConfigAction::RemoveServer { name: "a".into() },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut io.writers(),
    )
    .await;
    assert!(matches!(result, Err(BzrError::Config(_))));
    // Nothing was removed.
    assert!(load_config_unvalidated_at(&config_path)
        .servers
        .contains_key("a"));
}

#[tokio::test]
async fn remove_server_only_server_clears_default() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    seed_inline_server_at(&config_path, "solo", "https://solo.example.com", "x").await;

    let json = run_config_action_json_at(
        &config_path,
        ConfigAction::RemoveServer {
            name: "solo".into(),
        },
    )
    .await;
    assert_eq!(json["action"], "removed");

    let config = load_config_unvalidated_at(&config_path);
    assert!(config.servers.is_empty());
    assert!(config.default_server.is_none());
}

#[tokio::test]
async fn remove_server_table_output_reports_human_summary() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    seed_inline_server_at(&config_path, "solo", "https://solo.example.com", "x").await;

    let mut io = CapturedIo::new();
    execute(
        &ConfigAction::RemoveServer {
            name: "solo".into(),
        },
        &ctx_at(&config_path, OutputFormat::Table),
        &mut io.writers(),
    )
    .await
    .unwrap();

    let out = io.out_str();
    assert!(out.contains("Removed server 'solo'."));
    assert!(out.contains("Config file:"));
}

#[cfg(feature = "keyring")]
#[tokio::test]
async fn remove_server_deletes_keyring_entry() {
    use crate::test_helpers::seed_keyring_secret_at;

    let (_tmp, config_path) = setup_empty_isolated_env();
    crate::credentials::keyring::install_test_store();
    seed_inline_server_at(&config_path, "kr", "https://kr.example.com", "inline").await;
    seed_keyring_secret_at(
        &config_path,
        "kr",
        "kr-secret",
        REMOVE_DELETES_ENTRY_SERVICE,
    )
    .await;
    seed_inline_server_at(&config_path, "other", "https://other.invalid", "fixture").await;
    let mut io = CapturedIo::new();
    let err = execute(
        &ConfigAction::RemoveServer { name: "kr".into() },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut io.writers(),
    )
    .await
    .unwrap_err();
    assert!(matches!(err, BzrError::Config(_)));
    assert_eq!(
        crate::credentials::keyring::retrieve(REMOVE_DELETES_ENTRY_SERVICE, "kr").unwrap(),
        "kr-secret"
    );

    run_config_action_json_at(
        &config_path,
        ConfigAction::SetDefault {
            name: "other".into(),
        },
    )
    .await;
    run_config_action_json_at(
        &config_path,
        ConfigAction::RemoveServer { name: "kr".into() },
    )
    .await;

    let config = load_config_unvalidated_at(&config_path);
    assert!(!config.servers.contains_key("kr"));
    // Keychain entry is gone — retrieve now fails.
    assert!(crate::credentials::keyring::retrieve(REMOVE_DELETES_ENTRY_SERVICE, "kr").is_err());
}

/// Regression (#300): managing one server must succeed even when an
/// unrelated server is credential-less on disk (the state `unset-keyring`
/// leaves behind). `update_locked`'s whole-config validation would reject
/// the write; remove must use the non-validating path.
#[cfg(feature = "keyring")]
#[tokio::test]
async fn remove_server_succeeds_with_other_credential_less_server() {
    use crate::test_helpers::seed_keyring_secret_at;

    let (_tmp, config_path) = setup_empty_isolated_env();
    crate::credentials::keyring::install_test_store();
    seed_inline_server_at(&config_path, "keepme", "https://keep.example.com", "k").await;
    seed_inline_server_at(&config_path, "dropme", "https://drop.example.com", "d").await;
    // Make "keepme" credential-less via unset-keyring after moving it to keyring.
    seed_keyring_secret_at(&config_path, "keepme", "s", REMOVE_CRED_LESS_SERVICE).await;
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
        &ConfigAction::RemoveServer {
            name: "dropme".into(),
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut io.writers(),
    )
    .await;
    assert!(
        result.is_ok(),
        "remove must not fail because an unrelated server is credential-less: {result:?}"
    );
    let config = load_config_unvalidated_at(&config_path);
    assert!(!config.servers.contains_key("dropme"));
    assert!(config.servers.contains_key("keepme"));
}

/// `remove-server` must still work when an unrelated server is *structurally
/// invalid* — the case the validation bypass exists for.
///
/// A hand-edited config can carry a server with conflicting credential sources
/// (`api_key` and `api_key_env` both set), which whole-config validation
/// rejects. Removal cannot worsen that, so it must not be blocked by it —
/// otherwise the CLI cannot repair a config it can no longer load.
///
/// The sibling `remove_server_succeeds_with_other_credential_less_server` does
/// not cover this: a credential-less server is structurally *valid*, so that
/// test passes on the validating path too.
#[tokio::test]
async fn remove_server_succeeds_with_other_structurally_invalid_server() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    seed_inline_server_at(&config_path, "broken", "https://broken.example.com", "b").await;
    seed_inline_server_at(&config_path, "dropme", "https://drop.example.com", "d").await;

    // Hand-edited state: two credential sources on one server.
    crate::test_helpers::update_config_without_validation_at(&config_path, |config| {
        config.servers.get_mut("broken").unwrap().api_key_env = Some("BROKEN_KEY".into());
        Ok(())
    })
    .unwrap();

    let mut io = CapturedIo::new();
    let result = execute(
        &ConfigAction::RemoveServer {
            name: "dropme".into(),
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut io.writers(),
    )
    .await;
    assert!(
        result.is_ok(),
        "remove must not be blocked by an unrelated invalid server: {result:?}"
    );

    let config = load_config_unvalidated_at(&config_path);
    assert!(!config.servers.contains_key("dropme"));
    assert!(config.servers.contains_key("broken"));
}

/// A failed config write must not destroy the keychain secret.
///
/// The delete runs only after the write commits, so a server that is still in
/// the config still has its credential. The reverse order loses the secret with
/// nothing left pointing at it.
#[cfg(feature = "keyring")]
#[tokio::test]
async fn remove_server_keeps_the_secret_when_the_config_write_fails() {
    use crate::test_helpers::seed_keyring_secret_at;

    crate::credentials::keyring::install_test_store();
    let (_tmp, config_path) = setup_empty_isolated_env();

    seed_inline_server_at(&config_path, "dropme", "https://drop.example.com", "d").await;
    seed_keyring_secret_at(
        &config_path,
        "dropme",
        "drop-secret",
        REMOVE_WRITE_FAILS_SERVICE,
    )
    .await;
    let saved_config = std::fs::read(&config_path).unwrap();

    crate::config::set_fail_after_temp(true);
    let result = execute(
        &ConfigAction::RemoveServer {
            name: "dropme".into(),
        },
        &ctx_at(&config_path, OutputFormat::Json).with_assume_yes(true),
        &mut CapturedIo::new().writers(),
    )
    .await;

    crate::config::set_fail_after_temp(false);

    let secret = crate::credentials::keyring::retrieve(REMOVE_WRITE_FAILS_SERVICE, "dropme");
    crate::credentials::keyring::delete(REMOVE_WRITE_FAILS_SERVICE, "dropme").unwrap();

    let error = result.unwrap_err();
    assert_eq!(error.exit_code(), 6);
    let message = error.to_string();
    assert!(message.contains("rename config temp file"), "{message}");
    assert!(
        message.contains("injected post-temp failure (test)"),
        "{message}"
    );
    assert_eq!(
        std::fs::read(&config_path).unwrap(),
        saved_config,
        "failed removal must preserve the profile and its keyring reference"
    );
    assert_eq!(secret.unwrap(), "drop-secret");
}

/// The keychain coordinates come from the server entry being removed, resolved
/// from the locked read rather than the pre-lock snapshot.
///
/// A decoy secret sits at the *default* coordinates (`bzr` / server name). If
/// the command ever fell back to defaults instead of reading the entry's
/// explicit service/account, it would delete the decoy and leave the real
/// entry behind.
///
/// Note: the concurrent-modification window this guards (a `set-keyring`
/// landing between the snapshot and the lock) cannot be driven from a
/// single-threaded test without a hook in production code, so this pins the
/// resolution path rather than the race itself.
#[cfg(feature = "keyring")]
#[tokio::test]
async fn remove_server_deletes_the_entry_named_by_the_removed_server() {
    crate::credentials::keyring::install_test_store();
    // Retains ENV_LOCK: this test mutates the process-global
    // BZR_KEYRING_TEST_SECRET that `set-keyring` reads, which is the category
    // ADR-0002 keeps the lock for. It cannot delegate to `seed_keyring_secret_at`
    // (which takes the lock itself) because it needs an explicit `account`, so it
    // takes the lock directly. Config is still selected by explicit path, so no
    // XDG_CONFIG_HOME mutation is involved.
    let _lock = crate::ENV_LOCK.lock().await;
    let (_tmp, config_path) = setup_empty_isolated_env();

    seed_inline_server_at(&config_path, "dropme", "https://drop.example.com", "d").await;

    // SAFETY: Serialized via the ENV_LOCK guard held above.
    unsafe { std::env::set_var("BZR_KEYRING_TEST_SECRET", "real-secret") };
    execute(
        &ConfigAction::SetKeyring {
            api_key_env: Some("BZR_KEYRING_TEST_SECRET".into()),
            api_key_stdin: false,

            name: "dropme".into(),
            service: Some("custom-svc".into()),
            account: Some("custom-acct".into()),
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut CapturedIo::new().writers(),
    )
    .await
    .unwrap();
    // SAFETY: Serialized via the ENV_LOCK guard held above.
    unsafe { std::env::remove_var("BZR_KEYRING_TEST_SECRET") };

    crate::credentials::keyring::store("bzr", "dropme", "decoy").unwrap();

    execute(
        &ConfigAction::RemoveServer {
            name: "dropme".into(),
        },
        &ctx_at(&config_path, OutputFormat::Json).with_assume_yes(true),
        &mut CapturedIo::new().writers(),
    )
    .await
    .unwrap();

    assert!(
        crate::credentials::keyring::retrieve("custom-svc", "custom-acct").is_err(),
        "the entry named by the removed server must be deleted"
    );
    assert_eq!(
        crate::credentials::keyring::retrieve("bzr", "dropme").unwrap(),
        "decoy",
        "the default-coordinate entry must be untouched"
    );
    crate::credentials::keyring::delete("bzr", "dropme").unwrap();
}

#[test]
fn conditional_config_remove_preserves_missing_file_and_clears_dangling_default() {
    let (tmp, path) = setup_empty_isolated_env();
    assert!(super::remove_locked("old", Some(&path)).unwrap().is_none());
    assert!(!path.exists());

    let path = crate::test_helpers::write_config_to(
        &tmp,
        "default_server = 'old'\n\
         [servers.first]\nurl = 'https://first.invalid'\n\
         [servers.second]\nurl = 'https://second.invalid'\n",
    );
    super::remove_locked("old", Some(&path)).unwrap();
    let config = load_config_unvalidated_at(&path);
    assert!(config.default_server.is_none());
    assert!(config.servers.contains_key("first"));
    assert!(config.servers.contains_key("second"));
}

#[test]
fn remove_locked_refuses_current_default() {
    let (tmp, _) = setup_empty_isolated_env();
    let contents = "# keep formatting on refusal\ndefault_server = 'primary'\n\
                    [servers.primary]\nurl = 'https://primary.invalid'\n\
                    [servers.other]\nurl = 'https://other.invalid'\n";
    let path = crate::test_helpers::write_config_to(&tmp, contents);

    let err = super::remove_locked("primary", Some(&path)).unwrap_err();
    assert!(matches!(err, BzrError::Config(_)));
    assert!(err.to_string().contains("set-default"));
    assert_eq!(std::fs::read_to_string(path).unwrap(), contents);
}
#[cfg(feature = "keyring")]
#[tokio::test]
async fn remove_server_preserves_shared_keyring_coordinates() {
    use crate::config::KeyringRef;
    use crate::credentials::keyring;

    keyring::install_test_store();
    let cases = [
        (
            Some("q977-exact"),
            Some("account"),
            Some("q977-exact"),
            Some("account"),
            true,
        ),
        (
            None,
            Some("q977-service-omitted"),
            Some("bzr"),
            Some("q977-service-omitted"),
            true,
        ),
        (
            Some("bzr"),
            Some("q977-service-explicit"),
            None,
            Some("q977-service-explicit"),
            true,
        ),
        (
            Some("q977-account-omitted"),
            None,
            Some("q977-account-omitted"),
            Some("q977-removed"),
            true,
        ),
        (
            Some("q977-account-explicit"),
            Some("q977-survivor"),
            Some("q977-account-explicit"),
            None,
            true,
        ),
        (
            Some("q977-default-accounts"),
            None,
            Some("q977-default-accounts"),
            None,
            false,
        ),
        (
            Some("q977-service-left"),
            Some("account"),
            Some("q977-service-right"),
            Some("account"),
            false,
        ),
        (
            Some("q977-accounts"),
            Some("left"),
            Some("q977-accounts"),
            Some("right"),
            false,
        ),
    ];
    for (service, account, survivor_service, survivor_account, shared) in cases {
        let removed = KeyringRef {
            service: service.map(str::to_owned),
            account: account.map(str::to_owned),
        };
        let survivor = KeyringRef {
            service: survivor_service.map(str::to_owned),
            account: survivor_account.map(str::to_owned),
        };
        assert_keyring_reference_removal(removed, survivor, shared).await;
    }
}

#[cfg(feature = "keyring")]
async fn assert_keyring_reference_removal(
    removed: crate::config::KeyringRef,
    survivor: crate::config::KeyringRef,
    shared: bool,
) {
    use crate::credentials::keyring;

    let (_tmp, config_path) = setup_empty_isolated_env();
    seed_inline_server_at(
        &config_path,
        "q977-survivor",
        "https://keep.invalid",
        "inert",
    )
    .await;
    seed_inline_server_at(
        &config_path,
        "q977-removed",
        "https://drop.invalid",
        "inert",
    )
    .await;
    crate::test_helpers::update_config_without_validation_at(&config_path, |config| {
        for (name, entry) in [("q977-removed", &removed), ("q977-survivor", &survivor)] {
            let server = config.servers.get_mut(name).unwrap();
            server.api_key = None;
            server.api_key_keyring = Some(entry.clone());
        }
        // Invalid survivors still protect a reference on the repair path.
        if removed.service.as_deref() == Some("q977-exact") {
            config.servers.get_mut("q977-survivor").unwrap().api_key = Some("inert".into());
        }
        Ok(())
    })
    .unwrap();
    for (name, entry) in [("q977-removed", &removed), ("q977-survivor", &survivor)] {
        keyring::store(
            entry.service_or_default(),
            entry.account_or_default(name),
            "inert-removal-secret",
        )
        .unwrap();
    }

    run_config_action_json_at(
        &config_path,
        ConfigAction::RemoveServer {
            name: "q977-removed".into(),
        },
    )
    .await;
    let config = load_config_unvalidated_at(&config_path);
    assert!(!config.servers.contains_key("q977-removed"));
    assert!(config.servers.contains_key("q977-survivor"));
    assert_eq!(config.default_server.as_deref(), Some("q977-survivor"));
    let secret = keyring::retrieve(
        removed.service_or_default(),
        removed.account_or_default("q977-removed"),
    );
    if shared {
        assert_eq!(secret.unwrap(), "inert-removal-secret");
    } else {
        assert!(secret.is_err());
    }
    assert_eq!(
        keyring::retrieve(
            survivor.service_or_default(),
            survivor.account_or_default("q977-survivor")
        )
        .unwrap(),
        "inert-removal-secret"
    );
    run_config_action_json_at(
        &config_path,
        ConfigAction::RemoveServer {
            name: "q977-survivor".into(),
        },
    )
    .await;
    assert!(keyring::retrieve(
        survivor.service_or_default(),
        survivor.account_or_default("q977-survivor")
    )
    .is_err());
    let config = load_config_unvalidated_at(&config_path);
    assert!(config.servers.is_empty());
    assert!(config.default_server.is_none());
}

#[test]
fn remove_server_locked_snapshot_preserves_survivor_reference() {
    let (tmp, _) = setup_empty_isolated_env();
    let path = crate::test_helpers::write_config_to(
        &tmp,
        "default_server = 'unrelated'\n\
         [servers.unrelated]\nurl = 'https://default.invalid'\n\
         [servers.keep]\nurl = 'https://keep.invalid'\n\
         [servers.keep.api_key_keyring]\nservice = 'q977-snapshot'\naccount = 'shared'\n\
         [servers.drop]\nurl = 'https://drop.invalid'\n\
         [servers.drop.api_key_keyring]\nservice = 'q977-snapshot'\naccount = 'shared'\n",
    );
    assert!(super::remove_locked("drop", Some(&path)).unwrap().is_none());
    let config = load_config_unvalidated_at(&path);
    assert!(!config.servers.contains_key("drop"));
    assert!(config.servers.contains_key("keep"));
}
