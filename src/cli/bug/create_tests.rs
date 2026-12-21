#![expect(clippy::unwrap_used, clippy::panic)]

use super::CreateArgs;
use crate::cli::bug::BugAction;
use crate::cli::{Cli, Commands};
use clap::error::ErrorKind;
use clap::Parser as _;

fn create_args(args: &[&str]) -> CreateArgs {
    match Cli::try_parse_from(args).unwrap().command {
        Commands::Bug {
            action: BugAction::Create(create),
        } => create,
        _ => panic!("expected Commands::Bug {{ action: Create }}"),
    }
}

/// Parse arguments expected to fail and return the clap error kind, so
/// negative tests pin *why* parsing was rejected rather than accepting any
/// failure (which would mask argv drift in the test itself).
fn parse_error_kind(args: &[&str]) -> ErrorKind {
    Cli::try_parse_from(args).err().unwrap().kind()
}

#[test]
fn parse_create_core_fields() {
    let create = create_args(&[
        "bzr",
        "bug",
        "create",
        "--product",
        "Fedora",
        "--component",
        "kernel",
        "--summary",
        "Boot failure",
        "--version",
        "rawhide",
        "--description",
        "hangs at initramfs",
        "--priority",
        "high",
        "--severity",
        "major",
        "--assignee",
        "me@example.com",
        "--op-sys",
        "Linux",
        "--platform",
        "x86_64",
    ]);
    assert_eq!(create.product.as_deref(), Some("Fedora"));
    assert_eq!(create.component.as_deref(), Some("kernel"));
    assert_eq!(create.summary.as_deref(), Some("Boot failure"));
    assert_eq!(create.version.as_deref(), Some("rawhide"));
    assert_eq!(create.description.as_deref(), Some("hangs at initramfs"));
    assert_eq!(create.priority.as_deref(), Some("high"));
    assert_eq!(create.severity.as_deref(), Some("major"));
    assert_eq!(create.assignee.as_deref(), Some("me@example.com"));
    assert_eq!(create.op_sys.as_deref(), Some("Linux"));
    assert_eq!(create.platform.as_deref(), Some("x86_64"));
    assert!(create.template.is_none());
    assert!(create.from_json.is_none());
}

#[test]
fn parse_create_rejects_removed_platform_alias() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "bug",
            "create",
            "--product",
            "P",
            "--component",
            "C",
            "--summary",
            "S",
            "--rep-platform",
            "x86_64",
        ]),
        ErrorKind::UnknownArgument
    );
}

#[test]
fn parse_compound_flags_collect_into_vecs() {
    let create = create_args(&[
        "bzr",
        "bug",
        "create",
        "--product",
        "P",
        "--component",
        "C",
        "--summary",
        "S",
        "--description",
        "d",
        "--with-comment",
        "first note",
        "--with-attachment",
        "trace.log",
        "--attachment-description",
        "boot trace",
        "--with-attachment",
        "dmesg.txt",
    ]);
    assert_eq!(create.with_comment.as_deref(), Some("first note"));
    assert_eq!(
        create.with_attachment,
        vec![
            std::path::PathBuf::from("trace.log"),
            std::path::PathBuf::from("dmesg.txt")
        ]
    );
    assert_eq!(
        create.attachment_description,
        vec!["boot trace".to_string()]
    );
}

#[test]
fn with_comment_conflicts_with_comment_file() {
    let kind = parse_error_kind(&[
        "bzr",
        "bug",
        "create",
        "--product",
        "P",
        "--component",
        "C",
        "--summary",
        "S",
        "--description",
        "d",
        "--with-comment",
        "a",
        "--with-comment-file",
        "f.txt",
    ]);
    assert_eq!(kind, ErrorKind::ArgumentConflict);
}

#[test]
fn compound_flags_conflict_with_from_json() {
    let kind = parse_error_kind(&[
        "bzr",
        "bug",
        "create",
        "--from-json",
        "-",
        "--with-comment",
        "a",
    ]);
    assert_eq!(kind, ErrorKind::ArgumentConflict);
}

#[test]
fn parse_create_blocks_and_depends_on_comma_lists() {
    let create = create_args(&[
        "bzr",
        "bug",
        "create",
        "--product",
        "P",
        "--component",
        "C",
        "--summary",
        "S",
        "--blocks",
        "100,101",
        "--depends-on",
        "200,201",
    ]);
    assert_eq!(create.blocks, vec![100, 101]);
    assert_eq!(create.depends_on, vec![200, 201]);
}

#[test]
fn parse_create_field_args_metadata() {
    let create = create_args(&[
        "bzr",
        "bug",
        "create",
        "--product",
        "P",
        "--component",
        "C",
        "--summary",
        "S",
        "--alias",
        "my-alias",
        "--url",
        "https://example.com",
        "--whiteboard",
        "needs-triage",
        "--target-milestone",
        "9.0",
        "--deadline",
        "2026-12-31",
        "--cc",
        "a@example.com,b@example.com",
        "--keywords",
        "regression,crash",
        "--groups",
        "secure",
        "--flag",
        "review?",
        "--flag",
        "qe+",
    ]);
    let fields = create.create_fields;
    assert_eq!(fields.alias.as_deref(), Some("my-alias"));
    assert_eq!(fields.url.as_deref(), Some("https://example.com"));
    assert_eq!(fields.whiteboard.as_deref(), Some("needs-triage"));
    assert_eq!(fields.target_milestone.as_deref(), Some("9.0"));
    assert_eq!(fields.deadline.as_deref(), Some("2026-12-31"));
    assert_eq!(fields.cc, vec!["a@example.com", "b@example.com"]);
    assert_eq!(fields.keywords, vec!["regression", "crash"]);
    assert_eq!(fields.groups, vec!["secure"]);
    assert_eq!(fields.flag, vec!["review?", "qe+"]);
}

#[test]
fn parse_create_from_json_stdin() {
    let create = create_args(&["bzr", "bug", "create", "--from-json", "-"]);
    assert_eq!(create.from_json.as_deref(), Some("-"));
}

#[test]
fn parse_create_template() {
    let create = create_args(&[
        "bzr",
        "bug",
        "create",
        "--template",
        "security-bug",
        "--summary",
        "XSS in login",
    ]);
    assert_eq!(create.template.as_deref(), Some("security-bug"));
}

#[test]
fn create_rejects_from_json_with_template() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "bug",
            "create",
            "--from-json",
            "-",
            "--template",
            "t",
        ]),
        ErrorKind::ArgumentConflict
    );
}

#[test]
fn create_rejects_description_with_description_file() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "bug",
            "create",
            "--product",
            "P",
            "--component",
            "C",
            "--summary",
            "S",
            "--description",
            "literal",
            "--description-file",
            "/tmp/desc.txt",
        ]),
        ErrorKind::ArgumentConflict
    );
}

#[test]
fn create_rejects_non_numeric_blocks() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "bug",
            "create",
            "--product",
            "P",
            "--component",
            "C",
            "--summary",
            "S",
            "--blocks",
            "not-a-number",
        ]),
        ErrorKind::ValueValidation
    );
}

#[test]
fn parse_create_field_is_repeatable_and_keeps_raw_pairs() {
    let create = create_args(&[
        "bzr",
        "bug",
        "create",
        "--product",
        "Fedora",
        "--component",
        "kernel",
        "--summary",
        "s",
        "--field",
        "cf_release=9.6",
        "--field",
        "whiteboard=needs-triage",
    ]);
    assert_eq!(
        create.create_fields.field,
        vec![
            "cf_release=9.6".to_string(),
            "whiteboard=needs-triage".to_string()
        ],
        "clap must not split, reorder, or deduplicate the pairs"
    );
    assert!(create.create_fields.field_json.is_none());
}

/// The value is not comma-split: a custom field may legitimately hold commas,
/// and `--field-json` is the typed alternative.
#[test]
fn parse_create_field_value_is_not_comma_split() {
    let create = create_args(&[
        "bzr",
        "bug",
        "create",
        "--product",
        "P",
        "--component",
        "C",
        "--summary",
        "s",
        "--field",
        "cf_list=a,b",
    ]);
    assert_eq!(create.create_fields.field, vec!["cf_list=a,b".to_string()]);
}

#[test]
fn parse_create_field_json_takes_a_path() {
    let create = create_args(&[
        "bzr",
        "bug",
        "create",
        "--product",
        "P",
        "--component",
        "C",
        "--summary",
        "s",
        "--field-json",
        "-",
    ]);
    assert_eq!(create.create_fields.field_json.as_deref(), Some("-"));
}

#[test]
fn parse_create_field_requires_a_value() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "bug",
            "create",
            "--product",
            "P",
            "--component",
            "C",
            "--summary",
            "s",
            "--field",
        ]),
        ErrorKind::InvalidValue
    );
}

#[test]
fn cli_alias_constraints_attachment_description() {
    let base = [
        "bzr",
        "bug",
        "create",
        "--summary",
        "S",
        "--description",
        "D",
    ];
    let mut args = base.to_vec();
    args.extend(["--attachment-description", "note"]);
    assert_eq!(parse_error_kind(&args), ErrorKind::MissingRequiredArgument);
    args.extend([
        "--with-attachment",
        "fixture.txt",
        "--attachment-description",
        "extra",
    ]);
    assert!(
        Cli::try_parse_from(&args).is_ok(),
        "excess count belongs to runtime validation"
    );
    let mut args = base.to_vec();
    args.extend(["--with-attachment", "fixture.txt"]);
    assert!(Cli::try_parse_from(&args).is_ok());
}

#[test]
fn body_inputs_private_comment_requires_source() {
    assert_eq!(
        parse_error_kind(&["bzr", "bug", "create", "--with-comment-private"]),
        ErrorKind::MissingRequiredArgument
    );
    for source in ["--with-comment", "--with-comment-file"] {
        create_args(&[
            "bzr",
            "bug",
            "create",
            source,
            "-",
            "--with-comment-private",
        ]);
    }
}
