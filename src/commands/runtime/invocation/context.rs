use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::commands::runtime::invocation::InlineServer;
use crate::config::Config;
use crate::error::{BzrError, Result};
use crate::types::output::{OutputFormat, ProgressFormat};
use crate::types::transport::ApiMode;

/// A configuration-derived server name that must still agree with the trusted snapshot.
#[derive(Debug, Clone)]
pub(crate) enum InferredServer {
    UrlHost(String),
    SavedQuery(String),
}

/// Per-invocation command settings that must cross command/module boundaries.
#[derive(Debug, Clone)]
pub struct CommandContext {
    server: Option<String>,
    environment_server: Option<std::ffi::OsString>,
    inferred_server: Option<InferredServer>,
    command_cache: std::sync::Arc<crate::credentials::command::CommandCache>,
    format: OutputFormat,
    api: Option<ApiMode>,
    dry_run: bool,
    assume_yes: bool,
    no_input: bool,
    inline_server: Option<InlineServer>,
    config_path_override: Option<PathBuf>,
    request_timeout: Duration,
    retry_max: u32,
    credential_requirement: Option<&'static str>,
    progress: Option<ProgressFormat>,
}

impl CommandContext {
    /// Build a context with default invocation flags and network tuning.
    #[must_use]
    pub fn new(server: Option<&str>, format: OutputFormat, api: Option<ApiMode>) -> Self {
        Self {
            server: server.map(str::to_owned),
            environment_server: None,
            inferred_server: None,
            command_cache: std::sync::Arc::default(),
            format,
            api,
            dry_run: false,
            assume_yes: false,
            no_input: false,
            inline_server: None,
            config_path_override: None,
            request_timeout: crate::http::REQUEST_TIMEOUT,
            retry_max: 0,
            credential_requirement: None,
            progress: None,
        }
    }

    #[must_use]
    pub fn with_dry_run(mut self, dry_run: bool) -> Self {
        self.dry_run = dry_run;
        self
    }

    #[must_use]
    pub fn with_assume_yes(mut self, assume_yes: bool) -> Self {
        self.assume_yes = assume_yes;
        self
    }

    #[must_use]
    pub fn with_no_input(mut self, no_input: bool) -> Self {
        self.no_input = no_input;
        self
    }

    #[must_use]
    pub fn no_input(&self) -> bool {
        self.no_input
    }

    #[must_use]
    pub fn with_inline_server(mut self, inline_server: Option<InlineServer>) -> Self {
        self.inline_server = inline_server;
        self
    }

    #[must_use]
    pub fn with_config_path_override(mut self, config_path_override: Option<PathBuf>) -> Self {
        self.config_path_override = config_path_override;
        self
    }

    #[must_use]
    pub fn with_request_timeout(mut self, request_timeout: Duration) -> Self {
        self.request_timeout = request_timeout;
        self
    }

    #[must_use]
    pub fn with_retry_max(mut self, retry_max: u32) -> Self {
        self.retry_max = retry_max;
        self
    }

    #[must_use]
    pub fn with_progress(mut self, progress: Option<ProgressFormat>) -> Self {
        self.progress = progress;
        self
    }

    #[must_use]
    pub fn with_credential_requirement(
        mut self,
        credential_requirement: Option<&'static str>,
    ) -> Self {
        self.credential_requirement = credential_requirement;
        self
    }

    #[must_use]
    pub fn with_server(&self, server: Option<&str>) -> Self {
        let mut ctx = self.clone();
        ctx.server = server.map(str::to_owned);
        ctx.inferred_server = None;
        ctx
    }

    pub(crate) fn with_environment_server(mut self, server: Option<std::ffi::OsString>) -> Self {
        self.environment_server = server;
        self
    }

    pub(crate) fn selected_server(&self) -> Result<Option<&str>> {
        if self.inline_server.is_some() {
            return Ok(None);
        }
        if let Some(server) = self.server.as_deref() {
            return Ok(Some(server));
        }
        let Some(server) = self
            .environment_server
            .as_deref()
            .filter(|value| !value.is_empty())
        else {
            return Ok(None);
        };
        server.to_str().map(Some).ok_or_else(|| {
            BzrError::input_field(
                "BZR_SERVER must be valid Unicode; unset it or use --server or --server-url".into(),
                "BZR_SERVER",
                None,
            )
        })
    }

    pub(crate) fn with_server_selection(
        &self,
        inferred: Option<&str>,
        origin: InferredServer,
    ) -> Self {
        if self.inline_server.is_some() {
            return self.clone();
        }
        let explicit = self.server();
        let mut ctx = self.with_server(explicit.or(inferred));
        if explicit.is_none() {
            ctx.inferred_server = Some(origin);
        }
        ctx
    }

    pub(crate) fn verify_inferred_server(&self, trusted: &Config) -> Result<()> {
        let agrees = match &self.inferred_server {
            None => true,
            Some(InferredServer::UrlHost(host)) => {
                trusted.server_name_for_hostname(host) == self.server()
            }
            Some(InferredServer::SavedQuery(name)) => trusted
                .queries
                .get(name)
                .is_some_and(|query| query.server.as_deref() == self.server()),
        };
        if !agrees {
            return Err(BzrError::config(
                "server selection changed while resolving a credential helper; \
                 retry with the current configuration",
            ));
        }
        Ok(())
    }

    pub(crate) fn command_cache(&self) -> &crate::credentials::command::CommandCache {
        &self.command_cache
    }

    #[must_use]
    pub fn server(&self) -> Option<&str> {
        self.server.as_deref()
    }

    #[must_use]
    pub fn format(&self) -> OutputFormat {
        self.format
    }

    #[must_use]
    pub fn api(&self) -> Option<ApiMode> {
        self.api
    }

    #[must_use]
    pub fn dry_run(&self) -> bool {
        self.dry_run
    }

    #[must_use]
    pub fn assume_yes(&self) -> bool {
        self.assume_yes
    }

    #[must_use]
    pub fn inline_server(&self) -> Option<&InlineServer> {
        self.inline_server.as_ref()
    }

    #[must_use]
    pub fn config_path_override(&self) -> Option<&Path> {
        self.config_path_override.as_deref()
    }

    pub(crate) fn connected_config_path<'a>(
        &'a self,
        client: &'a crate::client::BugzillaClient,
    ) -> Option<&'a Path> {
        client
            .config_path
            .as_deref()
            .or_else(|| self.config_path_override())
    }

    #[must_use]
    pub fn request_timeout(&self) -> Duration {
        self.request_timeout
    }

    #[must_use]
    pub fn retry_max(&self) -> u32 {
        self.retry_max
    }

    #[must_use]
    pub fn credential_requirement(&self) -> Option<&'static str> {
        self.credential_requirement
    }

    #[must_use]
    pub fn progress(&self) -> Option<ProgressFormat> {
        self.progress
    }
}

#[cfg(test)]
#[path = "context_tests.rs"]
mod tests;

/// Resolve the opt-in without exposing an invalid environment value.
pub(crate) fn resolve_no_input(flag: bool, value: Option<&std::ffi::OsStr>) -> Result<bool> {
    if flag {
        return Ok(true);
    }
    let Some(value) = value else { return Ok(false) };
    let invalid = || {
        BzrError::input_field(
            "BZR_NO_INPUT must be 1/true/yes/on or 0/false/no/off (or empty); \
            use --no-input to enable"
                .into(),
            "BZR_NO_INPUT",
            None,
        )
    };
    let value = value.to_str().ok_or_else(invalid)?;
    let value = value.to_ascii_lowercase();
    if ["1", "true", "yes", "on"].contains(&value.as_str()) {
        return Ok(true);
    }
    if ["", "0", "false", "no", "off"].contains(&value.as_str()) {
        return Ok(false);
    }
    Err(invalid())
}
