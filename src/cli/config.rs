use clap::Subcommand;

use crate::types::transport::AuthMethod;

#[derive(Subcommand)]
#[expect(
    clippy::doc_markdown,
    reason = "doc examples are literal shell commands; wrapping URLs in <> or identifiers in backticks would degrade copy-paste UX"
)]
pub(crate) enum ConfigAction {
    /// Import server settings from python-bugzilla's bugzillarc files.
    ///
    /// Without `--path`, reads `/etc/bugzillarc`, `~/.bugzillarc`, then
    /// `~/.config/python-bugzilla/bugzillarc`; later files take precedence.
    /// An explicit path imports just that file. The command is local-only and
    /// never contacts the imported servers.
    ImportBugzillarc {
        /// Import one bugzillarc file instead of the standard search paths.
        #[arg(long)]
        path: Option<std::path::PathBuf>,
    },
    /// Add or update a named server in the local config.
    ///
    /// `--url` is required. `--api-key` (inline) and `--api-key-env`
    /// (env-var indirection) are optional; omit both for public read-only
    /// servers. Writes and identity-derived commands require one credential
    /// source, and using the OS keychain is a separate step
    /// (`bzr config set-keyring`).
    ///
    /// TLS handling is mutually exclusive across these flags:
    /// `--tls-insecure` (accept any cert), `--tls-ca-cert <path>`
    /// (custom CA), `--tls-pin-sha256 <fp>` (pin a fingerprint), and
    /// `--tls-pin-now` (connect once to capture the current cert and
    /// pin it). `--tls-pin-clear` removes a stored pin; because that
    /// call only clears the pin, it cannot be combined with any
    /// credential, identity, or TLS flag.
    ///
    /// `--auth-method` overrides bzr's auto-detection of header
    /// vs. query-param API-key transport. Most servers don't need
    /// this -- bzr probes on first use and caches the working
    /// method.
    ///
    /// Examples:
    ///
    ///   bzr config set-server prod --url <https://bz.example.com> \
    ///     --api-key-env BZR_API_KEY
    ///   bzr config set-server staging --url <https://stage.example.com> \
    ///     --api-key-env STAGE_KEY --tls-pin-now
    ///   bzr config set-server self-hosted --url <https://bz.local> \
    ///     --api-key-env BZR_API_KEY \
    ///     --tls-ca-cert /etc/pki/tls/local-ca.pem
    ///
    /// See bzr-config-set-default(1) to pick which server `--server`
    /// resolves to by default and bzr-config-set-keyring(1) for OS
    /// keychain credential storage.
    #[command(verbatim_doc_comment)]
    SetServer {
        /// Server alias name
        name: String,
        /// Server URL, without a user name or password.
        ///
        /// A URL that contains a login is refused (exit 7), because it would
        /// be saved in the config file. Output shows a query as `?...` and a
        /// fragment as `#...`.
        #[arg(long)]
        url: String,
        /// API key, stored inline in the config file.
        ///
        /// Mutually exclusive with `--api-key-env`, `--api-key-command` and `--tls-pin-clear`.
        /// Inline keys can leak via shell history, process args, or backup
        /// copies of `config.toml` -- prefer `--api-key-env` or the keyring
        /// for anything beyond a throwaway test setup.
        #[arg(
            long,
            conflicts_with_all = ["api_key_env", "api_key_command", "tls_pin_clear"],
        )]
        api_key: Option<String>,
        /// Name of an environment variable that holds the API key.
        ///
        /// Mutually exclusive with `--api-key`, `--api-key-command` and `--tls-pin-clear`. The
        /// variable is resolved at command time, not at `set-server` time,
        /// so rotating the key only requires updating the env var (or the
        /// secret store backing it). Variable names are stored verbatim in
        /// the config file; the secret itself is not.
        #[arg(
            long,
            conflicts_with_all = ["api_key", "api_key_command", "tls_pin_clear"],
        )]
        api_key_env: Option<String>,
        /// API-key helper argv as a JSON array, for example `["op","read","op://Vault/Bug/key"]`.
        /// The selected named server runs this helper from the standard bzr config.
        #[arg(long, value_name = "JSON_ARGV", conflicts_with_all = ["api_key", "api_key_env", "tls_pin_clear"])]
        api_key_command: Option<String>,
        /// Login email for the Bugzilla 5.0/5.2 whoami fallback.
        ///
        /// Bugzilla 5.3+/BMO-derived servers use native whoami. Bugzilla
        /// 5.0/5.2 needs this email regardless of whether the API key uses
        /// header or query-parameter transport. Mutually exclusive with
        /// `--tls-pin-clear` (the clear path only clears the pin).
        #[arg(long, conflicts_with = "tls_pin_clear")]
        email: Option<String>,
        /// Override bzr's auto-detected API-key transport.
        ///
        /// Accepted values: `header` (use the
        /// `X-BUGZILLA-API-KEY` HTTP header) or `query-param` (use
        /// the `?api_key=...` query parameter). bzr probes both on
        /// first use and caches the working method per server;
        /// override only when the cached value is wrong (e.g. the
        /// server changed configuration).
        ///
        /// Setting this pins the value: bzr records it as a deliberate
        /// override and never re-probes it, while a value bzr detected
        /// itself is re-probed once after an upgrade that changes how
        /// detection works. Mutually exclusive with `--tls-pin-clear`
        /// (the clear path only clears the pin).
        #[arg(long, conflicts_with = "tls_pin_clear")]
        auth_method: Option<AuthMethod>,
        /// Accept invalid TLS certificates -- self-signed, expired, wrong host.
        ///
        /// Disables every TLS validation check for this server.
        /// Use only against a server you control or in a trusted
        /// development environment; the server's responses cannot
        /// be authenticated. Mutually exclusive with
        /// `--tls-ca-cert`, `--tls-pin-sha256`, `--tls-pin-now`,
        /// and `--tls-pin-clear`. Prefer one of those for self-signed or
        /// pinned-cert deployments.
        #[arg(
            long,
            conflicts_with_all = [
                "tls_ca_cert",
                "tls_pin_sha256",
                "tls_pin_now",
                "tls_pin_clear",
            ],
        )]
        tls_insecure: bool,
        /// Suppress only the disabled TLS verification warning for this server.
        ///
        /// Requires --tls-insecure. Agents must obtain explicit user authorization
        /// before enabling this acknowledgment. Does not restore TLS verification.
        /// set-server replaces the full entry: resupply credentials and settings.
        /// Omit this flag on replacement, or set tls_insecure_acknowledged = false
        /// in config.toml, to restore the warning.
        #[arg(long, requires = "tls_insecure")]
        tls_insecure_acknowledged: bool,
        /// Path to a PEM-encoded CA certificate file for this server.
        ///
        /// Adds the given CA to the trust store for this server
        /// without affecting other servers or the system trust
        /// store. Useful for self-hosted Bugzilla instances behind
        /// a private CA. Mutually exclusive with `--tls-insecure`,
        /// `--tls-pin-sha256`, `--tls-pin-now`, and `--tls-pin-clear`.
        #[arg(
            long,
            conflicts_with_all = [
                "tls_insecure",
                "tls_pin_sha256",
                "tls_pin_now",
                "tls_pin_clear",
            ],
        )]
        tls_ca_cert: Option<String>,
        /// Pin a certificate fingerprint in `sha256//<base64>` format.
        ///
        /// Once pinned, every subsequent connection to this server
        /// must present a leaf certificate whose DER bytes hash to
        /// this fingerprint; mismatches exit with code 13. Mutually
        /// exclusive with `--tls-insecure`, `--tls-ca-cert`,
        /// `--tls-pin-now`, and `--tls-pin-clear`. Use
        /// `--tls-pin-now` to capture the current cert
        /// automatically instead of computing the fingerprint by
        /// hand.
        #[arg(
            long,
            conflicts_with_all = ["tls_insecure", "tls_ca_cert", "tls_pin_now", "tls_pin_clear"],
        )]
        tls_pin_sha256: Option<String>,
        /// Connect to the server and pin its current certificate.
        ///
        /// Issues a one-shot TLS connection, captures the leaf
        /// certificate's SHA-256 fingerprint, and stores it as the
        /// pin (TOFU -- trust on first use). Subsequent connections
        /// require the same fingerprint. Mutually exclusive with
        /// `--tls-insecure`, `--tls-ca-cert`, `--tls-pin-sha256`,
        /// and `--tls-pin-clear`.
        #[arg(
            long,
            conflicts_with_all = ["tls_insecure", "tls_ca_cert", "tls_pin_sha256", "tls_pin_clear"],
        )]
        tls_pin_now: bool,
        /// Remove a stored certificate pin from this server.
        ///
        /// Reverts the server to default TLS validation against
        /// the OS trust store. This call only clears the pin -- it
        /// cannot set or change any other field -- so it is
        /// mutually exclusive with `--api-key`, `--api-key-env`,
        /// `--api-key-command`, `--email`, `--auth-method`,
        /// `--tls-insecure`, `--tls-ca-cert`, `--tls-pin-sha256`, and
        /// `--tls-pin-now`.
        /// To rotate a credential and drop a pin on an existing profile, use
        /// `bzr config update-server NAME --api-key-env NEW_KEY --clear tls-pin-sha256`.
        #[arg(
            long,
            conflicts_with_all = [
                "api_key",
                "api_key_env",
                "api_key_command",
                "email",
                "auth_method",
                "tls_insecure",
                "tls_ca_cert",
                "tls_pin_sha256",
                "tls_pin_now",
            ],
        )]
        tls_pin_clear: bool,
    },
    /// Change supplied fields of an existing server; omitted fields are preserved.
    ///
    /// One new credential source replaces the old local source or reference.
    /// Changing endpoints requires explicit credential and TLS clear/replacement.
    /// --dry-run validates offline and previews field names without saving.
    UpdateServer {
        /// Existing server alias.
        name: String,
        /// Replace the saved URL. A URL with a user name or password is refused.
        #[arg(long)]
        url: Option<String>,
        /// Replace credentials with an inline API key; prefer environment indirection.
        #[arg(long, conflicts_with_all = ["api_key_env", "api_key_command"])]
        api_key: Option<String>,
        /// Replace credentials with an environment-variable reference; does not resolve it.
        #[arg(long, conflicts_with_all = ["api_key", "api_key_command"])]
        api_key_env: Option<String>,
        /// Replace credentials with helper argv encoded as JSON; does not execute it.
        #[arg(long, conflicts_with_all = ["api_key", "api_key_env"])]
        api_key_command: Option<String>,
        /// Replace the login email.
        #[arg(long)]
        email: Option<String>,
        /// Pin an explicit API-key transport method.
        #[arg(long)]
        auth_method: Option<AuthMethod>,
        /// Replace TLS trust with disabled certificate verification.
        #[arg(long, conflicts_with_all = ["tls_ca_cert", "tls_pin_sha256", "tls_pin_now"])]
        tls_insecure: bool,
        /// Acknowledge the insecure warning; requires an insecure resulting profile.
        /// Agents must obtain explicit operator authorization first.
        #[arg(long)]
        tls_insecure_acknowledged: bool,
        /// Replace TLS trust with a custom CA file.
        #[arg(long, conflicts_with_all = ["tls_insecure", "tls_pin_sha256", "tls_pin_now"])]
        tls_ca_cert: Option<String>,
        /// Replace TLS trust with a sha256// certificate fingerprint.
        #[arg(long, conflicts_with_all = ["tls_insecure", "tls_ca_cert", "tls_pin_now"])]
        tls_pin_sha256: Option<String>,
        /// Capture the proposed HTTPS origin certificate and confirm outside the config lock.
        /// Dry-run previews pending capture offline. Real capture refuses --no-input.
        #[arg(long, conflicts_with_all = ["tls_insecure", "tls_ca_cert", "tls_pin_sha256"])]
        tls_pin_now: bool,
        /// Clear one optional field (repeatable).
        /// Clearing credentials removes local credential values and references.
        /// Keychain secrets and remote tokens remain intact.
        #[arg(long, value_name = "FIELD", value_parser = [
            "credentials", "email", "auth-method", "tls-insecure",
            "tls-insecure-acknowledged", "tls-ca-cert", "tls-pin-sha256",
        ])]
        clear: Vec<String>,
    },
    /// Pick which server is used when `--server` is not specified.
    ///
    /// The default server is used by every command that doesn't
    /// pass an explicit `--server <name>`. The named server must
    /// already exist in the config.
    ///
    /// Examples:
    ///
    ///   bzr config set-default prod
    ///   bzr config set-default staging
    ///
    /// See bzr-config-set-server(1) to add a server before making
    /// it default and bzr-config-show(1) to verify the current
    /// default.
    #[command(verbatim_doc_comment)]
    SetDefault {
        /// Server alias name
        name: String,
    },

    /// Print the current configuration.
    ///
    /// Lists every configured server with its URL, default-flag
    /// status, and credential indirection (env-var name, keyring
    /// entry, or `"<inline>"` for inline keys). Inline API keys are
    /// redacted -- the secret never appears in this output. With
    /// `--json`, the same data is emitted as a JSON object suitable
    /// for scripting.
    ///
    /// Use this to confirm config-file location, the resolved
    /// default server, and which credential channel each server
    /// uses.
    ///
    /// `--fields` and `--exclude-fields` select top-level JSON keys
    /// only: `config_file`, `default_server` and `servers`. The map
    /// of servers is kept or dropped whole; a key inside a server,
    /// such as `url`, cannot be selected.
    ///
    /// Examples:
    ///
    ///   bzr config show
    ///   bzr config show --json | jq -r '.data.servers[] | .url'
    ///   bzr config show --json --fields config_file,default_server
    ///
    /// See bzr-config-set-server(1) to add or modify entries.
    #[command(verbatim_doc_comment)]
    Show {
        #[command(flatten)]
        projection: crate::cli::ProjectionArgs,
    },

    /// Store an API key for a server in the OS keychain.
    ///
    /// Choose --api-key-env or --api-key-stdin for an explicit source.
    /// Without a source, hidden prompting requires a terminal and interaction
    /// enabled. Explicit stdin is unmasked and reads until EOF. Stores
    /// the key in the platform's native credential store (Keychain
    /// on macOS, Secret Service / GNOME Keyring on Linux, Windows
    /// Credential Manager on Windows) under the service name `bzr`
    /// and account `<server-name>`, both of which can be overridden
    /// with `--service` and `--account`.
    ///
    /// After this completes, the server's stored `api_key` /
    /// `api_key_env` field is replaced with a keyring marker, and
    /// the secret is read from the keychain on each invocation.
    ///
    /// Examples:
    ///
    ///   bzr config set-keyring prod
    ///   bzr config set-keyring shared --service bzr-team --account ci
    ///
    /// Exit codes: 0 on success, 7 for a missing or invalid explicit input source
    /// when keyring support is enabled, 12 when keyring support is disabled or on access errors
    /// (locked keychain, daemon not running, permission denied).
    ///
    /// See bzr-config-unset-keyring(1) to remove a stored key,
    /// bzr-config-migrate-to-keyring(1) to move an existing inline
    /// or env key into the keychain, and the project README's
    /// "Credential storage" section for platform setup notes.
    #[command(verbatim_doc_comment)]
    SetKeyring {
        /// Server alias name (must already exist).
        name: String,
        /// Override the keyring service name (defaults to `bzr`).
        ///
        /// The service name groups related credentials in the OS
        /// keychain. Override when sharing credentials across
        /// multiple bzr installs or when the default `bzr`
        /// collides with another tool's entries.
        #[arg(long)]
        service: Option<String>,
        /// Override the keyring account name (defaults to the server name).
        ///
        /// The account name identifies an individual credential
        /// within the service. Override when storing multiple
        /// keys for the same server (e.g. personal vs. CI).
        #[arg(long)]
        account: Option<String>,
        /// Import the API key from this environment variable.
        #[arg(long, value_name = "ENV", conflicts_with = "api_key_stdin")]
        api_key_env: Option<String>,
        /// Import the API key explicitly from unmasked stdin until EOF.
        #[arg(long)]
        api_key_stdin: bool,
    },
    /// Clear a server's keyring credential reference.
    ///
    /// Clears the server's keyring credential reference. Deletes the entry
    /// only when no surviving profile in this config references its effective
    /// service/account. Shared entries and other configured credential sources
    /// are preserved. If no API key source remains, configure `--api-key-env`,
    /// `--api-key`, or `set-keyring` before writes; public reads can still work.
    ///
    /// Examples:
    ///
    ///   bzr config unset-keyring prod
    ///
    /// Exit codes: 0 on success, 12 on keyring access errors.
    ///
    /// See bzr-config-set-keyring(1) for the inverse operation.
    #[command(verbatim_doc_comment)]
    UnsetKeyring {
        /// Server alias name
        name: String,
    },

    /// Copy an existing inline or env-var API key into the OS keychain.
    ///
    /// Reads the server's currently configured key (whether stored
    /// inline as `api_key` or read from the env var named by
    /// `api_key_env`) and stores it in the OS keychain. `--yes` is
    /// required to confirm the non-interactive migration. Inline
    /// sources are rewritten to use the keychain; env-var sources
    /// leave `config.toml` unchanged so shared env vars are not
    /// removed implicitly. `--service` and `--account` override the
    /// default keychain naming
    /// (`bzr` / `<server-name>`).
    ///
    /// If the env-var path is in use and the variable is unset at
    /// migration time, the command fails with exit code 7 (input
    /// validation).
    ///
    /// Examples:
    ///
    ///   bzr config migrate-to-keyring prod --yes
    ///   bzr config migrate-to-keyring staging --service bzr --yes
    ///
    /// See bzr-config-set-keyring(1) for storing a fresh key
    /// (without reading from the existing config) and
    /// bzr-config-unset-keyring(1) for the inverse direction.
    #[command(verbatim_doc_comment)]
    MigrateToKeyring {
        /// Server alias name.
        name: String,
        /// Override the keyring service name (defaults to `bzr`).
        #[arg(long)]
        service: Option<String>,
        /// Override the keyring account name (defaults to the server name).
        #[arg(long)]
        account: Option<String>,
    },

    /// Remove a named server from the local config.
    ///
    /// Deletes the `[servers.<name>]` block. A keychain entry is removed
    /// only when no surviving profile in the committed removal snapshot
    /// references the same effective service and account. A missing
    /// keychain entry is not an error. The server must exist.
    ///
    /// Removing the current default server is refused while other
    /// servers remain: set a new default first with
    /// `bzr config set-default <other>`. Removing the only configured
    /// server is allowed and leaves the config with no default.
    ///
    /// Examples:
    ///
    ///   bzr config remove-server staging
    ///   bzr --json config remove-server throwaway
    ///
    /// See bzr-config-set-default(1) to reassign the default before
    /// removing it and bzr-config-rename-server(1) to rename instead.
    #[command(verbatim_doc_comment)]
    RemoveServer {
        /// Server alias name (must exist).
        name: String,
    },

    /// Rename a server alias, preserving its credentials.
    ///
    /// Moves the `[servers.<old>]` block to `[servers.<new>]` with every
    /// field intact. If the server's API key lives in the OS keychain
    /// under the default account (the server name), the stored secret is
    /// copied only if the destination is absent and unreferenced in this config;
    /// an occupied or unreadable destination is refused. The old entry is
    /// deleted after config commits only when no surviving profile references it.
    /// Explicit accounts keep their coordinates. A config write error retains
    /// the source and can leave a copy; inspect config before retry/cleanup. If
    /// `default_server` pointed at `<old>`, it is updated to `<new>`.
    ///
    /// `<old>` must exist and `<new>` must not already exist.
    ///
    /// Examples:
    ///
    ///   bzr config rename-server stage staging
    ///   bzr --json config rename-server old-name new-name
    ///
    /// See bzr-config-remove-server(1) to delete a server instead.
    #[command(verbatim_doc_comment)]
    RenameServer {
        /// Current server alias (must exist).
        old: String,
        /// New server alias (must not already exist).
        new: String,
    },
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
