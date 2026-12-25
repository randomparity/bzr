#![expect(clippy::unwrap_used, clippy::panic)]

use super::{DeleteArgs, QueryAction, RunArgs, SaveArgs, ShowArgs, UpdateArgs};
use crate::cli::{Cli, Commands};
use clap::error::ErrorKind;
use clap::{CommandFactory as _, Parser as _};

fn query_action(args: &[&str]) -> QueryAction {
    match Cli::try_parse_from(args).unwrap().command {
        Commands::Query { action } => action,
        _ => panic!("expected Commands::Query"),
    }
}

/// Parse arguments expected to fail and return the clap error kind, so
/// negative tests pin *why* parsing was rejected rather than accepting any
/// failure (which would mask argv drift in the test itself).
fn parse_error_kind(args: &[&str]) -> ErrorKind {
    Cli::try_parse_from(args).err().unwrap().kind()
}

#[test]
fn query_run_help_describes_qa_contact_complement_and_zero_limit_window() {
    let mut command = Cli::command();
    let run = command
        .find_subcommand_mut("query")
        .unwrap()
        .find_subcommand_mut("run")
        .unwrap();
    let help = run.render_long_help().to_string();

    assert!(help.contains("QA Contact login substring"), "{help}");
    assert!(help.contains("! alone is invalid"), "{help}");
    assert!(help.contains("--limit 0"), "{help}");
    assert!(help.contains("nonzero offset"), "{help}");
}

#[test]
fn parse_query_save_filter_kind_maps_filters() {
    match query_action(&[
        "bzr",
        "query",
        "save",
        "fx",
        "--product",
        "Firefox",
        "--status",
        "NEW",
        "--assignee",
        "me@example.com",
    ]) {
        QueryAction::Save(SaveArgs {
            name,
            from_url,
            search,
            filters,
            actor_filters,
            ..
        }) => {
            assert_eq!(name, "fx");
            assert!(from_url.is_none());
            assert!(search.is_none());
            assert_eq!(filters.product, vec!["Firefox"]);
            assert_eq!(filters.status, vec!["NEW"]);
            assert_eq!(actor_filters.assignee, vec!["me@example.com"]);
        }
        _ => panic!("expected Save"),
    }
}

#[test]
fn parse_query_save_repeats_filter_flag() {
    match query_action(&[
        "bzr",
        "query",
        "save",
        "fx",
        "--product",
        "Firefox",
        "--product",
        "Core",
    ]) {
        QueryAction::Save(SaveArgs { filters, .. }) => {
            assert_eq!(filters.product, vec!["Firefox", "Core"]);
        }
        _ => panic!("expected Save"),
    }
}

#[test]
fn parse_query_save_search_kind() {
    match query_action(&[
        "bzr",
        "query",
        "save",
        "crashes",
        "--search",
        "crash in tab",
    ]) {
        QueryAction::Save(SaveArgs {
            search, from_url, ..
        }) => {
            assert_eq!(search.as_deref(), Some("crash in tab"));
            assert!(from_url.is_none());
        }
        _ => panic!("expected Save"),
    }
}

#[test]
fn parse_query_save_from_url_kind_with_stored_overrides() {
    match query_action(&[
        "bzr",
        "query",
        "save",
        "my",
        "--from-url",
        "https://bz/buglist.cgi?product=Firefox",
        "--limit",
        "50",
        "--fields",
        "id,summary",
    ]) {
        QueryAction::Save(SaveArgs {
            from_url,
            limit,
            fields,
            ..
        }) => {
            assert_eq!(
                from_url.as_deref(),
                Some("https://bz/buglist.cgi?product=Firefox")
            );
            assert_eq!(limit, Some(50));
            assert_eq!(fields.as_deref(), Some("id,summary"));
        }
        _ => panic!("expected Save"),
    }
}

#[test]
fn parse_query_save_requires_name() {
    assert_eq!(
        parse_error_kind(&["bzr", "query", "save"]),
        ErrorKind::MissingRequiredArgument
    );
}

#[test]
fn parse_query_save_rejects_search_with_filter_flag() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "query",
            "save",
            "x",
            "--search",
            "foo",
            "--product",
            "Firefox",
        ]),
        ErrorKind::ArgumentConflict
    );
}

#[test]
fn parse_query_save_rejects_from_url_with_search() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "query",
            "save",
            "x",
            "--from-url",
            "https://bz",
            "--search",
            "foo",
        ]),
        ErrorKind::ArgumentConflict
    );
}

#[test]
fn parse_query_save_rejects_from_url_with_filter_flag() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "query",
            "save",
            "x",
            "--from-url",
            "https://bz",
            "--product",
            "Firefox",
        ]),
        ErrorKind::ArgumentConflict
    );
}

#[test]
fn parse_query_list() {
    assert!(matches!(
        query_action(&["bzr", "query", "list"]),
        QueryAction::List { .. }
    ));
}

#[test]
fn parse_query_show_binds_name() {
    match query_action(&["bzr", "query", "show", "fx"]) {
        QueryAction::Show(ShowArgs { name, .. }) => assert_eq!(name, "fx"),
        _ => panic!("expected Show"),
    }
}

#[test]
fn parse_query_delete_binds_name() {
    match query_action(&["bzr", "query", "delete", "fx"]) {
        QueryAction::Delete(DeleteArgs { name }) => assert_eq!(name, "fx"),
        _ => panic!("expected Delete"),
    }
}

#[test]
fn parse_query_update_merges_filter_and_clear() {
    match query_action(&[
        "bzr", "query", "update", "fx", "--status", "ASSIGNED", "--limit", "100", "--clear",
        "severity",
    ]) {
        QueryAction::Update(UpdateArgs {
            name,
            filters,
            limit,
            clear,
            ..
        }) => {
            assert_eq!(name, "fx");
            assert_eq!(filters.status, vec!["ASSIGNED"]);
            assert_eq!(limit, Some(100));
            assert_eq!(clear, vec!["severity"]);
        }
        _ => panic!("expected Update"),
    }
}

#[test]
fn parse_query_update_replaces_search() {
    match query_action(&["bzr", "query", "update", "fx", "--search", "new terms"]) {
        QueryAction::Update(UpdateArgs { search, .. }) => {
            assert_eq!(search.as_deref(), Some("new terms"));
        }
        _ => panic!("expected Update"),
    }
}

#[test]
fn parse_query_update_rejects_from_url_with_clear() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "query",
            "update",
            "fx",
            "--from-url",
            "https://bz",
            "--clear",
            "severity",
        ]),
        ErrorKind::ArgumentConflict
    );
}

#[test]
fn parse_query_update_rejects_from_url_with_filter_flag() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "query",
            "update",
            "fx",
            "--from-url",
            "https://bz",
            "--product",
            "Firefox",
        ]),
        ErrorKind::ArgumentConflict
    );
}

#[test]
fn parse_query_run_minimal_defaults() {
    match query_action(&["bzr", "query", "run", "fx"]) {
        QueryAction::Run(RunArgs {
            name,
            limit,
            count,
            field_args:
                crate::cli::FieldArgs {
                    fields,
                    exclude_fields,
                },
            filters,
            page_args,
            ..
        }) => {
            assert_eq!(name, "fx");
            assert!(limit.is_none());
            assert!(!count);
            assert!(fields.is_none());
            assert!(exclude_fields.is_none());
            assert!(filters.url.is_empty());
            assert!(page_args.offset.is_none());
            assert!(!page_args.paginate);
        }
        _ => panic!("expected Run"),
    }
}

#[test]
fn parse_query_run_overrides() {
    match query_action(&[
        "bzr",
        "query",
        "run",
        "fx",
        "--limit",
        "10",
        "--server",
        "staging",
        "--fields",
        "id,status",
    ]) {
        QueryAction::Run(RunArgs {
            limit, field_args, ..
        }) => {
            assert_eq!(limit, Some(10));
            assert_eq!(field_args.fields.as_deref(), Some("id,status"));
        }
        _ => panic!("expected Run"),
    }
}

#[test]
fn parse_query_run_count_flag() {
    match query_action(&["bzr", "query", "run", "fx", "--count"]) {
        QueryAction::Run(RunArgs { count, .. }) => assert!(count),
        _ => panic!("expected Run"),
    }
}

#[test]
fn parse_query_run_overrides_filters_and_url() {
    match query_action(&[
        "bzr",
        "query",
        "run",
        "fx",
        "--whiteboard",
        "needs-triage",
        "--url",
        "http://crash",
        "--url",
        "http://hang",
    ]) {
        QueryAction::Run(RunArgs { filters, .. }) => {
            assert_eq!(filters.whiteboard, vec!["needs-triage"]);
            assert_eq!(filters.url, vec!["http://crash", "http://hang"]);
        }
        _ => panic!("expected Run"),
    }
}

#[test]
fn parse_query_run_date_overrides() {
    match query_action(&[
        "bzr",
        "query",
        "run",
        "fx",
        "--created-since",
        "2026-01-01",
        "--changed-since",
        "2026-05-01",
    ]) {
        QueryAction::Run(RunArgs {
            created_since,
            changed_since,
            ..
        }) => {
            assert_eq!(created_since.as_deref(), Some("2026-01-01"));
            assert_eq!(changed_since.as_deref(), Some("2026-05-01"));
        }
        _ => panic!("expected Run"),
    }
}

#[test]
fn parse_query_run_rejects_offset_with_paginate() {
    assert_eq!(
        parse_error_kind(&["bzr", "query", "run", "fx", "--offset", "10", "--paginate"]),
        ErrorKind::ArgumentConflict
    );
}

#[test]
fn parse_query_run_accepts_repeated_shared_filters() {
    for flag in [
        "--product",
        "--component",
        "--status",
        "--priority",
        "--severity",
        "--whiteboard",
        "--target-milestone",
        "--version",
        "--op-sys",
        "--platform",
        "--resolution",
        "--qa-contact",
        "--url",
        "--tag",
        "--assignee",
        "--creator",
    ] {
        let parsed = Cli::try_parse_from([
            "bzr",
            "query",
            "run",
            "saved",
            flag,
            "first",
            flag,
            "second",
            "--fields",
            "id,summary",
            "--exclude-fields",
            "priority",
        ]);
        assert!(
            parsed.is_ok(),
            "query run must accept {flag}: {:?}",
            parsed.err()
        );
    }
}
