#![expect(clippy::unwrap_used)]

use super::{retain_bug_id, validate_permissive, PermissiveReads};
use crate::error::BzrError;
use crate::validation::fields::FieldProjection;

fn api(code: i64) -> BzrError {
    BzrError::Api {
        code,
        message: "denied\u{1b}[2J".into(),
    }
}

fn not_found() -> BzrError {
    BzrError::NotFound {
        resource: "bug",
        id: "7".into(),
    }
}

#[test]
fn multi_bug_permissive_needs_more_than_one_id() {
    assert_eq!(validate_permissive(&[7], true).unwrap_err().exit_code(), 7);
    assert!(validate_permissive(&[7], false).is_ok());
    assert!(validate_permissive(&[7, 7], true).is_ok());
}

#[test]
fn multi_bug_skips_only_per_bug_errors() {
    let mut reads = PermissiveReads::new(true);
    let mut err = Vec::new();
    for error in [not_found(), api(100), api(101), api(102)] {
        assert_eq!(reads.accept::<()>(7, Err(error), &mut err).unwrap(), None);
    }
    assert_eq!(reads.accept(8, Ok("read"), &mut err).unwrap(), Some("read"));
    for error in [
        api(410),
        BzrError::Auth("expired".into()),
        BzrError::DataIntegrity("wrong bug".into()),
        BzrError::HttpStatus {
            status: 500,
            body: String::new(),
        },
    ] {
        assert!(reads.accept::<()>(9, Err(error), &mut err).is_err());
    }
    reads.report(8, &mut err);

    let text = String::from_utf8(err).unwrap();
    assert_eq!(text.lines().filter(|l| l.starts_with("bug 7: ")).count(), 4);
    assert!(!text.contains("bug 9"), "aborts are not skips: {text}");
    assert!(
        !text.contains('\u{1b}'),
        "control characters escaped: {text}"
    );
    assert!(text.ends_with("4 of 8 bugs could not be read\n"), "{text}");
}

#[test]
fn multi_bug_without_permissive_returns_the_first_error() {
    let mut reads = PermissiveReads::new(false);
    let mut err = Vec::new();
    assert!(reads.accept::<()>(7, Err(not_found()), &mut err).is_err());
    reads.report(1, &mut err);
    assert!(err.is_empty());
}

#[test]
fn retain_bug_id_is_multi_only() {
    let known = ["id", "bug_id"];
    for (include, exclude, ids, dropped) in [
        (Some("id"), None, &[7, 8][..], false),
        (None, Some("bug_id"), &[7, 8][..], false),
        (Some("id"), None, &[7][..], true),
    ] {
        let mut projection = FieldProjection::resolve(include, exclude, &known).unwrap();
        let mut err = Vec::new();
        retain_bug_id(&mut projection, ids, "attachment", &mut err);
        assert_eq!(projection.would_drop("bug_id"), dropped);
        let note = "keeping bug_id; it is what attributes each attachment to its bug\n";
        assert_eq!(err, if dropped { &b""[..] } else { note.as_bytes() });
    }

    let mut kept = FieldProjection::resolve(Some("bug_id"), None, &known).unwrap();
    let mut err = Vec::new();
    retain_bug_id(&mut kept, &[7, 8], "attachment", &mut err);
    assert!(err.is_empty(), "nothing to say when the selection keeps it");
}
