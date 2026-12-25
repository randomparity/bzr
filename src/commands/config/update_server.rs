use std::future::Future;
use std::path::PathBuf;
use std::time::Duration;

use serde::Serialize;

use crate::commands::runtime::invocation::CommandContext;
use crate::config::{Config, ServerConfig, AUTH_METHOD_SOURCE_PINNED};
use crate::error::{BzrError, Result};
use crate::output::escape_terminal_controls;
use crate::output::resources::config::ConfigResult;
use crate::output::result_types::{write_result, DryRunResult, ResourceKind};
use crate::output::writers::Writers;
use crate::types::transport::AuthMethod;

pub(super) struct UpdateServerArgs<'a> {
    pub(super) name: &'a str,
    pub(super) url: Option<&'a str>,
    pub(super) api_key: Option<&'a str>,
    pub(super) api_key_env: Option<&'a str>,
    pub(super) api_key_command: Option<&'a str>,
    pub(super) email: Option<&'a str>,
    pub(super) auth_method: Option<AuthMethod>,
    pub(super) tls_insecure: bool,
    pub(super) tls_insecure_acknowledged: bool,
    pub(super) tls_ca_cert: Option<&'a str>,
    pub(super) tls_pin_sha256: Option<&'a str>,
    pub(super) tls_pin_now: bool,
    pub(super) clear: &'a [String],
}

type CapturedPin = (String, String, Option<String>);

#[derive(Serialize)]
struct UpdatePreview<'a> {
    name: &'a str,
    updated_fields: Vec<&'static str>,
    cleared_fields: Vec<&'a str>,
    discovery_invalidated: bool,
    pending_pin_capture: bool,
}

impl UpdateServerArgs<'_> {
    fn setters(&self) -> Vec<&'static str> {
        let mut fields = Vec::new();
        for (name, supplied) in [
            ("url", self.url.is_some()),
            ("api-key", self.api_key.is_some()),
            ("api-key-env", self.api_key_env.is_some()),
            ("api-key-command", self.api_key_command.is_some()),
            ("email", self.email.is_some()),
            ("auth-method", self.auth_method.is_some()),
            ("tls-insecure", self.tls_insecure),
            ("tls-insecure-acknowledged", self.tls_insecure_acknowledged),
            ("tls-ca-cert", self.tls_ca_cert.is_some()),
            ("tls-pin-sha256", self.tls_pin_sha256.is_some()),
            ("tls-pin-now", self.tls_pin_now),
        ] {
            if supplied {
                fields.push(name);
            }
        }
        fields.sort_unstable();
        fields
    }

    fn clearing(&self, name: &str) -> bool {
        self.clear.iter().any(|field| field == name)
    }

    fn new_credentials(&self) -> bool {
        self.api_key.is_some() || self.api_key_env.is_some() || self.api_key_command.is_some()
    }

    fn new_tls(&self) -> bool {
        self.tls_insecure
            || self.tls_ca_cert.is_some()
            || self.tls_pin_sha256.is_some()
            || self.tls_pin_now
    }

    fn validate_request(&self) -> Result<Option<Vec<String>>> {
        let setters = self.setters();
        if setters.is_empty() && self.clear.is_empty() {
            return Err(BzrError::input(
                "no changes specified: provide a field or --clear FIELD".into(),
            ));
        }
        self.validate_clear_fields(&setters)?;
        if [self.api_key, self.api_key_env, self.api_key_command]
            .into_iter()
            .flatten()
            .count()
            > 1
        {
            return Err(BzrError::input(
                "provide only one new credential source".into(),
            ));
        }
        if [
            self.tls_insecure,
            self.tls_ca_cert.is_some(),
            self.tls_pin_sha256.is_some(),
            self.tls_pin_now,
        ]
        .into_iter()
        .filter(|set| *set)
        .count()
            > 1
        {
            return Err(BzrError::input("provide only one new TLS mode".into()));
        }
        self.api_key_command
            .map(serde_json::from_str)
            .transpose()
            .map_err(|_| {
                BzrError::input("--api-key-command requires a JSON array of strings".into())
            })
    }

    fn validate_clear_fields(&self, setters: &[&str]) -> Result<()> {
        for field in self.clear {
            if ![
                "credentials",
                "email",
                "auth-method",
                "tls-insecure",
                "tls-insecure-acknowledged",
                "tls-ca-cert",
                "tls-pin-sha256",
            ]
            .contains(&field.as_str())
            {
                return Err(BzrError::input(
                    "unknown --clear field; use update-server --help".into(),
                ));
            }
            let conflict = if field == "credentials" {
                self.new_credentials()
            } else if field == "tls-pin-sha256" {
                self.tls_pin_sha256.is_some() || self.tls_pin_now
            } else {
                setters.contains(&field.as_str())
            };
            if conflict {
                return Err(BzrError::input(format!(
                    "cannot set and clear {field}; choose one operation"
                )));
            }
        }
        Ok(())
    }

    fn check_endpoint_change(&self, old: &ServerConfig, changed: bool) -> Result<()> {
        if !changed {
            return Ok(());
        }
        let has_credentials = [
            old.api_key.is_some(),
            old.api_key_env.is_some(),
            old.api_key_command.is_some(),
            old.api_key_keyring.is_some(),
            old.token.is_some(),
        ]
        .into_iter()
        .any(|set| set);
        if has_credentials && !self.new_credentials() && !self.clearing("credentials") {
            return Err(BzrError::input(
                "endpoint change requires --clear credentials or one new credential source".into(),
            ));
        }
        let retained_trust = [
            (old.tls_insecure, "tls-insecure"),
            (old.tls_ca_cert.is_some(), "tls-ca-cert"),
            (old.tls_pin_sha256.is_some(), "tls-pin-sha256"),
        ]
        .into_iter()
        .any(|(present, field)| present && !self.clearing(field));
        if retained_trust && !self.new_tls() {
            return Err(BzrError::input(
                "endpoint change requires clearing existing TLS overrides or one new TLS mode"
                    .into(),
            ));
        }
        Ok(())
    }

    fn apply(
        &self,
        old: &ServerConfig,
        command: Option<&[String]>,
        pin: Option<&CapturedPin>,
    ) -> Result<ServerConfig> {
        let changed = self.url.is_some_and(|url| !old.matches_endpoint(url));
        self.check_endpoint_change(old, changed)?;
        let mut server = old.clone();
        if let Some(url) = self.url {
            url.clone_into(&mut server.url);
        }
        self.apply_credentials(&mut server, command);
        if let Some(email) = self.email {
            server.email = Some(email.to_owned());
        }
        if self.clearing("email") {
            server.email = None;
        }
        if self.auth_method.is_some() || self.clearing("auth-method") {
            server.auth_method = self.auth_method;
            server.auth_method_source = self
                .auth_method
                .map(|_| AUTH_METHOD_SOURCE_PINNED.to_owned());
        }
        self.apply_tls(&mut server, changed, pin);
        if changed {
            server.discovery = None;
        }
        server.validate(self.name)?;
        Ok(server)
    }

    fn apply_credentials(&self, server: &mut ServerConfig, command: Option<&[String]>) {
        if self.new_credentials() || self.clearing("credentials") {
            server.api_key = self.api_key.map(str::to_owned);
            server.api_key_env = self.api_key_env.map(str::to_owned);
            server.api_key_command = command.map(<[String]>::to_vec);
            server.api_key_keyring = None;
            server.token = None;
        }
    }

    fn apply_tls(&self, server: &mut ServerConfig, changed: bool, pin: Option<&CapturedPin>) {
        let was_insecure = server.tls_insecure;
        if self.new_tls() {
            server.tls_insecure = self.tls_insecure;
            server.tls_ca_cert = self.tls_ca_cert.map(PathBuf::from);
            server.tls_pin_sha256 = self.tls_pin_sha256.map(str::to_owned);
            clear_issuer(server);
        }
        if self.clearing("tls-insecure") {
            server.tls_insecure = false;
        }
        if self.clearing("tls-ca-cert") {
            server.tls_ca_cert = None;
        }
        if self.clearing("tls-pin-sha256") {
            server.tls_pin_sha256 = None;
            clear_issuer(server);
        }
        if changed {
            clear_issuer(server);
        }
        self.apply_insecure_acknowledgement(server, changed, was_insecure);
        if let Some((fingerprint, issuer, issuer_der)) = pin {
            server.tls_pin_sha256 = Some(fingerprint.clone());
            server.tls_pin_issuer = Some(issuer.clone());
            server.tls_pin_issuer_der.clone_from(issuer_der);
        }
    }

    fn apply_insecure_acknowledgement(
        &self,
        server: &mut ServerConfig,
        changed: bool,
        was_insecure: bool,
    ) {
        if self.clearing("tls-insecure-acknowledged") {
            server.tls_insecure_acknowledged = false;
        }
        if changed || self.clearing("tls-insecure") || was_insecure != server.tls_insecure {
            server.tls_insecure_acknowledged = false;
        }
        if self.tls_insecure_acknowledged {
            server.tls_insecure_acknowledged = true;
        }
    }
}

fn clear_issuer(server: &mut ServerConfig) {
    server.tls_pin_issuer = None;
    server.tls_pin_issuer_der = None;
}

fn missing(name: &str) -> BzrError {
    BzrError::NotFound {
        resource: "server",
        id: name.to_owned(),
    }
}

fn same_capture_target(before: &ServerConfig, latest: &ServerConfig) -> bool {
    before.matches_endpoint(&latest.url)
        && before.tls_insecure == latest.tls_insecure
        && before.tls_insecure_acknowledged == latest.tls_insecure_acknowledged
        && before.tls_ca_cert == latest.tls_ca_cert
        && before.tls_pin_sha256 == latest.tls_pin_sha256
        && before.tls_pin_issuer == latest.tls_pin_issuer
        && before.tls_pin_issuer_der == latest.tls_pin_issuer_der
}

fn write_preview(
    args: &UpdateServerArgs<'_>,
    before: &ServerConfig,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) {
    let mut cleared_fields: Vec<&str> = args.clear.iter().map(String::as_str).collect();
    cleared_fields.sort_unstable();
    cleared_fields.dedup();
    let changes = UpdatePreview {
        name: args.name,
        updated_fields: args.setters(),
        cleared_fields,
        discovery_invalidated: args.url.is_some_and(|url| !before.matches_endpoint(url)),
        pending_pin_capture: args.tls_pin_now,
    };
    let human = format!(
        concat!(
            "Server '{}' update preview.\nUpdated fields: {}\nCleared fields: {}\n",
            "Discovery invalidated: {}\nPending certificate capture: {}",
        ),
        escape_terminal_controls(args.name),
        changes.updated_fields.join(", "),
        changes.cleared_fields.join(", "),
        changes.discovery_invalidated,
        changes.pending_pin_capture,
    );
    write_result(
        &DryRunResult::new(ResourceKind::Server, &[], &changes),
        &human,
        ctx.format(),
        w.out,
    );
}

pub(super) async fn handle(
    args: &UpdateServerArgs<'_>,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    handle_with_capture(args, ctx, w, |origin, timeout| async move {
        crate::tls::tofu::probe_server_cert(&origin, timeout).await
    }, crate::tls::tofu::confirm_pin).await
}

async fn handle_with_capture<F, Fut, C>(
    args: &UpdateServerArgs<'_>,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
    capture: F,
    confirm: C,
) -> Result<()>
where
    F: FnOnce(String, Duration) -> Fut,
    Fut: Future<Output = Result<CapturedPin>>,
    C: FnOnce() -> Result<bool>,
{
    if let Some(url) = args.url {
        crate::server_url::refuse_login(url, "the server URL", Some("--url"))?;
    }
    let command = args.validate_request()?;
    let mut preview = Config::read_unvalidated_at(ctx.config_path_override())?;
    let before = preview
        .servers
        .get(args.name)
        .ok_or_else(|| missing(args.name))?
        .clone();
    let proposed = args.apply(&before, command.as_deref(), None)?;
    let origin = if args.tls_pin_now {
        Some(crate::server_url::certificate_probe_origin(&proposed.url)?)
    } else {
        None
    };
    preview.servers.insert(args.name.to_owned(), proposed);
    preview.validate()?;
    if ctx.dry_run() {
        write_preview(args, &before, ctx, w);
        return Ok(());
    }
    let pin = if let Some(origin) = origin {
        if ctx.no_input() {
            return Err(BzrError::input(
                concat!(
                    "--tls-pin-now requires interactive confirmation; ",
                    "use --tls-pin-sha256 with --no-input"
                )
                .into(),
            ));
        }
        let pin = capture(origin.clone(), ctx.request_timeout()).await?;
        writeln!(
            w.err,
            "Certificate destination: {}",
            escape_terminal_controls(&origin)
        )?;
        writeln!(
            w.err,
            "Certificate fingerprint: {}",
            escape_terminal_controls(&pin.0)
        )?;
        w.err.flush()?;
        if !confirm()? {
            return Err(BzrError::config("certificate pinning cancelled by user"));
        }
        Some(pin)
    } else {
        None
    };
    let updated = Config::update_locked_at(ctx.config_path_override(), |config| {
        let latest = config
            .servers
            .get(args.name)
            .ok_or_else(|| missing(args.name))?;
        if pin.is_some() && !same_capture_target(&before, latest) {
            return Err(BzrError::config(
                "server endpoint or TLS settings changed during capture; retry update-server",
            ));
        }
        let server = args.apply(latest, command.as_deref(), pin.as_ref())?;
        config.servers.insert(args.name.to_owned(), server);
        Ok(())
    })?;
    let path = Config::path_at(ctx.config_path_override())?;
    let server = &updated.servers[args.name];
    let human = format!("Server '{}' updated.", escape_terminal_controls(args.name));
    let mut result = ConfigResult::configured(
        args.name,
        &server.url,
        updated.default_server.as_deref() == Some(args.name),
        path.to_string_lossy(),
        true,
    );
    // Partial edits must not echo credentials embedded in the saved URL.
    result.url = None;
    write_result(&result, &human, ctx.format(), w.out);
    Ok(())
}

#[cfg(test)]
#[path = "update_server_tests.rs"]
mod tests;
