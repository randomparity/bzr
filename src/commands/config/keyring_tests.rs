#![expect(clippy::unwrap_used)]

//! Direct tests for the `config set-keyring` / `unset-keyring` leaf.
//! Local-only command. The advisory existence and credential-source checks
//! run before any keychain access, so several error paths are testable
//! without the `keyring` feature.

use crate::cli::ConfigAction;
use crate::commands::config::execute;
use crate::commands::runtime::invocation::CommandContext;
use crate::error::BzrError;
use crate::test_helpers::{seed_inline_server_at, setup_empty_isolated_env, CapturedIo};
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
// these suites reuse server names ("prod" and "target" each appear twice here).
// With `ENV_LOCK` no longer serializing whole test bodies, a unique service is
// what keeps the keys disjoint.
//
// `unset_keyring_deletes_the_entry_named_by_the_server` is the deliberate
// exception: it plants a decoy at the DEFAULT coordinates to prove the command
// reads the entry's explicit service/account rather than falling back, so
// changing its service would delete the property under test. Its account
// ("named") is unique crate-wide, so it needs no help.
#[cfg(feature = "keyring")]
const STORES_REWRITES_SERVICE: &str = "bzr-834-keyring-stores-rewrites";
#[cfg(feature = "keyring")]
const TABLE_OUTPUT_SERVICE: &str = "bzr-834-keyring-table-output";
#[cfg(feature = "keyring")]
const UNSET_CLEARS_SERVICE: &str = "bzr-834-keyring-unset-clears";
#[cfg(feature = "keyring")]
const ROUNDTRIP_SERVICE: &str = "bzr-834-keyring-roundtrip";
#[cfg(feature = "keyring")]
const SET_DEFAULT_SERVICE: &str = "bzr-834-keyring-set-default";
#[cfg(feature = "keyring")]
const BLOCKED_INVALID_SERVICE: &str = "bzr-834-keyring-blocked-invalid";
#[cfg(feature = "keyring")]
const REPAIRS_DUAL_SERVICE: &str = "bzr-834-keyring-repairs-dual";
#[cfg(feature = "keyring")]
const UNSET_OTHER_INVALID_SERVICE: &str = "bzr-834-keyring-unset-other-invalid";
#[cfg(feature = "keyring")]
const RECRED_SERVICE: &str = "bzr-834-keyring-recred";
#[cfg(all(unix, feature = "keyring"))]
const WRITE_FAILS_SERVICE: &str = "bzr-834-keyring-write-fails";

#[tokio::test]
async fn set_keyring_missing_server_errors_before_keychain() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    let mut io = CapturedIo::new();
    let result = execute(
        &ConfigAction::SetKeyring {
            api_key_env: Some("BZR_KEYRING_TEST_SECRET".into()),
            api_key_stdin: false,

            name: "ghost".into(),
            service: None,
            account: None,
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut io.writers(),
    )
    .await;

    let err = result.unwrap_err();
    assert!(matches!(err, BzrError::Config(_)));
    assert!(err.to_string().contains("not found"));
    assert!(err.to_string().contains("set-server"));
}

#[tokio::test]
async fn unset_keyring_missing_server_errors() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    let mut io = CapturedIo::new();
    let result = execute(
        &ConfigAction::UnsetKeyring {
            name: "ghost".into(),
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut io.writers(),
    )
    .await;

    let err = result.unwrap_err();
    assert!(matches!(err, BzrError::Config(_)));
    assert!(err.to_string().contains("not found"));
}

#[tokio::test]
async fn unset_keyring_without_keyring_credential_errors() {
    let (_tmp, config_path) = setup_empty_isolated_env();
    // Inline-only server: there is no keychain credential to unset.
    seed_inline_server_at(
        &config_path,
        "inline-only",
        "https://inline.example.com",
        "secret",
    )
    .await;

    let mut io = CapturedIo::new();
    let result = execute(
        &ConfigAction::UnsetKeyring {
            name: "inline-only".into(),
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut io.writers(),
    )
    .await;

    let err = result.unwrap_err();
    assert!(matches!(err, BzrError::Config(_)));
    assert!(err.to_string().contains("no keyring credential"));
}

#[cfg(feature = "keyring")]
#[tokio::test]
async fn set_keyring_stores_secret_and_rewrites_config() {
    use crate::test_helpers::{load_config_at, seed_keyring_secret_at};

    crate::credentials::keyring::install_test_store();
    let (_tmp, config_path) = setup_empty_isolated_env();

    // Create an inline server first, then move it to the keychain.
    seed_inline_server_at(
        &config_path,
        "prod",
        "https://prod.example.com",
        "old-inline-value",
    )
    .await;
    seed_keyring_secret_at(
        &config_path,
        "prod",
        "new-keyring-value",
        STORES_REWRITES_SERVICE,
    )
    .await;

    // Config rewritten: inline cleared, api_key_keyring set.
    let config = load_config_at(&config_path);
    let server = &config.servers["prod"];
    assert!(server.api_key.is_none());
    assert!(server.api_key_env.is_none());
    assert!(server.api_key_keyring.is_some());

    // Resolving the API key now fetches from the test keychain.
    assert_eq!(
        crate::credentials::resolve_api_key(server, "prod").unwrap(),
        "new-keyring-value"
    );
    crate::credentials::keyring::delete(STORES_REWRITES_SERVICE, "prod").unwrap();
}

#[cfg(feature = "keyring")]
#[tokio::test]
async fn set_keyring_table_output_reports_human_summary() {
    // Retains ENV_LOCK: this test mutates the process-global
    // BZR_KEYRING_TEST_SECRET that `set-keyring` reads, which is the category
    // ADR-0002 keeps the lock for. It cannot delegate to `seed_keyring_secret_at`
    // (which takes the lock itself) because it asserts on *table* output and the
    // seeder runs `--json`, so it takes the lock directly. Config is still
    // selected by explicit path, so no XDG_CONFIG_HOME mutation is involved.
    let _lock = crate::ENV_LOCK.lock().await;
    let (_tmp, config_path) = setup_empty_isolated_env();
    crate::credentials::keyring::install_test_store();
    seed_inline_server_at(
        &config_path,
        "prod",
        "https://prod.example.com",
        "old-inline-value",
    )
    .await;

    let mut io = CapturedIo::new();
    // SAFETY: Serialized via the ENV_LOCK guard held above.
    unsafe { std::env::set_var("BZR_KEYRING_TEST_SECRET", "new-keyring-value") };
    execute(
        &ConfigAction::SetKeyring {
            api_key_env: Some("BZR_KEYRING_TEST_SECRET".into()),
            api_key_stdin: false,

            name: "prod".into(),
            service: Some(TABLE_OUTPUT_SERVICE.into()),
            account: None,
        },
        &ctx_at(&config_path, OutputFormat::Table),
        &mut io.writers(),
    )
    .await
    .unwrap();
    // SAFETY: Serialized via the ENV_LOCK guard held above.
    unsafe { std::env::remove_var("BZR_KEYRING_TEST_SECRET") };

    let out = io.out_str();
    assert!(out.contains("Stored API key for server 'prod' in OS keychain"));
    assert!(out.contains("Config file:"));
    crate::credentials::keyring::delete(TABLE_OUTPUT_SERVICE, "prod").unwrap();
}

#[cfg(feature = "keyring")]
#[tokio::test]
async fn unset_keyring_removes_secret_and_clears_config() {
    use crate::test_helpers::{load_config_at, seed_keyring_secret_at};

    crate::credentials::keyring::install_test_store();
    let (_tmp, config_path) = setup_empty_isolated_env();

    seed_inline_server_at(
        &config_path,
        "unset-test",
        "https://unset-test.example.com",
        "tmp",
    )
    .await;
    seed_keyring_secret_at(
        &config_path,
        "unset-test",
        "unset-test-secret",
        UNSET_CLEARS_SERVICE,
    )
    .await;

    execute(
        &ConfigAction::UnsetKeyring {
            name: "unset-test".into(),
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut CapturedIo::new().writers(),
    )
    .await
    .unwrap();

    // The validating loader accepts the credential-less server `unset-keyring`
    // leaves behind: missing credentials are an authentication-time error, not
    // a structural one.
    let config = load_config_at(&config_path);
    let server = &config.servers["unset-test"];
    assert!(server.api_key_keyring.is_none());
    assert!(server.api_key.is_none());
    assert!(server.api_key_env.is_none());

    // Keychain entry is gone (idempotent delete returns Ok).
    crate::credentials::keyring::delete(UNSET_CLEARS_SERVICE, "unset-test").unwrap();
}

// ── Regression: config stays editable after `unset-keyring` (issue #278) ──
//
// `unset-keyring` leaves a server with zero credential sources. These tests pin
// the rule that such a server is structurally valid, so the config commands that
// call `Config::load_at` / `Config::update_locked_at` keep working instead of
// wedging until the entry is hand-removed.

/// `set-keyring` must re-credential a server that `unset-keyring` just emptied.
#[cfg(feature = "keyring")]
#[tokio::test]
async fn unset_keyring_then_set_keyring_round_trips() {
    use crate::test_helpers::{load_config_at, seed_keyring_secret_at};

    crate::credentials::keyring::install_test_store();
    let (_tmp, config_path) = setup_empty_isolated_env();

    seed_inline_server_at(
        &config_path,
        "roundtrip",
        "https://roundtrip.example.com",
        "init",
    )
    .await;
    seed_keyring_secret_at(&config_path, "roundtrip", "first-secret", ROUNDTRIP_SERVICE).await;

    execute(
        &ConfigAction::UnsetKeyring {
            name: "roundtrip".into(),
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut CapturedIo::new().writers(),
    )
    .await
    .unwrap();

    // `seed_keyring_secret` runs `set-keyring` and panics on error, so reaching
    // the assertions below is itself the "did not wedge" check.
    seed_keyring_secret_at(
        &config_path,
        "roundtrip",
        "second-secret",
        ROUNDTRIP_SERVICE,
    )
    .await;

    let config = load_config_at(&config_path);
    let server = &config.servers["roundtrip"];
    assert!(
        server.api_key_keyring.is_some(),
        "keyring ref should be restored"
    );
    assert_eq!(
        crate::credentials::resolve_api_key(server, "roundtrip").unwrap(),
        "second-secret"
    );

    crate::credentials::keyring::delete(ROUNDTRIP_SERVICE, "roundtrip").unwrap();
}

/// `set-default` must succeed while an *unrelated* server is credential-less.
/// It goes through `update_locked_at`, which validates the whole post-mutation
/// config — so a credential-less peer must not abort the write.
#[cfg(feature = "keyring")]
#[tokio::test]
async fn unset_keyring_then_set_default_succeeds() {
    use crate::test_helpers::seed_keyring_secret_at;

    crate::credentials::keyring::install_test_store();
    let (_tmp, config_path) = setup_empty_isolated_env();

    seed_inline_server_at(
        &config_path,
        "alpha",
        "https://alpha.example.com",
        "alpha-key",
    )
    .await;
    seed_inline_server_at(&config_path, "beta", "https://beta.example.com", "beta-tmp").await;
    seed_keyring_secret_at(&config_path, "beta", "beta-secret", SET_DEFAULT_SERVICE).await;

    execute(
        &ConfigAction::UnsetKeyring {
            name: "beta".into(),
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut CapturedIo::new().writers(),
    )
    .await
    .unwrap();

    let result = execute(
        &ConfigAction::SetDefault {
            name: "alpha".into(),
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut CapturedIo::new().writers(),
    )
    .await;
    assert!(
        result.is_ok(),
        "set-default must succeed while 'beta' is credential-less: {:?}",
        result.unwrap_err()
    );
    // Assert the effect, not just the exit status: a silently no-op
    // `set-default` would also return Ok.
    assert_eq!(
        crate::test_helpers::load_config_at(&config_path)
            .default_server
            .as_deref(),
        Some("alpha")
    );

    crate::credentials::keyring::delete(SET_DEFAULT_SERVICE, "beta").unwrap();
}

/// `set-keyring` deliberately does *not* share `unset-keyring`'s bypass: adding
/// a credential is an administrative operation that can introduce new structural
/// errors, so it fails fast on an already-broken config.
///
/// This pins that boundary. Without it, a future "make these consistent" refactor
/// could extend the bypass to every config command and break no test.
#[cfg(feature = "keyring")]
#[tokio::test]
async fn set_keyring_is_blocked_by_other_structurally_invalid_server() {
    crate::credentials::keyring::install_test_store();
    // Retains ENV_LOCK: this test mutates the process-global
    // BZR_KEYRING_TEST_SECRET that `set-keyring` reads, which is the category
    // ADR-0002 keeps the lock for. It cannot delegate to `seed_keyring_secret_at`
    // (which takes the lock itself) because it asserts on the returned `Err` and
    // the seeder panics on error, so it takes the lock directly. Config is still
    // selected by explicit path, so no XDG_CONFIG_HOME mutation is involved.
    let _lock = crate::ENV_LOCK.lock().await;
    let (_tmp, config_path) = setup_empty_isolated_env();

    seed_inline_server_at(&config_path, "broken", "https://broken.example.com", "b").await;
    seed_inline_server_at(&config_path, "target", "https://target.example.com", "t").await;

    crate::test_helpers::update_config_without_validation_at(&config_path, |config| {
        config.servers.get_mut("broken").unwrap().api_key_env = Some("BROKEN_KEY".into());
        Ok(())
    })
    .unwrap();

    // SAFETY: Serialized via the ENV_LOCK guard held above.
    unsafe { std::env::set_var("BZR_KEYRING_TEST_SECRET", "s") };
    let result = execute(
        &ConfigAction::SetKeyring {
            api_key_env: Some("BZR_KEYRING_TEST_SECRET".into()),
            api_key_stdin: false,

            name: "target".into(),
            service: Some(BLOCKED_INVALID_SERVICE.into()),
            account: None,
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut CapturedIo::new().writers(),
    )
    .await;
    // SAFETY: Serialized via the ENV_LOCK guard held above.
    unsafe { std::env::remove_var("BZR_KEYRING_TEST_SECRET") };

    let err = result.unwrap_err();
    assert!(matches!(err, BzrError::Config(_)));
    assert!(
        err.to_string().contains("broken"),
        "the error should name the offending server, got: {err}"
    );
}

/// `unset-keyring` when the *target itself* is structurally invalid (two
/// credential sources). The unvalidated read newly allows this, and the result
/// is a repair: only `api_key_keyring` is cleared, the other source survives.
#[cfg(feature = "keyring")]
#[tokio::test]
async fn unset_keyring_repairs_a_target_with_conflicting_sources() {
    use crate::test_helpers::{load_config_unvalidated_at, seed_keyring_secret_at};

    crate::credentials::keyring::install_test_store();
    let (_tmp, config_path) = setup_empty_isolated_env();

    seed_inline_server_at(&config_path, "dual", "https://dual.example.com", "d").await;
    seed_keyring_secret_at(&config_path, "dual", "dual-secret", REPAIRS_DUAL_SERVICE).await;

    // set-keyring clears the other sources; put one back so the target itself
    // carries two credential sources.
    crate::test_helpers::update_config_without_validation_at(&config_path, |config| {
        config.servers.get_mut("dual").unwrap().api_key_env = Some("DUAL_KEY".into());
        Ok(())
    })
    .unwrap();

    let mut io = CapturedIo::new();
    let result = execute(
        &ConfigAction::UnsetKeyring {
            name: "dual".into(),
        },
        &ctx_at(&config_path, OutputFormat::Table),
        &mut io.writers(),
    )
    .await;
    assert!(
        result.is_ok(),
        "unset-keyring must work on a target with conflicting sources: {result:?}"
    );

    // Net effect is repair: the conflict is gone and the config loads again.
    let server = &load_config_unvalidated_at(&config_path).servers["dual"];
    assert!(server.api_key_keyring.is_none());
    assert_eq!(server.api_key_env.as_deref(), Some("DUAL_KEY"));
    crate::test_helpers::load_config_at(&config_path);
    assert!(io.out_str().contains("If it has no other API key source"));
    assert!(!io.out_str().contains("has no API key source"));
}

/// `unset-keyring` must still work when an unrelated server is *structurally
/// invalid* — the case its validation bypass exists for. See
/// `remove_server_succeeds_with_other_structurally_invalid_server`.
#[cfg(feature = "keyring")]
#[tokio::test]
async fn unset_keyring_succeeds_with_other_structurally_invalid_server() {
    use crate::test_helpers::{load_config_unvalidated_at, seed_keyring_secret_at};

    crate::credentials::keyring::install_test_store();
    let (_tmp, config_path) = setup_empty_isolated_env();

    seed_inline_server_at(&config_path, "broken", "https://broken.example.com", "b").await;
    seed_inline_server_at(&config_path, "target", "https://target.example.com", "t").await;
    seed_keyring_secret_at(
        &config_path,
        "target",
        "target-secret",
        UNSET_OTHER_INVALID_SERVICE,
    )
    .await;

    // Hand-edited state: two credential sources on one server.
    crate::test_helpers::update_config_without_validation_at(&config_path, |config| {
        config.servers.get_mut("broken").unwrap().api_key_env = Some("BROKEN_KEY".into());
        Ok(())
    })
    .unwrap();

    let result = execute(
        &ConfigAction::UnsetKeyring {
            name: "target".into(),
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut CapturedIo::new().writers(),
    )
    .await;
    assert!(
        result.is_ok(),
        "unset-keyring must not be blocked by an unrelated invalid server: {result:?}"
    );

    let config = load_config_unvalidated_at(&config_path);
    assert!(config.servers["target"].api_key_keyring.is_none());
    assert!(config.servers.contains_key("broken"));
}

/// `set-server` must re-credential a server that `unset-keyring` just emptied.
#[cfg(feature = "keyring")]
#[tokio::test]
async fn unset_keyring_then_set_server_recredentials_successfully() {
    use crate::test_helpers::{load_config_at, seed_keyring_secret_at};

    crate::credentials::keyring::install_test_store();
    let (_tmp, config_path) = setup_empty_isolated_env();

    seed_inline_server_at(&config_path, "recred", "https://recred.example.com", "init").await;
    seed_keyring_secret_at(&config_path, "recred", "kr-secret", RECRED_SERVICE).await;

    execute(
        &ConfigAction::UnsetKeyring {
            name: "recred".into(),
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut CapturedIo::new().writers(),
    )
    .await
    .unwrap();

    let result = execute(
        &ConfigAction::SetServer {
            name: "recred".into(),
            url: "https://recred.example.com".into(),
            api_key: None,
            api_key_env: Some("RECRED_API_KEY".into()),
            api_key_command: None,
            email: None,
            auth_method: None,
            tls_insecure: false,
            tls_insecure_acknowledged: false,
            tls_ca_cert: None,
            tls_pin_sha256: None,
            tls_pin_now: false,
            tls_pin_clear: false,
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut CapturedIo::new().writers(),
    )
    .await;
    assert!(
        result.is_ok(),
        "set-server must succeed after unset-keyring: {:?}",
        result.unwrap_err()
    );

    let config = load_config_at(&config_path);
    assert_eq!(
        config.servers["recred"].api_key_env.as_deref(),
        Some("RECRED_API_KEY")
    );
}

/// A failed config write must not destroy the keychain secret.
///
/// The delete runs only after the write commits, so a config that still points
/// at the keyring entry still has a secret behind it. The reverse order leaves
/// the server referencing a credential that no longer exists, which fails later
/// with a confusing "entry not found" instead of a clear missing-credential
/// error.
#[cfg(all(unix, feature = "keyring"))]
#[tokio::test]
async fn unset_keyring_keeps_the_secret_when_the_config_write_fails() {
    use crate::test_helpers::{load_config_unvalidated_at, seed_keyring_secret_at};
    use std::os::unix::fs::PermissionsExt as _;

    crate::credentials::keyring::install_test_store();
    let (_tmp, config_path) = setup_empty_isolated_env();

    seed_inline_server_at(&config_path, "wfail", "https://wfail.example.com", "w").await;
    seed_keyring_secret_at(&config_path, "wfail", "wfail-secret", WRITE_FAILS_SERVICE).await;

    // Make the config directory read-only so the locked write cannot proceed.
    let dir = config_path.parent().unwrap().to_path_buf();
    let original = std::fs::metadata(&dir).unwrap().permissions();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500)).unwrap();

    let result = execute(
        &ConfigAction::UnsetKeyring {
            name: "wfail".into(),
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut CapturedIo::new().writers(),
    )
    .await;

    std::fs::set_permissions(&dir, original).unwrap();
    assert!(result.is_err(), "precondition: the config write must fail");

    // The config still references the keyring entry, so the secret must remain.
    assert!(load_config_unvalidated_at(&config_path).servers["wfail"]
        .api_key_keyring
        .is_some());
    assert_eq!(
        crate::credentials::keyring::retrieve(WRITE_FAILS_SERVICE, "wfail").unwrap(),
        "wfail-secret"
    );
    crate::credentials::keyring::delete(WRITE_FAILS_SERVICE, "wfail").unwrap();
}

/// The keychain coordinates come from the server entry, resolved from the
/// locked read rather than the pre-lock snapshot. A decoy at the *default*
/// coordinates catches any fallback to defaults.
///
/// Note: the concurrent-modification window this guards (a `set-keyring`
/// landing between the snapshot and the lock) cannot be driven from a
/// single-threaded test without a hook in production code, so this pins the
/// resolution path rather than the race itself.
#[cfg(feature = "keyring")]
#[tokio::test]
async fn unset_keyring_deletes_the_entry_named_by_the_server() {
    crate::credentials::keyring::install_test_store();
    // Retains ENV_LOCK: this test mutates the process-global
    // BZR_KEYRING_TEST_SECRET that `set-keyring` reads, which is the category
    // ADR-0002 keeps the lock for. It cannot delegate to `seed_keyring_secret_at`
    // (which takes the lock itself) because it needs an explicit `account`, so it
    // takes the lock directly. Config is still selected by explicit path, so no
    // XDG_CONFIG_HOME mutation is involved.
    let _lock = crate::ENV_LOCK.lock().await;
    let (_tmp, config_path) = setup_empty_isolated_env();

    seed_inline_server_at(&config_path, "named", "https://named.example.com", "n").await;

    // SAFETY: Serialized via the ENV_LOCK guard held above.
    unsafe { std::env::set_var("BZR_KEYRING_TEST_SECRET", "real-secret") };
    execute(
        &ConfigAction::SetKeyring {
            api_key_env: Some("BZR_KEYRING_TEST_SECRET".into()),
            api_key_stdin: false,

            name: "named".into(),
            service: Some("named-svc".into()),
            account: Some("named-acct".into()),
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut CapturedIo::new().writers(),
    )
    .await
    .unwrap();
    // SAFETY: Serialized via the ENV_LOCK guard held above.
    unsafe { std::env::remove_var("BZR_KEYRING_TEST_SECRET") };

    crate::credentials::keyring::store("bzr", "named", "decoy").unwrap();

    execute(
        &ConfigAction::UnsetKeyring {
            name: "named".into(),
        },
        &ctx_at(&config_path, OutputFormat::Json),
        &mut CapturedIo::new().writers(),
    )
    .await
    .unwrap();

    assert!(
        crate::credentials::keyring::retrieve("named-svc", "named-acct").is_err(),
        "the entry named by the server must be deleted"
    );
    assert_eq!(
        crate::credentials::keyring::retrieve("bzr", "named").unwrap(),
        "decoy",
        "the default-coordinate entry must be untouched"
    );
    crate::credentials::keyring::delete("bzr", "named").unwrap();
}

#[cfg(feature = "keyring")]
#[tokio::test]
async fn credential_command_set_keyring_replaces_helper_without_running_it() {
    use crate::test_helpers::{load_config_at, seed_keyring_secret_at, write_config_to};
    crate::credentials::keyring::install_test_store();
    let tmp = tempfile::tempdir().unwrap();
    let path = write_config_to(
        &tmp,
        r#"[servers.work]
url = "https://example.test"
api_key_command = ["unavailable-bzr-fixture"]
"#,
    );
    let service = "bzr-test-command-replacement-950";
    seed_keyring_secret_at(&path, "work", "synthetic-replacement", service).await;
    let config = load_config_at(&path);
    assert!(config.servers["work"].api_key_command.is_none());
    assert!(config.servers["work"].api_key_keyring.is_some());
    crate::credentials::keyring::delete(service, "work").unwrap();
}

#[cfg(feature = "keyring")]
#[tokio::test]
async fn unset_keyring_preserves_shared_coordinates() {
    use crate::config::KeyringRef;
    use crate::credentials::keyring;

    keyring::install_test_store();
    let cases = [
        (
            Some("q996-unset-exact"),
            Some("shared"),
            Some("q996-unset-exact"),
            Some("shared"),
            true,
        ),
        (
            None,
            Some("q996-unset-default-service"),
            Some("bzr"),
            Some("q996-unset-default-service"),
            true,
        ),
        (
            Some("bzr"),
            Some("q996-unset-explicit-service"),
            None,
            Some("q996-unset-explicit-service"),
            true,
        ),
        (
            Some("q996-unset-default-account"),
            None,
            Some("q996-unset-default-account"),
            Some("q996-unset-target"),
            true,
        ),
        (
            Some("q996-unset-survivor-default"),
            Some("q996-unset-survivor"),
            Some("q996-unset-survivor-default"),
            None,
            true,
        ),
        (
            Some("q996-unset-both-default"),
            None,
            Some("q996-unset-both-default"),
            None,
            false,
        ),
        (
            Some("q996-unset-service-left"),
            Some("shared"),
            Some("q996-unset-service-right"),
            Some("shared"),
            false,
        ),
        (
            Some("q996-unset-accounts"),
            Some("left"),
            Some("q996-unset-accounts"),
            Some("right"),
            false,
        ),
        (
            Some(""),
            Some("q996-unset-empty-service"),
            Some(""),
            Some("q996-unset-empty-service"),
            true,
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
        assert_unset_reference_lifetime(&removed, &survivor, shared);
    }
}

#[cfg(feature = "keyring")]
fn assert_unset_reference_lifetime(
    removed: &crate::config::KeyringRef,
    survivor: &crate::config::KeyringRef,
    shared: bool,
) {
    use crate::config::{Config, ServerConfig};
    use crate::credentials::keyring;
    let (_tmp, path) = setup_empty_isolated_env();
    Config::update_locked_without_validation_at(Some(&path), |config| {
        for (name, entry) in [
            ("q996-unset-target", removed),
            ("q996-unset-survivor", survivor),
        ] {
            config.servers.insert(
                name.into(),
                ServerConfig {
                    url: "https://example.invalid".into(),
                    api_key_keyring: Some(entry.clone()),
                    // The unvalidated repair path must count invalid survivors too.
                    api_key: (shared && name == "q996-unset-survivor").then(|| "inert".into()),
                    ..ServerConfig::default()
                },
            );
        }
        Ok(())
    })
    .unwrap();
    let source_pair = (
        removed.service_or_default(),
        removed.account_or_default("q996-unset-target"),
    );
    let survivor_pair = (
        survivor.service_or_default(),
        survivor.account_or_default("q996-unset-survivor"),
    );
    keyring::store(source_pair.0, source_pair.1, "inert-shared").unwrap();
    keyring::store(survivor_pair.0, survivor_pair.1, "inert-shared").unwrap();
    let fault = shared.then(|| {
        keyring::fail_test_operation(source_pair.0, source_pair.1, keyring::TestOperation::Delete)
    });
    let mut io = CapturedIo::new();
    let result = super::unset(
        "q996-unset-target",
        &ctx_at(&path, OutputFormat::Table),
        &mut io.writers(),
    );
    drop(fault);
    let source = keyring::retrieve(source_pair.0, source_pair.1);
    let kept = keyring::retrieve(survivor_pair.0, survivor_pair.1);
    keyring::delete(source_pair.0, source_pair.1).unwrap();
    keyring::delete(survivor_pair.0, survivor_pair.1).unwrap();
    assert!(result.is_ok(), "unset {removed:?}: {result:?}");
    if shared {
        assert!(io
            .out_str()
            .contains("Shared keychain entry preserved for another configured server."));
        assert!(io.err_str().contains("keychain reference cleared"));
    } else {
        assert!(io.out_str().contains("Removed keychain entry"));
    }
    assert_eq!(source.is_ok(), shared, "source cleanup for {removed:?}");
    assert_eq!(kept.unwrap(), "inert-shared");
    let config = crate::test_helpers::load_config_unvalidated_at(&path);
    assert!(config.servers["q996-unset-target"]
        .api_key_keyring
        .is_none());
    assert!(config.servers["q996-unset-survivor"]
        .api_key_keyring
        .is_some());
}

#[cfg(feature = "keyring")]
#[tokio::test]
async fn unset_keyring_cleanup_failure_is_postcommit() {
    use crate::config::{Config, KeyringRef, ServerConfig};
    use crate::credentials::keyring::{self, TestOperation};
    let service = "q996-unset-cleanup";
    keyring::install_test_store();
    let (_tmp, path) = setup_empty_isolated_env();
    Config::update_locked_without_validation_at(Some(&path), |config| {
        config.servers.insert(
            "old".into(),
            ServerConfig {
                url: "https://example.invalid".into(),
                api_key_keyring: Some(KeyringRef {
                    service: Some(service.into()),
                    account: None,
                }),
                ..ServerConfig::default()
            },
        );
        Ok(())
    })
    .unwrap();
    keyring::store(service, "old", "inert-source").unwrap();
    let fault = keyring::fail_test_operation(service, "old", TestOperation::Delete);
    let result = super::unset(
        "old",
        &ctx_at(&path, OutputFormat::Json),
        &mut CapturedIo::new().writers(),
    );
    drop(fault);
    let secret = keyring::retrieve(service, "old");
    keyring::delete(service, "old").unwrap();
    assert!(result
        .unwrap_err()
        .to_string()
        .contains("inert injected Delete failure"));
    assert_eq!(secret.unwrap(), "inert-source");
    assert!(
        crate::test_helpers::load_config_unvalidated_at(&path).servers["old"]
            .api_key_keyring
            .is_none()
    );
}

#[cfg(feature = "keyring")]
#[tokio::test]
async fn keyring_results_report_default_snapshot() {
    use crate::config::{Config, ServerConfig};

    let _lock = crate::ENV_LOCK.lock().await;
    crate::credentials::keyring::install_test_store();
    for default in [Some("target"), Some("other"), None] {
        let (_tmp, config_path) = setup_empty_isolated_env();
        Config::update_locked_at(Some(&config_path), |config| {
            for name in ["target", "other"] {
                config.servers.insert(
                    name.into(),
                    ServerConfig {
                        url: format!("https://{name}.example.com"),
                        api_key: Some("synthetic-inline".into()),
                        ..ServerConfig::default()
                    },
                );
            }
            config.default_server = default.map(str::to_owned);
            Ok(())
        })
        .unwrap();
        let mut io = CapturedIo::new();
        // SAFETY: ENV_LOCK serializes this test-only prompt input.
        unsafe { std::env::set_var("BZR_KEYRING_TEST_SECRET", "synthetic-replacement") };
        let result = execute(
            &ConfigAction::SetKeyring {
                api_key_env: Some("BZR_KEYRING_TEST_SECRET".into()),
                api_key_stdin: false,

                name: "target".into(),
                service: Some("bzr-1369-default-results".into()),
                account: None,
            },
            &ctx_at(&config_path, OutputFormat::Json),
            &mut io.writers(),
        )
        .await;
        // SAFETY: ENV_LOCK is still held.
        unsafe { std::env::remove_var("BZR_KEYRING_TEST_SECRET") };
        result.unwrap();
        let set: serde_json::Value = serde_json::from_str(io.out_str()).unwrap();
        let mut io = CapturedIo::new();
        execute(
            &ConfigAction::UnsetKeyring {
                name: "target".into(),
            },
            &ctx_at(&config_path, OutputFormat::Json),
            &mut io.writers(),
        )
        .await
        .unwrap();
        let unset: serde_json::Value = serde_json::from_str(io.out_str()).unwrap();
        for result in [set, unset] {
            assert_eq!(
                result["data"]["is_default"],
                default == Some("target"),
                "{default:?}"
            );
            assert_eq!(result["data"]["url"], "https://target.example.com");
        }
    }
}

#[cfg(feature = "keyring")]
#[tokio::test]
async fn no_input_keyring_requires_explicit_source_even_with_legacy_hook() {
    let _lock = crate::ENV_LOCK.lock().await;
    crate::credentials::keyring::install_test_store();
    let (_tmp, path) = setup_empty_isolated_env();
    seed_inline_server_at(&path, "q1332", "https://127.0.0.1", "synthetic-old").await;
    let before = std::fs::read(&path).unwrap();
    // SAFETY: ENV_LOCK serializes all participants changing this synthetic fixture.
    unsafe {
        std::env::set_var("BZR_KEYRING_TEST_SECRET", "synthetic-never-print");
    }
    let mut io = CapturedIo::new();
    let result = execute(
        &ConfigAction::SetKeyring {
            name: "q1332".into(),
            service: Some("q1332-no-input".into()),
            account: None,
            api_key_env: None,
            api_key_stdin: false,
        },
        &ctx_at(&path, OutputFormat::Json).with_no_input(true),
        &mut io.writers(),
    )
    .await;
    // SAFETY: the same ENV_LOCK guard remains held; restore before assertions.
    unsafe {
        std::env::remove_var("BZR_KEYRING_TEST_SECRET");
    }
    let error = result.unwrap_err();
    assert_eq!(error.exit_code(), 7);
    assert!(error.to_string().contains("--api-key-env"));
    assert!(!error.to_string().contains("synthetic-never-print"));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert!(crate::credentials::keyring::retrieve("q1332-no-input", "q1332").is_err());
}
