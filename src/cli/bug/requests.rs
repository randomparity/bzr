use clap::{Args, ValueEnum};

#[derive(Args)]
pub(crate) struct RequestsArgs {
    /// Full login to match. Defaults to the authenticated user.
    #[arg(long, value_name = "LOGIN")]
    pub user: Option<String>,

    /// Requests addressed to the user, made by the user, or both.
    #[arg(long, value_enum, default_value = "incoming")]
    pub direction: Direction,
}

#[derive(Clone, Copy, ValueEnum, PartialEq, Eq)]
pub(crate) enum Direction {
    Incoming,
    Outgoing,
    Both,
}
