#![expect(clippy::unwrap_used, clippy::panic)]

use super::HistoryArgs;
use crate::cli::bug::BugAction;
use crate::cli::{Cli, Commands};
use clap::error::ErrorKind;
use clap::Parser as _;

fn history_args(args: &[&str]) -> HistoryArgs {
    match Cli::try_parse_from(args).unwrap().command {
        Commands::Bug {
            action: BugAction::History(history),
        } => history,
        _ => panic!("expected Commands::Bug {{ action: History }}"),
    }
}

/// Parse arguments expected to fail and return the clap error kind, so
/// negative tests pin *why* parsing was rejected rather than accepting any
/// failure (which would mask argv drift in the test itself).
fn parse_error_kind(args: &[&str]) -> ErrorKind {
    Cli::try_parse_from(args).err().unwrap().kind()
}

#[test]
fn parse_history_id_only() {
    let history = history_args(&["bzr", "bug", "history", "12345"]);
    assert_eq!(history.ids, [12345]);
    assert!(history.since.is_none());
    assert!(history.field.is_empty());
    assert!(!history.permissive);
}

#[test]
fn parse_history_several_ids_and_fields() {
    let history = history_args(&[
        "bzr",
        "bug",
        "history",
        "9",
        "7",
        "9",
        "--field",
        "status",
        "--field",
        "cf_release",
        "--permissive",
    ]);
    assert_eq!(history.ids, [9, 7, 9]);
    assert_eq!(history.field, ["status", "cf_release"]);
    assert!(history.permissive);
}

#[test]
fn parse_history_with_since() {
    let history = history_args(&[
        "bzr",
        "bug",
        "history",
        "12345",
        "--since",
        "2026-04-15T00:00:00Z",
    ]);
    assert_eq!(history.ids, [12345]);
    assert_eq!(history.since.as_deref(), Some("2026-04-15T00:00:00Z"));
}

#[test]
fn history_requires_id() {
    assert_eq!(
        parse_error_kind(&["bzr", "bug", "history"]),
        ErrorKind::MissingRequiredArgument
    );
}

#[test]
fn history_rejects_non_numeric_id() {
    assert_eq!(
        parse_error_kind(&["bzr", "bug", "history", "not-a-number"]),
        ErrorKind::ValueValidation
    );
}

#[test]
fn history_field_and_fields_are_separate() {
    let history = history_args(&[
        "bzr",
        "bug",
        "history",
        "7",
        "--field",
        "status",
        "--fields",
        "when,new_value",
        "--exclude-fields",
        "when",
    ]);
    assert_eq!(history.field, ["status"]);
    assert_eq!(history.projection.fields.as_deref(), Some("when,new_value"));
    assert_eq!(history.projection.exclude_fields.as_deref(), Some("when"));

    let help = Cli::try_parse_from(["bzr", "bug", "history", "--help"])
        .err()
        .unwrap()
        .to_string();
    assert!(
        help.contains("`--field` chooses changes; `--fields` chooses JSON keys"),
        "{help}"
    );
}
