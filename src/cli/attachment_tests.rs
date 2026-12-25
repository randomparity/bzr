#![expect(clippy::unwrap_used, clippy::panic)]

use super::{AttachmentAction, UpdateArgs, UploadArgs};
use crate::cli::{Cli, Commands};
use clap::error::ErrorKind;
use clap::Parser as _;

fn attachment_action(args: &[&str]) -> AttachmentAction {
    match Cli::try_parse_from(args).unwrap().command {
        Commands::Attachment { action } => action,
        _ => panic!("expected Commands::Attachment"),
    }
}

/// Parse arguments expected to fail and return the clap error kind, so
/// negative tests pin *why* parsing was rejected rather than accepting any
/// failure (which would mask argv drift in the test itself).
fn parse_error_kind(args: &[&str]) -> ErrorKind {
    Cli::try_parse_from(args).err().unwrap().kind()
}

#[test]
fn parse_attachment_list_binds_bug_ids_in_order() {
    let one: &[&str] = &["bzr", "attachment", "list", "12345"];
    let several: &[&str] = &["bzr", "attachment", "list", "9", "7", "9", "--permissive"];
    for (args, ids, flag) in [(one, &[12345][..], false), (several, &[9, 7, 9][..], true)] {
        match attachment_action(args) {
            AttachmentAction::List {
                bug_ids,
                permissive,
                ..
            } => {
                assert_eq!(bug_ids, ids);
                assert_eq!(permissive, flag);
            }
            _ => panic!("expected List"),
        }
    }
    assert_eq!(
        parse_error_kind(&["bzr", "attachment", "list"]),
        ErrorKind::MissingRequiredArgument
    );
}

#[test]
fn parse_attachment_list_rejects_non_numeric_bug_id() {
    assert_eq!(
        parse_error_kind(&["bzr", "attachment", "list", "abc"]),
        ErrorKind::ValueValidation
    );
}

#[test]
fn parse_attachment_view_binds_attachment_id() {
    match attachment_action(&["bzr", "attachment", "view", "9876"]) {
        AttachmentAction::View { attachment_id, .. } => assert_eq!(attachment_id, 9876),
        _ => panic!("expected View"),
    }
}

#[test]
fn parse_attachment_download_single_id_defaults_out_dir() {
    match attachment_action(&["bzr", "attachment", "download", "9876"]) {
        AttachmentAction::Download {
            ids,
            bug_ids,
            out,
            out_dir,
            ignore_obsolete,
        } => {
            assert_eq!(ids, vec![9876]);
            assert!(bug_ids.is_empty());
            assert!(out.is_none());
            assert_eq!(out_dir, "./attachments");
            assert!(!ignore_obsolete);
        }
        _ => panic!("expected Download"),
    }
}

#[test]
fn parse_attachment_download_out_to_stdout() {
    match attachment_action(&["bzr", "attachment", "download", "9876", "--out", "-"]) {
        AttachmentAction::Download { ids, out, .. } => {
            assert_eq!(ids, vec![9876]);
            assert_eq!(out.as_deref(), Some("-"));
        }
        _ => panic!("expected Download"),
    }
}

#[test]
fn parse_attachment_download_explicit_out_dir() {
    match attachment_action(&[
        "bzr",
        "attachment",
        "download",
        "9876",
        "9877",
        "--out-dir",
        "/tmp/patches",
    ]) {
        AttachmentAction::Download { ids, out_dir, .. } => {
            assert_eq!(ids, vec![9876, 9877]);
            assert_eq!(out_dir, "/tmp/patches");
        }
        _ => panic!("expected Download"),
    }
}

#[test]
fn parse_attachment_download_bug_flag_is_repeatable() {
    match attachment_action(&[
        "bzr",
        "attachment",
        "download",
        "--bug",
        "12345",
        "--bug",
        "67890",
    ]) {
        AttachmentAction::Download { ids, bug_ids, .. } => {
            assert!(ids.is_empty());
            assert_eq!(bug_ids, vec![12345, 67890]);
        }
        _ => panic!("expected Download"),
    }
}

#[test]
fn parse_attachment_download_mixes_bug_and_positional_ids() {
    match attachment_action(&["bzr", "attachment", "download", "--bug", "12345", "9876"]) {
        AttachmentAction::Download { ids, bug_ids, .. } => {
            assert_eq!(ids, vec![9876]);
            assert_eq!(bug_ids, vec![12345]);
        }
        _ => panic!("expected Download"),
    }
}

#[test]
fn download_parses_ignore_obsolete() {
    match attachment_action(&[
        "bzr",
        "attachment",
        "download",
        "--bug",
        "12345",
        "--ignore-obsolete",
    ]) {
        AttachmentAction::Download {
            bug_ids,
            ignore_obsolete,
            ..
        } => {
            assert_eq!(bug_ids, vec![12345]);
            assert!(ignore_obsolete);
        }
        _ => panic!("expected Download"),
    }
}

#[test]
fn parse_attachment_download_rejects_out_with_out_dir() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "attachment",
            "download",
            "9876",
            "--out",
            "f.diff",
            "--out-dir",
            "/tmp",
        ]),
        ErrorKind::ArgumentConflict
    );
}

#[test]
fn parse_attachment_download_rejects_out_with_bug() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "attachment",
            "download",
            "--bug",
            "12345",
            "--out",
            "f.diff",
        ]),
        ErrorKind::ArgumentConflict
    );
}

#[test]
fn parse_attachment_upload_binds_positionals_with_default_flags() {
    match attachment_action(&["bzr", "attachment", "upload", "12345", "patch.diff"]) {
        AttachmentAction::Upload(UploadArgs {
            bug_ids,
            file,
            private,
            no_private,
            patch,
            no_patch,
            comment_private,
            ..
        }) => {
            assert_eq!(bug_ids, vec![12345]);
            assert_eq!(file, "patch.diff");
            assert!(!private);
            assert!(!no_private);
            assert!(!patch);
            assert!(!no_patch);
            assert!(!comment_private);
        }
        _ => panic!("expected Upload"),
    }
}

#[test]
fn upload_parses_single_bug_id() {
    match attachment_action(&["bzr", "attachment", "upload", "1", "f.txt"]) {
        AttachmentAction::Upload(UploadArgs { bug_ids, file, .. }) => {
            assert_eq!(bug_ids, vec![1]);
            assert_eq!(file, "f.txt");
        }
        _ => panic!("expected Upload"),
    }
}

#[test]
fn upload_parses_multiple_bug_ids() {
    match attachment_action(&["bzr", "attachment", "upload", "1", "2", "f.txt"]) {
        AttachmentAction::Upload(UploadArgs { bug_ids, file, .. }) => {
            assert_eq!(bug_ids, vec![1, 2]);
            assert_eq!(file, "f.txt");
        }
        _ => panic!("expected Upload"),
    }
}

#[test]
fn upload_without_file_is_a_usage_error() {
    assert_eq!(
        parse_error_kind(&["bzr", "attachment", "upload", "12345"]),
        ErrorKind::MissingRequiredArgument
    );
}

#[test]
fn upload_all_numeric_args_take_the_last_as_the_file() {
    // Ambiguity, not endorsement: an omitted file silently drops the last bug
    // target rather than failing. Recorded per ADR 0063's second consequence.
    match attachment_action(&["bzr", "attachment", "upload", "1", "2"]) {
        AttachmentAction::Upload(UploadArgs { bug_ids, file, .. }) => {
            assert_eq!(bug_ids, vec![1]);
            assert_eq!(file, "2");
        }
        _ => panic!("expected Upload"),
    }
}

#[test]
fn upload_rejects_an_option_between_bug_ids_and_file() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "attachment",
            "upload",
            "1",
            "--summary",
            "s",
            "f.txt",
        ]),
        ErrorKind::UnknownArgument
    );
    assert!(Cli::try_parse_from([
        "bzr",
        "attachment",
        "upload",
        "1",
        "f.txt",
        "--summary",
        "s",
    ])
    .is_ok());
    assert!(Cli::try_parse_from([
        "bzr",
        "attachment",
        "upload",
        "--summary",
        "s",
        "1",
        "f.txt",
    ])
    .is_ok());
}

#[test]
fn upload_rejects_a_non_numeric_bug_id() {
    assert_eq!(
        parse_error_kind(&["bzr", "attachment", "upload", "1", "x", "f.txt"]),
        ErrorKind::ValueValidation
    );
}

#[test]
fn parse_attachment_upload_no_private_overrides_private() {
    // overrides_with means the later flag wins and resets the other.
    match attachment_action(&[
        "bzr",
        "attachment",
        "upload",
        "12345",
        "patch.diff",
        "--private",
        "--no-private",
    ]) {
        AttachmentAction::Upload(UploadArgs {
            private,
            no_private,
            ..
        }) => {
            assert!(!private);
            assert!(no_private);
        }
        _ => panic!("expected Upload"),
    }
}

#[test]
fn parse_attachment_upload_patch_then_no_patch_last_wins() {
    match attachment_action(&[
        "bzr",
        "attachment",
        "upload",
        "12345",
        "patch.diff",
        "--no-patch",
        "--patch",
    ]) {
        AttachmentAction::Upload(UploadArgs {
            patch, no_patch, ..
        }) => {
            assert!(patch);
            assert!(!no_patch);
        }
        _ => panic!("expected Upload"),
    }
}

#[test]
fn parse_attachment_upload_collects_metadata_and_repeated_flag() {
    match attachment_action(&[
        "bzr",
        "attachment",
        "upload",
        "12345",
        "trace.log",
        "--summary",
        "Stack trace",
        "--content-type",
        "text/plain",
        "--flag",
        "review?",
        "--flag",
        "needinfo?",
    ]) {
        AttachmentAction::Upload(UploadArgs {
            summary,
            content_type,
            flag,
            ..
        }) => {
            assert_eq!(summary.as_deref(), Some("Stack trace"));
            assert_eq!(content_type.as_deref(), Some("text/plain"));
            assert_eq!(flag, vec!["review?", "needinfo?"]);
        }
        _ => panic!("expected Upload"),
    }
}

#[test]
fn parse_attachment_upload_rejects_comment_with_comment_file() {
    assert_eq!(
        parse_error_kind(&[
            "bzr",
            "attachment",
            "upload",
            "12345",
            "fix.patch",
            "--comment",
            "ctx",
            "--comment-file",
            "notes.md",
        ]),
        ErrorKind::ArgumentConflict
    );
}

#[test]
fn parse_attachment_upload_comment_private_with_comment() {
    match attachment_action(&[
        "bzr",
        "attachment",
        "upload",
        "12345",
        "fix.patch",
        "--comment",
        "private context",
        "--comment-private",
    ]) {
        AttachmentAction::Upload(UploadArgs {
            comment,
            comment_private,
            ..
        }) => {
            assert_eq!(comment.as_deref(), Some("private context"));
            assert!(comment_private);
        }
        _ => panic!("expected Upload"),
    }
}

#[test]
fn parse_attachment_update_binds_id_with_unchanged_toggles() {
    match attachment_action(&["bzr", "attachment", "update", "9876", "--summary", "v2"]) {
        AttachmentAction::Update(UpdateArgs {
            id,
            summary,
            obsolete,
            no_obsolete,
            patch,
            no_patch,
            private,
            no_private,
            ..
        }) => {
            assert_eq!(id, Some(9876));
            assert_eq!(summary.as_deref(), Some("v2"));
            assert!(!obsolete);
            assert!(!no_obsolete);
            assert!(!patch);
            assert!(!no_patch);
            assert!(!private);
            assert!(!no_private);
        }
        _ => panic!("expected Update"),
    }
}

#[test]
fn parse_attachment_update_obsolete_and_flag() {
    match attachment_action(&[
        "bzr",
        "attachment",
        "update",
        "9876",
        "--obsolete",
        "--flag",
        "review+",
    ]) {
        AttachmentAction::Update(UpdateArgs {
            obsolete,
            no_obsolete,
            flag,
            ..
        }) => {
            assert!(obsolete);
            assert!(!no_obsolete);
            assert_eq!(flag, vec!["review+"]);
        }
        _ => panic!("expected Update"),
    }
}

#[test]
fn parse_attachment_update_requires_id() {
    assert_eq!(
        parse_error_kind(&["bzr", "attachment", "update"]),
        ErrorKind::MissingRequiredArgument
    );
}

#[test]
fn parse_attachment_update_from_json_relaxes_id() {
    for (argv, expected) in [
        (&["--from-json", "-"][..], None),
        (&["7", "--from-json", "-"], Some(7)),
    ] {
        match attachment_action(&[&["bzr", "attachment", "update"], argv].concat()) {
            AttachmentAction::Update(UpdateArgs { from_json, id, .. }) => {
                assert_eq!(from_json.as_deref(), Some("-"));
                assert_eq!(id, expected);
            }
            _ => panic!("expected Update"),
        }
    }
}

#[test]
fn attachment_view_accepts_projection() {
    let args = [
        "bzr",
        "attachment",
        "view",
        "9876",
        "--fields",
        "id,size",
        "--exclude-fields",
        "id",
    ];
    match attachment_action(&args) {
        AttachmentAction::View { projection, .. } => {
            assert_eq!(projection.fields.as_deref(), Some("id,size"));
            assert_eq!(projection.exclude_fields.as_deref(), Some("id"));
        }
        _ => panic!("expected AttachmentAction::View"),
    }
}
