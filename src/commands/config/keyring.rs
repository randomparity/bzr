use crate::commands::runtime::invocation::CommandContext;
use crate::config::Config;
use crate::error::Result;
use crate::output::resources::config::ConfigResult;
use crate::output::result_types::write_result;
use crate::output::writers::Writers;

#[derive(Clone, Copy)]
#[cfg_attr(
    not(feature = "keyring"),
    expect(
        dead_code,
        reason = "secret selectors are not read when keyring support is unavailable"
    )
)]
pub(super) struct SetSpec<'a> {
    pub(super) name: &'a str,
    pub(super) service: Option<&'a str>,
    pub(super) account: Option<&'a str>,
    pub(super) api_key_env: Option<&'a str>,
    pub(super) api_key_stdin: bool,
}

pub(super) fn set(spec: SetSpec<'_>, ctx: &CommandContext, w: &mut Writers<'_>) -> Result<()> {
    let SetSpec {
        name,
        service,
        account,
        ..
    } = spec;
    // Advisory existence check FIRST — lockless, so a nonexistent server is
    // rejected before prompting / writing to the keychain.
    //
    // Deliberately a *validating* read, unlike `unset` below. Adding a
    // credential is an administrative operation, not a repair one: it can
    // introduce new structural errors, so failing early on an already-broken
    // config is correct. Do not "unify" these two paths — see
    // `set_keyring_is_blocked_by_other_structurally_invalid_server`.
    let config = Config::load_at(ctx.config_path_override())?;
    if !config.servers.contains_key(name) {
        return Err(crate::error::BzrError::config(format!(
            "server '{name}' not found; create it first with `bzr config set-server`"
        )));
    }

    let service_name = service.unwrap_or("bzr").to_string();
    let account_name = account.unwrap_or(name).to_string();

    let secret = read_keyring_secret(&spec, ctx, &service_name, &account_name)?;
    crate::credentials::keyring::store(&service_name, &account_name, &secret)?;

    // Capture raw optional args before the closure (preserve None=default).
    let service_persist = service.map(str::to_owned);
    let account_persist = account.map(str::to_owned);
    let mut is_default = false;
    let updated = Config::update_locked_at(ctx.config_path_override(), |config| {
        is_default = config.default_server.as_deref() == Some(name);
        let server = config.servers.get_mut(name).ok_or_else(|| {
            crate::error::BzrError::config(format!("server '{name}' disappeared"))
        })?;
        server.api_key = None;
        server.api_key_env = None;
        server.api_key_command = None;
        server.token = None;
        server.api_key_keyring = Some(crate::config::KeyringRef {
            service: service_persist,
            account: account_persist,
        });
        Ok(())
    })?;
    let server_url = updated
        .servers
        .get(name)
        .map(|s| s.url.clone())
        .unwrap_or_default();
    let path = Config::path_at(ctx.config_path_override())?;

    let human = format!(
        "Stored API key for server '{name}' in OS keychain \
         (service={service_name}, account={account_name})\nConfig file: {}",
        path.display()
    );
    write_result(
        &ConfigResult::configured(name, &server_url, is_default, path.to_string_lossy(), true),
        &human,
        ctx.format(),
        w.out,
    );
    Ok(())
}

pub(super) fn unset(name: &str, ctx: &CommandContext, w: &mut Writers<'_>) -> Result<()> {
    // Everything is decided inside the mutator, against the config read under
    // the advisory lock. There is no pre-lock snapshot to disagree with it, so
    // a concurrent `set-keyring` cannot make this delete the wrong entry, and
    // the existence/credential checks cannot go stale between check and write.
    //
    // `update_locked_without_validation`: dropping a credential source cannot
    // improve or worsen an unrelated invalid server, so avoid blocking on
    // whole-config validation (same rationale as remove/rename). Note the
    // resulting credential-less server is itself structurally *valid* —
    // a missing credential is an authentication-time error, not a write-time
    // one (#278). An error raised here aborts the write.
    let mut keyring_entry = None;
    let mut shared = false;
    let mut is_default = false;
    let updated =
        Config::update_locked_without_validation_at(ctx.config_path_override(), |config| {
            is_default = config.default_server.as_deref() == Some(name);
            let server = config.servers.get_mut(name).ok_or_else(|| {
                crate::error::BzrError::config(format!("server '{name}' not found"))
            })?;
            let keyring_ref = server.api_key_keyring.as_ref().ok_or_else(|| {
                crate::error::BzrError::config(format!(
                    "server '{name}' has no keyring credential to unset"
                ))
            })?;
            keyring_entry = Some((
                keyring_ref.service_or_default().to_string(),
                keyring_ref.account_or_default(name).to_string(),
            ));
            server.api_key_keyring = None;
            if let Some((service, account)) = &keyring_entry {
                shared = references_entry(config, service, account);
            }
            Ok(())
        })?;
    let (service_name, account_name) = keyring_entry.ok_or_else(|| {
        crate::error::BzrError::config("internal error: unset did not capture keyring coordinates")
    })?;
    let server_url = updated
        .servers
        .get(name)
        .map(|s| s.url.clone())
        .unwrap_or_default();

    // Cleanup is postcommit; a failed delete can leave an orphan, not a dangling reference.
    if !shared {
        crate::credentials::keyring::delete(&service_name, &account_name)?;
    }

    let path = Config::path_at(ctx.config_path_override())?;

    // The write above skipped validation, so the file may still be unloadable
    // because of an unrelated entry. Say so rather than reporting plain success
    // and leaving the user to hit the same error on their next command.
    if let Err(e) = updated.validate() {
        let action = if shared {
            "keychain reference cleared"
        } else {
            "keychain entry removed"
        };
        let _ = writeln!(
            w.err,
            "warning: {action}, but the config file is still not loadable: {e}"
        );
    }

    let removal = if shared {
        "Cleared keychain reference for server"
    } else {
        "Removed keychain entry for server"
    };
    let shared_notice = if shared {
        "\nShared keychain entry preserved for another configured server."
    } else {
        ""
    };
    let human = format!(
        "{removal} '{name}' (service={service_name}, \
         account={account_name}).{shared_notice}\nThe server entry is still present.\n\
         If it has no other API key source, configure `--api-key-env`, `--api-key`, \
         or `bzr config set-keyring` before writes; public reads can still work.\n\
         Config file: {}",
        path.display()
    );
    write_result(
        &ConfigResult::configured(name, &server_url, is_default, path.to_string_lossy(), true),
        &human,
        ctx.format(),
        w.out,
    );
    Ok(())
}

pub(super) fn references_entry(config: &Config, service: &str, account: &str) -> bool {
    config.servers.iter().any(|(name, server)| {
        server.api_key_keyring.as_ref().is_some_and(|entry| {
            entry.service_or_default() == service && entry.account_or_default(name) == account
        })
    })
}

#[cfg(feature = "keyring")]
fn read_keyring_secret(
    spec: &SetSpec<'_>,
    ctx: &CommandContext,
    service: &str,
    account: &str,
) -> crate::error::Result<String> {
    // Test hook: integration/unit tests and the functional-test shell
    // script inject the secret via env var so they don't need an
    // interactive TTY. The legacy hook remains debug-only; explicit sources
    // take precedence, and --no-input requires an explicit source.
    #[cfg(debug_assertions)]
    {
        if !ctx.no_input() && spec.api_key_env.is_none() && !spec.api_key_stdin {
            if let Ok(val) = std::env::var("BZR_KEYRING_TEST_SECRET") {
                if !val.is_empty() {
                    tracing::warn!(
                        "BZR_KEYRING_TEST_SECRET env var is set; using its value \
                     instead of prompting. This hook is only available in \
                     debug builds."
                    );
                    return Ok(val);
                }
            }
        }
    }

    let prompt =
        format!("Enter API key for service='{service}' account='{account}' (input hidden): ");
    crate::commands::runtime::interaction::secret::read_secret(
        crate::commands::runtime::interaction::secret::SecretInput {
            value: None,
            env: spec.api_key_env,
            stdin: spec.api_key_stdin,
        },
        ctx.no_input(),
        &prompt,
        "--api-key-env or --api-key-stdin",
    )
}

// Mutation testing: cfg-gated dead code on the default-feature Linux
// test platform. Skipped here rather than via mutants.toml so the live
// keyring version above stays in the test set.
#[cfg(not(feature = "keyring"))]
#[cfg_attr(test, mutants::skip)]
fn read_keyring_secret(
    _spec: &SetSpec<'_>,
    _ctx: &CommandContext,
    _service: &str,
    _account: &str,
) -> crate::error::Result<String> {
    Err(crate::error::BzrError::Keyring(
        "this bzr build was compiled without keyring support; \
         rebuild with --features keyring or use api_key_env"
            .into(),
    ))
}

#[cfg(test)]
#[path = "keyring_tests.rs"]
mod tests;
