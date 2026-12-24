#![expect(clippy::unwrap_used)]

use super::{capabilities, resolve_bool_flag, update_has_changes, validate_action};
use crate::cli::{AttachmentAction, AttachmentUpdateArgs, UploadArgs};

fn upload_args() -> UploadArgs {
    UploadArgs {
        bug_ids: vec![1],
        file: "f.txt".into(),
        summary: None,
        content_type: None,
        private: false,
        no_private: false,
        patch: false,
        no_patch: false,
        comment: None,
        comment_file: None,
        comment_private: false,
        flag: vec![],
    }
}

fn update_args() -> AttachmentUpdateArgs {
    AttachmentUpdateArgs {
        id: 1,
        summary: None,
        file_name: None,
        content_type: None,
        obsolete: false,
        no_obsolete: false,
        patch: false,
        no_patch: false,
        private: false,
        no_private: false,
        flag: vec![],
    }
}

#[test]
fn resolve_bool_flag_yes_wins() {
    assert_eq!(resolve_bool_flag(true, false), Some(true));
}

#[test]
fn resolve_bool_flag_no_resolves_false() {
    assert_eq!(resolve_bool_flag(false, true), Some(false));
}

#[test]
fn resolve_bool_flag_neither_is_none() {
    assert_eq!(resolve_bool_flag(false, false), None);
}

#[test]
fn capabilities_are_anonymous_for_reads() {
    let list = capabilities(&AttachmentAction::List {
        bug_ids: vec![1],
        permissive: false,
        projection: crate::cli::ProjectionArgs::default(),
    });
    assert!(!list.supports_dry_run());
    assert_eq!(list.credential_requirement(), None);

    let view = capabilities(&AttachmentAction::View { attachment_id: 1 });
    assert!(!view.supports_dry_run());
    assert_eq!(view.credential_requirement(), None);

    let download = capabilities(&AttachmentAction::Download {
        ids: vec![1],
        bug_ids: vec![],
        out: None,
        out_dir: "x".into(),
        ignore_obsolete: false,
    });
    assert!(!download.supports_dry_run());
    assert_eq!(download.credential_requirement(), None);
}

#[test]
fn capabilities_require_credentials_for_writes() {
    let upload = capabilities(&AttachmentAction::Upload(upload_args()));
    assert!(!upload.supports_dry_run());
    assert_eq!(upload.credential_requirement(), Some("attachment upload"));

    let update = capabilities(&AttachmentAction::Update(update_args()));
    assert!(!update.supports_dry_run());
    assert_eq!(update.credential_requirement(), Some("attachment update"));
}

// ── update_has_changes (|| vs && mutants) ────────────────────────────────────
//
// Each test sets EXACTLY one field and asserts update_has_changes returns true.
// Replacing any single `||` with `&&` would require all other fields to also be
// set, making these single-field tests fail under the && mutation.

#[test]
fn update_has_changes_summary_alone_is_true() {
    let args = AttachmentUpdateArgs {
        summary: Some("new summary".into()),
        ..update_args()
    };
    assert!(update_has_changes(&args));
}

#[test]
fn update_has_changes_file_name_alone_is_true() {
    let args = AttachmentUpdateArgs {
        file_name: Some("new_name.txt".into()),
        ..update_args()
    };
    assert!(update_has_changes(&args));
}

#[test]
fn update_has_changes_content_type_alone_is_true() {
    let args = AttachmentUpdateArgs {
        content_type: Some("application/octet-stream".into()),
        ..update_args()
    };
    assert!(update_has_changes(&args));
}

#[test]
fn update_has_changes_obsolete_alone_is_true() {
    let args = AttachmentUpdateArgs {
        obsolete: true,
        ..update_args()
    };
    assert!(update_has_changes(&args));
}

#[test]
fn update_has_changes_no_obsolete_alone_is_true() {
    let args = AttachmentUpdateArgs {
        no_obsolete: true,
        ..update_args()
    };
    assert!(update_has_changes(&args));
}

#[test]
fn update_has_changes_patch_alone_is_true() {
    let args = AttachmentUpdateArgs {
        patch: true,
        ..update_args()
    };
    assert!(update_has_changes(&args));
}

#[test]
fn update_has_changes_no_patch_alone_is_true() {
    let args = AttachmentUpdateArgs {
        no_patch: true,
        ..update_args()
    };
    assert!(update_has_changes(&args));
}

#[test]
fn update_has_changes_private_alone_is_true() {
    let args = AttachmentUpdateArgs {
        private: true,
        ..update_args()
    };
    assert!(update_has_changes(&args));
}

#[test]
fn update_has_changes_no_private_alone_is_true() {
    let args = AttachmentUpdateArgs {
        no_private: true,
        ..update_args()
    };
    assert!(update_has_changes(&args));
}

#[test]
fn update_has_changes_flag_alone_is_true() {
    let args = AttachmentUpdateArgs {
        flag: vec!["review+".into()],
        ..update_args()
    };
    assert!(update_has_changes(&args));
}

#[test]
fn update_has_changes_all_none_is_false() {
    // Sanity: a fully empty args struct has no changes.
    assert!(!update_has_changes(&update_args()));
}

// ── validate_action upload --comment-private match arm ───────────────────────
//
// Mutant: delete the match arm that rejects Upload with comment_private=true
// but no comment/comment_file. Without that arm, the validation silently
// passes — the test below must fail under the mutant.

#[test]
fn validate_action_rejects_upload_comment_private_without_body() {
    let args = UploadArgs {
        comment_private: true,
        comment: None,
        comment_file: None,
        ..upload_args()
    };
    let action = AttachmentAction::Upload(args);
    let result = validate_action(&action);
    assert!(
        result.is_err(),
        "--comment-private with no comment body must be rejected"
    );
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("--comment-private"),
        "error should name the flag, got: {msg}"
    );
}

#[test]
fn validate_action_allows_upload_comment_private_with_comment() {
    let args = UploadArgs {
        comment_private: true,
        comment: Some("a body".into()),
        comment_file: None,
        ..upload_args()
    };
    let action = AttachmentAction::Upload(args);
    assert!(
        validate_action(&action).is_ok(),
        "--comment-private + --comment should pass validation"
    );
}

// ── validate_action download --ignore-obsolete without --bug ────────────────
//
// Mutant: delete the match arm that rejects Download with
// ignore_obsolete=true but no --bug targets. Without that arm, validation
// silently passes — the test below must fail under the mutant.

#[test]
fn download_ignore_obsolete_without_bug_is_rejected() {
    let action = AttachmentAction::Download {
        ids: vec![9876],
        bug_ids: vec![],
        out: None,
        out_dir: "./attachments".into(),
        ignore_obsolete: true,
    };
    let result = validate_action(&action);
    assert!(
        result.is_err(),
        "--ignore-obsolete without --bug must be rejected"
    );
    let err = result.unwrap_err();
    assert_eq!(err.exit_code(), 7, "expected InputValidation exit 7");
    assert!(
        err.to_string().contains("--ignore-obsolete"),
        "error should name the flag, got: {err}"
    );
}

// ── validate_action upload duplicate bug IDs ─────────────────────────────────
//
// Mutant: delete the duplicate-bug-ID guard ahead of the match. Without it,
// validation silently passes — the test below must fail under the mutant.

#[test]
fn upload_duplicate_bug_ids_are_rejected() {
    let args = UploadArgs {
        bug_ids: vec![1, 1],
        ..upload_args()
    };
    let action = AttachmentAction::Upload(args);
    let result = validate_action(&action);
    assert!(result.is_err(), "a repeated bug ID must be rejected");
    let err = result.unwrap_err();
    assert_eq!(err.exit_code(), 7, "expected InputValidation exit 7");
    assert!(
        err.to_string().contains('1'),
        "error should name the repeated ID, got: {err}"
    );
}

// ── validate_action upload empty bug-ID list ─────────────────────────────────
//
// Mutant: delete the empty-bug_ids guard ahead of the duplicate check.
// Unreachable through clap (`required = true, num_args = 1..`), but
// `UploadArgs` is constructible in-crate, and `validate_action` is where this
// command puts every other semantic guard.

#[test]
fn upload_empty_bug_ids_are_rejected() {
    let args = UploadArgs {
        bug_ids: vec![],
        ..upload_args()
    };
    let action = AttachmentAction::Upload(args);
    let result = validate_action(&action);
    assert!(result.is_err(), "an empty bug-ID list must be rejected");
    let err = result.unwrap_err();
    assert_eq!(err.exit_code(), 7, "expected InputValidation exit 7");
    assert!(
        err.to_string().contains("bug ID"),
        "error should name the missing bug ID, got: {err}"
    );
}

#[test]
fn validate_action_allows_upload_comment_private_with_comment_file() {
    let args = UploadArgs {
        comment_private: true,
        comment: None,
        comment_file: Some("/tmp/body.txt".into()),
        ..upload_args()
    };
    let action = AttachmentAction::Upload(args);
    assert!(
        validate_action(&action).is_ok(),
        "--comment-private + --comment-file should pass validation"
    );
}
