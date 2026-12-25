#![expect(clippy::unwrap_used, clippy::panic)]

use super::ServerAction;
use crate::cli::{Cli, Commands};
use clap::error::ErrorKind;
use clap::Parser as _;

fn server_action(args: &[&str]) -> ServerAction {
    match Cli::try_parse_from(args).unwrap().command {
        Commands::Server { action } => action,
        _ => panic!("expected Commands::Server"),
    }
}

/// Parse arguments expected to fail and return the clap error kind, so
/// negative tests pin *why* parsing was rejected rather than accepting any
/// failure (which would mask argv drift in the test itself).
fn parse_error_kind(args: &[&str]) -> ErrorKind {
    Cli::try_parse_from(args).err().unwrap().kind()
}

#[test]
fn parse_server_info() {
    assert!(matches!(
        server_action(&["bzr", "server", "info"]),
        ServerAction::Info { .. }
    ));
}

#[test]
fn parse_server_capabilities() {
    assert!(matches!(
        server_action(&["bzr", "server", "capabilities"]),
        ServerAction::Capabilities { .. }
    ));
}

#[test]
fn parse_server_capabilities_rejects_positional() {
    assert_eq!(
        parse_error_kind(&["bzr", "server", "capabilities", "extra"]),
        ErrorKind::UnknownArgument
    );
}

#[test]
fn parse_server_info_rejects_positional() {
    assert_eq!(
        parse_error_kind(&["bzr", "server", "info", "extra"]),
        ErrorKind::UnknownArgument
    );
}

#[test]
fn parse_server_requires_action() {
    assert_eq!(
        parse_error_kind(&["bzr", "server"]),
        ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    );
}

#[test]
fn parse_server_rejects_unknown_action() {
    assert_eq!(
        parse_error_kind(&["bzr", "server", "status"]),
        ErrorKind::InvalidSubcommand
    );
}

#[test]
fn parse_server_field_selection() {
    for verb in ["info", "capabilities"] {
        let args = [
            "bzr",
            "server",
            verb,
            "--fields",
            "version",
            "--exclude-fields",
            "extensions",
        ];
        let (ServerAction::Info { projection } | ServerAction::Capabilities { projection }) =
            server_action(&args);
        assert_eq!(projection.fields.as_deref(), Some("version"));
        assert_eq!(projection.exclude_fields.as_deref(), Some("extensions"));
    }
}
