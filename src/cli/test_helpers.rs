use super::Cli;
use clap::error::ErrorKind;
use clap::Parser as _;

#[track_caller]
#[expect(
    clippy::panic,
    reason = "identify the unexpected success in a negative parser test"
)]
pub(super) fn parse_error_kind(args: &[&str]) -> ErrorKind {
    let Err(error) = Cli::try_parse_from(args) else {
        panic!("unexpectedly accepted {args:?}");
    };
    error.kind()
}
