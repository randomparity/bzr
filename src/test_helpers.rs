//! Shared test utilities used by both unit tests (`src/`) and integration tests (`tests/`).
//!
//! Tests select a throwaway config by explicit path, not by environment
//! (ADR-0002): [`setup_isolated_env`](crate::test_helpers::setup_isolated_env) and
//! [`setup_empty_isolated_env`](crate::test_helpers::setup_empty_isolated_env) return a
//! path to hand to `CommandContext::with_config_path_override` or `--config`.
//! No helper here mutates `XDG_CONFIG_HOME`. A test still needs `ENV_LOCK` only
//! when it mutates a process-global variable in its own body — see the retained
//! categories in ADR-0002.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::sync::{Arc, Mutex, OnceLock};

static TRACING_REGISTRATION_SENTINEL: OnceLock<tracing::Dispatch> = OnceLock::new();

/// Restores the native editor value before the fixture releases `ENV_LOCK`.
#[cfg(test)]
pub(crate) struct ScopedEditor<'a> {
    previous: Option<std::ffi::OsString>,
    lock: &'a tokio::sync::MutexGuard<'static, ()>,
}

#[cfg(test)]
impl<'a> ScopedEditor<'a> {
    pub(crate) fn replace(
        lock: &'a tokio::sync::MutexGuard<'static, ()>,
        value: Option<&std::ffi::OsStr>,
    ) -> Self {
        let previous = std::env::var_os("EDITOR");
        Self::write(lock, value);
        Self { previous, lock }
    }

    /// Point `EDITOR` at one fixture program, quoted as a single native word (ADR 0150).
    pub(crate) fn program(
        lock: &'a tokio::sync::MutexGuard<'static, ()>,
        program: &std::path::Path,
    ) -> Self {
        let value = editor_value(&program.to_string_lossy());
        Self::replace(lock, Some(std::ffi::OsStr::new(&value)))
    }

    fn write(_lock: &tokio::sync::MutexGuard<'_, ()>, value: Option<&std::ffi::OsStr>) {
        // SAFETY: The borrowed ENV_LOCK guard serializes participating fixtures
        // throughout installation and restoration, as required by ADR-0002.
        unsafe {
            if let Some(value) = value {
                std::env::set_var("EDITOR", value);
            } else {
                std::env::remove_var("EDITOR");
            }
        }
    }
}

#[cfg(test)]
impl Drop for ScopedEditor<'_> {
    fn drop(&mut self) {
        Self::write(self.lock, self.previous.as_deref());
    }
}

/// Quote `program` as one `EDITOR` word in the native grammar (ADR 0150).
#[cfg(test)]
pub(crate) fn editor_value(program: &str) -> String {
    if cfg!(windows) {
        format!("\"{program}\"")
    } else {
        format!("'{}'", program.replace('\'', r"'\''"))
    }
}

/// Captures formatted tracing events emitted by the current thread.
pub struct TracingCapture {
    bytes: Arc<Mutex<Vec<u8>>>,
}

struct CaptureWriter(Arc<Mutex<Vec<u8>>>);

impl Write for CaptureWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl TracingCapture {
    /// Install a thread-local tracing subscriber and return its capture handle.
    pub fn install(level: tracing::Level) -> (Self, tracing::dispatcher::DefaultGuard) {
        // Keep tracing-core out of its single-dispatch callsite fast path: a callsite first
        // reached on another test thread could otherwise cache `never` for this capture.
        TRACING_REGISTRATION_SENTINEL
            .get_or_init(|| tracing::Dispatch::new(tracing::subscriber::NoSubscriber::default()));
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let writer_bytes = Arc::clone(&bytes);
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(level)
            .with_writer(move || CaptureWriter(Arc::clone(&writer_bytes)))
            .finish();
        let guard = tracing::subscriber::set_default(subscriber);
        (Self { bytes }, guard)
    }

    /// Return the captured log stream as UTF-8 with invalid bytes replaced.
    pub fn output(&self) -> String {
        let bytes = self
            .bytes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

/// Pin `tempfile`'s default temp root for this test process, once, so that
/// creating a temp directory stops consulting the environment (ADR-0002).
///
/// `tempfile` otherwise resolves its default root per creation, via
/// `std::env::temp_dir` → `std::env::var_os("TMPDIR")`. That read is already
/// ordered against `std::env::set_var` by std's own env lock, so this is
/// **defence in depth, not the repair of a live race** — it removes the
/// dependency on that std implementation detail rather than fixing a bug. The
/// root is still taken from `std::env::temp_dir()`, but exactly once per
/// process instead of once per temp directory, and test files keep landing
/// where they always have.
///
/// Two limits, both deliberate:
///
/// - `tempfile::env::override_temp_dir` is a one-shot `OnceCell`: the first
///   call in the process wins and later ones report the existing root. This
///   installs on first use rather than at process start, because a Rust test
///   binary has no pre-`main` hook without a new dependency. A test that builds
///   a `tempfile::TempDir` directly, before any helper here has run, still
///   performs one `TMPDIR` read — and most test files do build them directly.
/// - It is per process, so each test binary installs its own.
pub fn init_temp_root() {
    static INIT: OnceLock<()> = OnceLock::new();
    INIT.get_or_init(|| {
        // `Err` means another caller won the race. It resolved the same
        // `std::env::temp_dir()` we would have, so there is nothing to reconcile.
        let _ = tempfile::env::override_temp_dir(&std::env::temp_dir());
    });
}

/// The TOML body used by [`setup_isolated_env`]: one
/// `[servers.test]` server with a literal api key and cached auth/API mode, so
/// connect takes the cached path without re-detecting. The `auth_method_source`
/// stamp is what makes the cached auth trustworthy (ADR-0066); without it every
/// test connect re-detects and the mock request counts shift.
fn default_test_config(server_url: &str) -> String {
    format!(
        r#"
default_server = "test"

[servers.test]
url = "{server_url}"
api_key = "test-key"

[servers.test.discovery]
url = "{server_url}"
generation = 1
auth_method = "header"
auth_method_source = "{source}"
api_mode = "rest"
server_version = "5.2"
"#,
        source = crate::config::AUTH_METHOD_SOURCE_DETECTED,
    )
}

/// Write `contents` to `<tmp>/bzr/config.toml`, hardening permissions on unix,
/// and return the config file path. This performs **no** process-environment
/// mutation: pass the returned path to
/// `CommandContext::with_config_path_override` (or the `--config` flag) so config
/// resolution never consults `XDG_CONFIG_HOME`, and the test needs no `ENV_LOCK`.
///
/// # Panics
///
/// Panics if the config directory or file cannot be created.
#[expect(clippy::unwrap_used)]
pub fn write_config_to(tmp: &tempfile::TempDir, contents: &str) -> std::path::PathBuf {
    let config_dir = tmp.path().join("bzr");
    std::fs::create_dir_all(&config_dir).unwrap();
    let config_path = config_dir.join("config.toml");
    std::fs::write(&config_path, contents).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        std::fs::set_permissions(tmp.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::set_permissions(&config_dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::set_permissions(&config_path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    config_path
}

/// Start a mock server, write the default `[servers.test]` config to an
/// isolated temp path, and return the path. The test selects this config by
/// passing the path to `CommandContext::with_config_path_override` (or
/// `--config`), so it mutates no process environment, acquires no `ENV_LOCK`,
/// and runs in parallel.
///
/// # Panics
///
/// Panics if the temp directory cannot be created.
#[expect(clippy::unwrap_used)]
pub async fn setup_isolated_env() -> (wiremock::MockServer, tempfile::TempDir, std::path::PathBuf) {
    init_temp_root();
    let mock = wiremock::MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config_to(&tmp, &default_test_config(&mock.uri()));
    (mock, tmp, config_path)
}

/// Create an isolated temp root and return the config path *inside* it without
/// writing the file. Use this to exercise paths that must fail *before* config
/// load / network connect: a missing config makes any `connect_and_configure`
/// fail, so a test that still expects a local validation/IO error proves that
/// error wins the ordering race. Pass the path to
/// `CommandContext::with_config_path_override` (or `--config`); the test
/// mutates no process environment, acquires no `ENV_LOCK`, and runs in
/// parallel (ADR-0002).
///
/// Keep the returned `TempDir` alive for the test: dropping it removes the
/// root out from under the path.
///
/// The root is hardened to `0700` on unix for the same reason
/// [`write_config_to`] hardens the one it writes into: a shared `/tmp` on a CI
/// runner would otherwise leave it listable by every other local user.
///
/// # Panics
///
/// Panics if the temp directory cannot be created.
#[expect(clippy::unwrap_used)]
pub fn setup_empty_isolated_env() -> (tempfile::TempDir, std::path::PathBuf) {
    init_temp_root();
    let tmp = tempfile::TempDir::new().unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        std::fs::set_permissions(tmp.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let config_path = tmp.path().join("bzr").join("config.toml");
    (tmp, config_path)
}

// ── Config command test support ──────────────────────────────────────
//
// Shared by the per-leaf `config/*_tests.rs` siblings. Config commands are
// local-only (no network client), so these helpers never start a mock
// server; they drive `config::execute` against the explicit config path the
// test was handed by `setup_empty_isolated_env` or `setup_isolated_env`.

/// Load and validate the config at an explicit path (ADR-0002). Consults no
/// environment variable, so the caller needs no `ENV_LOCK`.
///
/// # Panics
///
/// Panics if the config cannot be loaded or fails validation.
#[expect(clippy::unwrap_used)]
pub fn load_config_at(config_path: &std::path::Path) -> crate::config::Config {
    crate::config::Config::load_at(Some(config_path)).unwrap()
}

/// Load the config at an explicit path *without* validation (ADR-0002) — for
/// asserting on-disk states the validator rejects, such as the credential-less
/// server `unset-keyring` leaves behind.
///
/// # Panics
///
/// Panics if the config file cannot be read or parsed.
#[expect(clippy::unwrap_used)]
pub fn load_config_unvalidated_at(config_path: &std::path::Path) -> crate::config::Config {
    let content = std::fs::read_to_string(config_path).unwrap();
    toml::from_str(&content).unwrap()
}

/// Apply a validated mutation to the config at an explicit path (ADR-0002).
pub fn update_config_at(
    config_path: &std::path::Path,
    mutator: impl FnOnce(&mut crate::config::Config) -> crate::error::Result<()>,
) -> crate::error::Result<crate::config::Config> {
    crate::config::Config::update_locked_at(Some(config_path), mutator)
}

/// Apply a mutation at an explicit path *without* whole-config validation
/// (ADR-0002).
pub fn update_config_without_validation_at(
    config_path: &std::path::Path,
    mutator: impl FnOnce(&mut crate::config::Config) -> crate::error::Result<()>,
) -> crate::error::Result<crate::config::Config> {
    crate::config::Config::update_locked_without_validation_at(Some(config_path), mutator)
}

/// Seed an inline-API-key server via `config set-server` against an explicit
/// config path (ADR-0002). Consults no environment variable, so the caller
/// needs no `ENV_LOCK`.
///
/// # Panics
///
/// Panics if the `set-server` command returns an error.
#[expect(clippy::unwrap_used)]
pub async fn seed_inline_server_at(
    config_path: &std::path::Path,
    name: &str,
    url: &str,
    api_key: &str,
) {
    let mut io = CapturedIo::new();
    crate::commands::config::execute(
        &crate::cli::ConfigAction::SetServer {
            name: name.into(),
            url: url.into(),
            api_key: Some(api_key.into()),
            api_key_env: None,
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
        &json_context(config_path),
        &mut io.writers(),
    )
    .await
    .unwrap();
}

/// A `--json` [`CommandContext`] whose config resolution is pinned to
/// `config_path`, bypassing `BZR_CONFIG` and `XDG_CONFIG_HOME` entirely
/// (ADR-0002).
///
/// [`CommandContext`]: crate::commands::runtime::invocation::CommandContext
pub(crate) fn json_context(
    config_path: &std::path::Path,
) -> crate::commands::runtime::invocation::CommandContext {
    crate::commands::runtime::invocation::CommandContext::new(
        None,
        crate::types::output::OutputFormat::Json,
        None,
    )
    .with_config_path_override(Some(config_path.to_path_buf()))
}

/// Run a `ConfigAction` against an explicit config path (ADR-0002), capture
/// stdout, and parse it as JSON. Consults no environment variable, so the
/// caller needs no `ENV_LOCK`.
///
/// Gated to `cfg(test)`: it takes the crate-internal `ConfigAction`, so only
/// in-crate unit tests can call it (integration tests drive config through
/// `dispatch`).
///
/// # Panics
///
/// Panics if the command errors or its stdout is not valid JSON.
#[cfg(test)]
#[expect(clippy::unwrap_used)]
pub(crate) async fn run_config_action_json_at(
    config_path: &std::path::Path,
    action: crate::cli::ConfigAction,
) -> serde_json::Value {
    let mut io = CapturedIo::new();
    crate::commands::config::execute(&action, &json_context(config_path), &mut io.writers())
        .await
        .unwrap();
    json_envelope_data(io.out_str())
}

/// Parse `args` as a `bzr` command line and dispatch it against an explicit
/// config path (ADR-0002). Returns stdout, stderr and the exit code.
///
/// # Panics
///
/// Panics if `args` is not a valid command line.
#[cfg(test)]
#[expect(clippy::unwrap_used)]
pub(crate) async fn run_cli_at(
    config_path: &std::path::Path,
    format: crate::types::output::OutputFormat,
    args: &[&str],
) -> (String, String, i32) {
    let path = config_path.to_str().unwrap();
    let args = [&["bzr", "--config", path], args].concat();
    let cli = <crate::cli::Cli as clap::Parser>::try_parse_from(args).unwrap();
    let mut io = CapturedIo::new();
    let result = dispatch(&cli, format, &mut io.writers()).await;
    let exit = result.map_or_else(|e| e.exit_code(), |()| 0);
    (io.out_str().to_string(), io.err_str().to_string(), exit)
}

/// Seed a keyring-backed secret for `server` against an explicit config path
/// (ADR-0002), storing it under the caller-supplied keychain `service`.
///
/// The caller must have installed the test store with
/// `keyring::install_test_store()` first. Without it `ensure_default_store`
/// registers the *platform-native* keychain, and this helper writes the test
/// secret into the developer's own keychain, where it persists after the run.
/// That is why this helper is `#[cfg(test)]` and not merely feature-gated:
/// `install_test_store` is `#[cfg(test)]` too, so the gate makes the
/// precondition satisfiable wherever the helper compiles at all.
///
/// # The `install_test_store` seam
///
/// Two process-global facts sit under this helper, and the explicit config path
/// removes neither. They are settled here so the migrations that consume this
/// helper do not each re-decide them:
///
/// 1. **The secret arrives through a process-global env var.** The
///    `BZR_KEYRING_TEST_SECRET` hook in `config::keyring` is the only
///    non-interactive way to feed `set-keyring` a secret, so seeding *is* env
///    mutation — exactly the category ADR-0002 retains `ENV_LOCK` for. This
///    helper therefore takes `ENV_LOCK` itself, for the set/run/unset window
///    only, instead of asking a lock-free caller to hold it across its awaits.
///    **Do not call this from a test that already holds `ENV_LOCK`** — one of
///    the retained env-mutating tests that acquires the guard in its own body:
///    `ENV_LOCK` is not reentrant, so such a test would deadlock. It seeds the
///    store inline instead, under the guard it already holds. No test does this
///    today; the acquisition below is wrapped in a timeout so that the mistake
///    panics with a message naming it, rather than hanging the suite with no
///    failing test name — a hang this repository has learned is expensive to
///    attribute. See `# Panics` for the bound.
///
/// 2. **The test credential store is shared and never reset.**
///    `keyring::install_test_store` memoizes one `OnceLock` store for the whole
///    process, backed by a map keyed on `(service, account)` — where `service`
///    defaults to `"bzr"` and `account` to the server name. Server names are
///    load-bearing assertions and are *not* unique across test files
///    (`"keepme"` appears in both the rename and remove suites, each of which
///    then deletes that key), so once `ENV_LOCK` stops serializing whole tests
///    the account half cannot keep the keys disjoint. `service` is therefore a
///    required parameter here rather than an `Option`: each call site picks a
///    value unique to its test, and `ConfigAction::SetKeyring`'s existing
///    `service` field carries it to both the store and the persisted
///    `KeyringRef` with no production change.
///
/// # Panics
///
/// Panics if the `set-keyring` command returns an error, or if `ENV_LOCK` is
/// still held after five minutes — see the deadlock note above.
///
/// That bound is deliberately far above any honest wait rather than tight. It
/// only has to separate "queued" from "parked forever". Since the ADR-0002
/// migration completed there is no helper that hands the guard back to a
/// caller, so a critical section is one test's own env-mutating window rather
/// than a whole test body, and the retained holders are few enough that no
/// honest queue approaches five minutes. Deadlock, by contrast, never clears —
/// so any wait near the bound is the mistake above, not contention.
#[cfg(test)]
#[cfg(feature = "keyring")]
#[expect(clippy::expect_used, clippy::unwrap_used)]
pub async fn seed_keyring_secret_at(
    config_path: &std::path::Path,
    server: &str,
    secret: &str,
    service: &str,
) {
    let _lock = tokio::time::timeout(std::time::Duration::from_secs(300), super::ENV_LOCK.lock())
        .await
        .expect(
            "seed_keyring_secret_at timed out taking ENV_LOCK. Either it was called from a test \
         that already holds the guard — ENV_LOCK is not reentrant, so such a test must seed the \
         store inline under the guard it holds — or an ENV_LOCK holder stalled",
        );
    let mut io = CapturedIo::new();
    // SAFETY: Serialized by ENV_LOCK against the other ENV_LOCK participants —
    // the guard taken above is held for this whole window — and ordered against
    // every `std::env` reader by std's own env lock.
    //
    // An earlier version of this comment cited a `TMPDIR` read by a lock-free
    // parallel test as an open hazard owned by #831. That was wrong, and #831
    // resolved it by refuting it: `tempfile` reaches `TMPDIR` through
    // `std::env::temp_dir` -> `std::env::var_os`, which takes the read half of
    // the same lock `set_var` takes the write half of, so it is ordered. The
    // reads `set_var`'s contract does *not* cover are the ones that bypass
    // `std::env` entirely — libc `getaddrinfo` being the only such reader this
    // repository has identified. Since #857 no test resolves a hostname, so
    // that one no longer runs at all. This is not a proof that the dependency
    // tree contains no other; ADR-0002's "`set_var` is not sound in general"
    // still governs anything else in it. See the ADR-0002 amendments.
    unsafe { std::env::set_var("BZR_KEYRING_TEST_SECRET", secret) };
    let result = crate::commands::config::execute(
        &crate::cli::ConfigAction::SetKeyring {
            api_key_env: Some("BZR_KEYRING_TEST_SECRET".into()),
            api_key_stdin: false,

            name: server.into(),
            service: Some(service.to_owned()),
            account: None,
        },
        &json_context(config_path),
        &mut io.writers(),
    )
    .await;
    // SAFETY: as above. Unset before unwrapping, so a failing command cannot
    // leak the synthetic input variable into whichever test next acquires ENV_LOCK.
    unsafe { std::env::remove_var("BZR_KEYRING_TEST_SECRET") };
    result.unwrap();
}

/// Parse the captured stdout of a `--json` command, assert it carries the
/// versioned envelope (`schema_version` == [`crate::output::SCHEMA_VERSION`]),
/// and return the inner `data` payload so existing per-field assertions read
/// unchanged. Use for pretty `--json` (enveloped) output only — `--output
/// ndjson` records and `bzr schema <name>` documents stay bare and must be
/// parsed directly.
///
/// # Panics
///
/// Panics if `raw` is not valid JSON, lacks the `schema_version` envelope, or
/// has no `data` field.
#[must_use]
#[expect(clippy::unwrap_used)]
pub fn json_envelope_data(raw: &str) -> serde_json::Value {
    let parsed: serde_json::Value = serde_json::from_str(raw.trim()).unwrap();
    assert_eq!(
        parsed
            .get("schema_version")
            .and_then(serde_json::Value::as_str),
        Some(crate::output::SCHEMA_VERSION),
        "--json output must carry the schema_version envelope: {raw}"
    );
    parsed.get("data").cloned().unwrap()
}

/// A server-controlled string carrying both categories ADR 0065 escapes: a C0
/// ESC introducing a real ANSI clear-screen sequence, and a right-to-left
/// override. Feed it through a writer's server-controlled fields, then assert
/// with [`assert_terminal_controls_escaped`].
pub const TERMINAL_CONTROL_PROBE: &str = "ev\u{1b}[2Jil\u{202e}";

/// Assert that a writer rendered [`TERMINAL_CONTROL_PROBE`] escaped rather than
/// raw. `what` names the writer so a failure says which one leaked.
///
/// Both halves matter: the first catches a writer that never escapes, the
/// second catches one that strips or replaces the payload instead — stripping
/// makes a forged row and an honest one look identical.
///
/// # Panics
///
/// Panics if `output` still carries a raw `U+001B` or `U+202E`, or if it
/// carries neither of their escaped spellings.
pub fn assert_terminal_controls_escaped(output: &str, what: &str) {
    assert!(
        !output.contains('\u{1b}') && !output.contains('\u{202e}'),
        "{what} leaked a raw control or bidi character to the terminal: {output:?}"
    );
    assert!(
        output.contains("\\u{1b}") && output.contains("\\u{202e}"),
        "{what} dropped the payload instead of escaping it: {output:?}"
    );
}

/// Build a full-shaped attachment fixture with common test defaults.
pub fn make_attachment(
    id: u64,
    bug_id: u64,
    file_name: &str,
    summary: &str,
    data: Option<String>,
) -> crate::types::attachment::Attachment {
    crate::types::attachment::Attachment {
        id,
        bug_id: Some(bug_id),
        file_name: Some(file_name.into()),
        summary: Some(summary.into()),
        content_type: Some("text/plain".into()),
        creator: Some("author@example.com".into()),
        creation_time: Some("2025-03-01T09:00:00Z".into()),
        last_change_time: Some("2025-03-02T10:00:00Z".into()),
        size: Some(1234),
        is_obsolete: Some(false),
        is_private: Some(false),
        is_patch: Some(false),
        flags: Vec::new(),
        data,
    }
}

/// Owned `Vec<u8>` buffers for capturing stdout and stderr in tests, plus
/// a `Writers` constructor that borrows them.
#[non_exhaustive]
pub struct CapturedIo {
    pub out: Vec<u8>,
    pub err: Vec<u8>,
}

impl CapturedIo {
    pub fn new() -> Self {
        Self {
            out: Vec::new(),
            err: Vec::new(),
        }
    }

    /// Construct a `Writers` borrowing this buffer pair.
    pub fn writers(&mut self) -> crate::output::writers::Writers<'_> {
        crate::output::writers::Writers::new(&mut self.out, &mut self.err)
    }

    /// View captured stdout as `&str` (non-UTF-8 bytes are replaced with the
    /// empty string — tests should hold UTF-8 invariants and this method
    /// makes assertion failures more readable than working in raw bytes).
    pub fn out_str(&self) -> &str {
        std::str::from_utf8(&self.out).unwrap_or("")
    }

    /// View captured stderr as `&str`. Same caveat as `out_str`.
    pub fn err_str(&self) -> &str {
        std::str::from_utf8(&self.err).unwrap_or("")
    }
}

impl Default for CapturedIo {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct BooleanChartTriple {
    field: String,
    operator: String,
    value: String,
}

impl BooleanChartTriple {
    fn new(field: &str, operator: &str, value: &str) -> Self {
        Self {
            field: field.to_string(),
            operator: operator.to_string(),
            value: value.to_string(),
        }
    }
}

#[derive(Default)]
struct BooleanChartParts {
    field: Option<String>,
    operator: Option<String>,
    value: Option<String>,
}

pub struct HasBooleanChartTriples {
    expected: BTreeSet<BooleanChartTriple>,
}

impl HasBooleanChartTriples {
    pub fn new(expected: &[(&str, &str, &str)]) -> Self {
        Self {
            expected: expected
                .iter()
                .map(|(field, operator, value)| BooleanChartTriple::new(field, operator, value))
                .collect(),
        }
    }
}

impl wiremock::Match for HasBooleanChartTriples {
    fn matches(&self, request: &wiremock::Request) -> bool {
        let actual = boolean_chart_triples(request);
        self.expected.iter().all(|triple| actual.contains(triple))
    }
}

fn boolean_chart_triples(request: &wiremock::Request) -> BTreeSet<BooleanChartTriple> {
    let mut parts_by_index = BTreeMap::<String, BooleanChartParts>::new();
    for (key, value) in request.url.query_pairs() {
        let Some((part, index)) = boolean_chart_key_part(&key) else {
            continue;
        };
        let parts = parts_by_index.entry(index.to_string()).or_default();
        match part {
            'f' => parts.field = Some(value.into_owned()),
            'o' => parts.operator = Some(value.into_owned()),
            'v' => parts.value = Some(value.into_owned()),
            _ => {}
        }
    }

    parts_by_index
        .into_values()
        .filter_map(|parts| {
            Some(BooleanChartTriple {
                field: parts.field?,
                operator: parts.operator?,
                value: parts.value?,
            })
        })
        .collect()
}

fn boolean_chart_key_part(key: &str) -> Option<(char, &str)> {
    if let Some(index) = key.strip_prefix('f') {
        return valid_boolean_chart_index(index).map(|index| ('f', index));
    }
    if let Some(index) = key.strip_prefix('o') {
        return valid_boolean_chart_index(index).map(|index| ('o', index));
    }
    if let Some(index) = key.strip_prefix('v') {
        return valid_boolean_chart_index(index).map(|index| ('v', index));
    }
    None
}

fn valid_boolean_chart_index(index: &str) -> Option<&str> {
    if !index.is_empty() && index.chars().all(|c| c.is_ascii_digit()) {
        Some(index)
    } else {
        None
    }
}

/// Build a mock XML-RPC Bug.search response containing one bug.
pub fn xmlrpc_bug_response(id: i64, summary: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
            <methodResponse><params><param><value><struct>
              <member><name>bugs</name><value><array><data>
                <value><struct>
                  <member><name>id</name><value><int>{id}</int></value></member>
                  <member><name>summary</name><value><string>{summary}</string></value></member>
                  <member><name>status</name><value><string>NEW</string></value></member>
                  <member><name>product</name><value><string>TestProduct</string></value></member>
                  <member><name>component</name><value><string>General</string></value></member>
                  <member><name>assigned_to</name><value><string>dev@example.com</string></value></member>
                  <member><name>priority</name><value><string>P1</string></value></member>
                  <member><name>severity</name><value><string>normal</string></value></member>
                  <member><name>keywords</name><value><array><data></data></array></value></member>
                  <member><name>blocks</name><value><array><data></data></array></value></member>
                  <member><name>depends_on</name><value><array><data></data></array></value></member>
                  <member><name>cc</name><value><array><data></data></array></value></member>
                </struct></value>
              </data></array></value></member>
            </struct></value></param></params></methodResponse>"#
    )
}

#[cfg(test)]
#[path = "test_helpers_tests.rs"]
mod tests;

/// Dispatch with no ambient server fallback, retaining the production dispatch path.
/// Environment-selection tests should invoke the binary in an isolated child instead.
pub async fn dispatch(
    cli: &crate::cli::Cli,
    format: crate::types::OutputFormat,
    w: &mut crate::output::writers::Writers<'_>,
) -> std::result::Result<(), crate::error::DispatchError> {
    crate::dispatch_with_environment_server(cli, format, w, None).await
}
