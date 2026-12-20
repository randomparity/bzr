use clap::Subcommand;

#[derive(Subcommand)]
pub(crate) enum AuthAction {
    /// Log in with a Bugzilla email and password and save the returned token.
    ///
    /// The selected server must be named and must not already use an API-key
    /// credential source. Choose --password-env or --password-stdin to keep
    /// passwords out of argv. Without a source, hidden prompting requires a
    /// terminal and interaction enabled; a missing source otherwise exits 7.
    /// Explicit stdin is unmasked and reads until EOF. Use
    /// `--restrict-login` when the server supports restricted sessions.
    ///
    /// Examples:
    ///
    ///   bzr --server prod auth login --email alice@example.com
    ///   bzr --server prod auth login --email alice@example.com --restrict-login
    Login {
        #[arg(long)]
        email: String,
        #[arg(long, conflicts_with_all = ["password_env", "password_stdin"])]
        password: Option<String>,
        /// Read the password from this environment variable.
        #[arg(long, value_name = "ENV", conflicts_with = "password_stdin")]
        password_env: Option<String>,
        /// Read the password explicitly from unmasked stdin until EOF.
        #[arg(long)]
        password_stdin: bool,
        #[arg(long)]
        restrict_login: bool,
    },
    /// Invalidate the saved login token and remove it from local configuration.
    ///
    /// The remote logout request runs first. A failed request leaves the local
    /// token intact so it can be retried rather than silently losing access.
    ///
    /// Examples:
    ///
    ///   bzr --server prod auth logout
    Logout,
}

#[cfg(test)]
#[path = "auth_tests.rs"]
mod tests;
