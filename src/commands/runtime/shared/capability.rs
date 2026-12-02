//! Server capability gating for vendor-extension parameters (ADR-0052).
//!
//! Some Bugzilla search and mutation parameters are Red Hat extensions rather
//! than upstream API. Upstream Bugzilla accepts them and silently discards
//! them, so forwarding one produces a result that looks filtered and is not.
//! bzr therefore establishes support before dispatching and refuses otherwise.
//!
//! The capability is read from the per-server detection state in config,
//! probed over the transport in use on a cache miss, and written back —
//! the same shape as the auth-method / API-mode / server-version state that
//! `connection::detect` already persists.

use std::path::Path;

use crate::client::BugzillaClient;
use crate::commands::runtime::invocation::CommandContext;
use crate::config::Config;
use crate::error::{BzrError, Result, CAPABILITY_ABSENT, CAPABILITY_UNDETERMINED};

/// The Bugzilla extension that provides saved-search resolution on Red Hat
/// Bugzilla. Presence of this extension is a *proxy* for a patched
/// `Bug.search`, not proof of one — see ADR-0052's consequences.
pub(crate) const RED_HAT_EXTENSION: &str = "RedHat";
/// Vendor extension that owns external tracker mutations on RHBZ.
pub(crate) const EXTERNAL_BUGS_EXTENSION: &str = "ExternalBugs";

/// Capabilities bzr can act on. Only these are cached: the probe response is
/// server-controlled and unbounded, and persisting the whole advertised list
/// would write arbitrary server text into the user's config for no gain — the
/// only consumer is a membership test against this table.
const KNOWN_CAPABILITIES: &[&str] = &[EXTERNAL_BUGS_EXTENSION, RED_HAT_EXTENSION];

/// Label for a server whose configuration could not be read at message time.
const UNKNOWN_SERVER_LABEL: &str = "(unresolved server)";

/// What a refusal is about: the three strings every message needs, carried
/// together so they cannot drift apart between the two failure paths.
struct Subject<'a> {
    capability: &'a str,
    operation: &'a str,
    server: &'a str,
}

/// Ensure `capability` is advertised by the server, or fail before dispatch.
///
/// `operation` is the user-facing first clause of the error message (e.g.
/// `saved search 'triage'`), so the message reads as operation, cause, fix.
///
/// Three outcomes, deliberately distinct: advertised, not advertised, and
/// undetermined. Collapsing the third into the second would let a transient
/// network fault masquerade as a statement about the server's capabilities.
pub(crate) async fn require_server_capability(
    ctx: &CommandContext,
    client: &BugzillaClient,
    capability: &str,
    operation: &str,
) -> Result<()> {
    // Resolve the configured entry once: both the message label and the cache
    // read come from it, and a second load could disagree with the first.
    // An inline `--server-url` connection has no entry at all.
    let config_path = ctx.connected_config_path(client);
    let configured = if ctx.inline_server().is_some() {
        None
    } else {
        cached_server_name_and_extensions(config_path, ctx.server())
    };
    let server = server_label(ctx, configured.as_ref());
    let subject = Subject {
        capability,
        operation,
        server: &server,
    };
    let Resolved { extensions, cached } =
        resolve_extensions(config_path, client, configured, &subject).await?;
    if extensions.iter().any(|name| name == capability) {
        Ok(())
    } else {
        Err(unsupported(&subject, cached))
    }
}

/// How the connected server is named in a message.
///
/// An inline connection has no configured name, so it is named by the host it
/// actually probed — sanitized, because an inline URL can carry an API key in
/// a query parameter.
fn server_label(ctx: &CommandContext, configured: Option<&CachedServer>) -> String {
    if let Some(inline) = ctx.inline_server() {
        // Origin + path only: an inline URL can carry an API key in a query
        // parameter, and this string reaches stderr and the JSON error body.
        return match reqwest::Url::parse(&inline.url) {
            Ok(url) => format!(
                "at {}{}",
                url.origin().ascii_serialization(),
                url.path().trim_end_matches('/')
            ),
            Err(_) => UNKNOWN_SERVER_LABEL.to_string(),
        };
    }
    configured.map_or_else(
        || UNKNOWN_SERVER_LABEL.to_string(),
        |server| format!("'{}'", server.name),
    )
}

/// Cached-or-probed extension names for the connected server.
///
/// A probe failure is an `Err`, never an empty list, so the caller cannot
/// accidentally treat "could not ask" as "not supported".
async fn resolve_extensions(
    config_path: Option<&Path>,
    client: &BugzillaClient,
    cached_server: Option<CachedServer>,
    subject: &Subject<'_>,
) -> Result<Resolved> {
    if let Some(CachedServer {
        extensions: Some(extensions),
        ..
    }) = &cached_server
    {
        return Ok(Resolved {
            extensions: extensions.clone(),
            cached: true,
        });
    }

    let advertised = client
        .server_extensions()
        .await
        .map_err(|e| undetermined(subject, &e))?
        .extensions;
    let mut names: Vec<String> = KNOWN_CAPABILITIES
        .iter()
        .filter(|known| advertised.contains_key(**known))
        .map(|known| (*known).to_string())
        .collect();
    names.sort_unstable();

    // `cached` reports what actually happened, not a proxy for it: an inline
    // connection and an unreadable config both reach here with nothing to
    // write, and neither should be told its answer was cached.
    let cached = cached_server
        .is_some_and(|server| persist_extensions(config_path, &server, client.base_url(), &names));
    Ok(Resolved {
        extensions: names,
        cached,
    })
}

/// A resolved capability answer and whether it is backed by the config cache.
struct Resolved {
    extensions: Vec<String>,
    cached: bool,
}

/// Read the configured server's name and any cached extension list.
///
/// A configuration that cannot be read or has no resolvable server is not this
/// helper's problem to report — the connection it was handed already succeeded —
/// so it degrades to an uncached probe rather than failing the command here.
fn cached_server_name_and_extensions(
    config_path: Option<&Path>,
    selected: Option<&str>,
) -> Option<CachedServer> {
    let config = Config::load_at(config_path).ok()?;
    let (name, srv) = config.resolve_server(selected).ok()?;
    // Trust the cache only while it still describes this URL *and* was written
    // against the same capability allowlist. A name re-pointed at another host
    // would otherwise inherit an answer that lets the gate pass for a server
    // that never advertised it; a cache written before a capability was added
    // to the table would otherwise report it as "not advertised".
    let url_matches = srv.server_extensions_url.as_deref() == Some(srv.url.as_str());
    let allowlist_matches = srv
        .server_extensions_known
        .as_deref()
        .is_some_and(|known| known == known_capabilities());
    let cached = if url_matches && allowlist_matches {
        srv.server_extensions.clone()
    } else {
        None
    };
    Some(CachedServer {
        name: name.to_string(),
        extensions: cached,
    })
}

/// The configured server a capability answer belongs to.
struct CachedServer {
    name: String,
    extensions: Option<Vec<String>>,
}

/// `KNOWN_CAPABILITIES` as an owned sorted vector, for comparison against the
/// snapshot persisted alongside a cached answer.
fn known_capabilities() -> Vec<String> {
    let mut known: Vec<String> = KNOWN_CAPABILITIES
        .iter()
        .map(|c| (*c).to_string())
        .collect();
    known.sort_unstable();
    known
}

/// Cache the probed extension list under the config lock.
///
/// Best-effort: a server removed concurrently, or a config that cannot be
/// written, costs one extra probe next time and is not worth failing a
/// successful command over. Logged, not silent.
/// Cache the probed answer, returning whether it was actually written.
///
/// `probed_url` is the client's own base URL — the host the probe was issued
/// against — not a value re-read from config, which can have changed since the
/// connection was built.
fn persist_extensions(
    config_path: Option<&Path>,
    server: &CachedServer,
    probed_url: &str,
    names: &[String],
) -> bool {
    let server_name = server.name.as_str();
    let mut written = false;
    let result = Config::update_locked_at(config_path, |config| {
        if let Some(srv) = config.servers.get_mut(server_name) {
            // The entry may have been re-pointed between connect and this
            // write. Stamping the new URL onto an answer probed from the old
            // host is exactly the fail-open the URL binding exists to prevent,
            // so skip instead — costing one extra probe next time.
            if srv.url.trim_end_matches('/') == probed_url.trim_end_matches('/') {
                srv.server_extensions_url = Some(srv.url.clone());
                srv.server_extensions_known = Some(known_capabilities());
                srv.server_extensions = Some(names.to_vec());
                written = true;
            } else {
                tracing::debug!(
                    "server '{server_name}' was re-pointed during the capability probe; \
                     not caching the result"
                );
            }
        }
        Ok(())
    });
    if let Err(e) = result {
        tracing::debug!("could not cache server extensions for '{server_name}': {e}");
        return false;
    }
    written
}

fn unsupported(subject: &Subject<'_>, cacheable: bool) -> BzrError {
    let Subject {
        capability,
        operation,
        server,
    } = *subject;
    // Only a configured server has a cached answer to explain; an inline
    // `--server-url` connection probes every time.
    let cache_note = if cacheable {
        " This answer is cached per server: if the server has since been \
         upgraded, clear `server_extensions` for it in config.toml to re-probe."
    } else {
        ""
    };
    BzrError::UnsupportedServerCapability {
        capability: capability.to_string(),
        status: CAPABILITY_ABSENT,
        operation: operation.to_string(),
        detail: format!(
            "server {server} does not implement the Bugzilla '{capability}' \
             extension (not advertised in the server's extension list). Stock Bugzilla \
             accepts this parameter and ignores it, so bzr refuses rather than \
             returning an unfiltered result; use `bzr bug list` filters, or \
             `bzr query` for a saved query stored locally.{cache_note}"
        ),
    }
}

fn undetermined(subject: &Subject<'_>, error: &BzrError) -> BzrError {
    let Subject {
        capability,
        operation,
        server,
    } = *subject;
    BzrError::UnsupportedServerCapability {
        capability: capability.to_string(),
        status: CAPABILITY_UNDETERMINED,
        operation: operation.to_string(),
        detail: format!(
            "could not determine whether server {server} implements the Bugzilla \
             '{capability}' extension: reading the server's extension list failed \
             ({error}). This is not evidence the extension is absent; retry, or \
             check that the server is reachable over the API mode in use"
        ),
    }
}

#[cfg(test)]
#[path = "capability_tests.rs"]
mod tests;
