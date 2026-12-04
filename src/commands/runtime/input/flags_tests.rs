#![expect(clippy::unwrap_used)]

use super::*;

#[test]
fn parse_flag_with_request() {
    let requestee = " alice+tag@example-domain.com ";
    let flags = parse_flags(&[format!("review?({requestee})")]).unwrap();
    assert_eq!(flags.len(), 1);
    assert_eq!(flags[0].name, "review");
    assert_eq!(flags[0].status, FlagStatus::Request);
    assert_eq!(flags[0].requestee.as_deref(), Some(requestee));
}

#[test]
fn parse_flag_rejects_requestees_on_grant_deny_and_clear() {
    for status in ['+', '-', 'X'] {
        let flag = format!("needs-info{status}(alice+tag@example.com)");
        let err = parse_flags(std::slice::from_ref(&flag)).unwrap_err();
        assert_eq!(err.exit_code(), 7);
        assert!(err.to_string().contains(&flag));
        assert!(err.to_string().contains("requestee requires status '?'"));
    }
}

#[test]
fn parse_flag_rejects_blank_requestees() {
    for requestee in ["", " \t", "\u{2003}"] {
        let flag = format!("review?({requestee})");
        let err = parse_flags(&[flag]).unwrap_err();
        assert_eq!(err.exit_code(), 7);
        assert!(err.to_string().contains("requestee cannot be blank"));
    }
}

#[test]
fn parse_flag_grant() {
    let flags = parse_flags(&["review+".into()]).unwrap();
    assert_eq!(flags[0].name, "review");
    assert_eq!(flags[0].status, FlagStatus::Grant);
    assert!(flags[0].requestee.is_none());
}

#[test]
fn parse_hyphenated_flag_grant() {
    let flags = parse_flags(&["needs-info+".into()]).unwrap();
    assert_eq!(flags[0].name, "needs-info");
    assert_eq!(flags[0].status, FlagStatus::Grant);
}

#[test]
fn parse_flag_deny() {
    let flags = parse_flags(&["review-".into()]).unwrap();
    assert_eq!(flags[0].status, FlagStatus::Deny);
}

#[test]
fn parse_hyphenated_flag_deny() {
    let flags = parse_flags(&["needs-info-".into()]).unwrap();
    assert_eq!(flags[0].name, "needs-info");
    assert_eq!(flags[0].status, FlagStatus::Deny);
}

#[test]
fn parse_flag_no_status_char_fails() {
    let err = parse_flags(&["review".into()]).unwrap_err();
    assert!(err.to_string().contains("must contain"));
}

#[test]
fn parse_hyphenated_flag_request() {
    let flags = parse_flags(&["needs-info?(alice@example.com)".into()]).unwrap();
    assert_eq!(flags[0].name, "needs-info");
    assert_eq!(flags[0].status, FlagStatus::Request);
    assert_eq!(flags[0].requestee.as_deref(), Some("alice@example.com"));
}

#[test]
fn parse_flag_empty_name_fails() {
    let err = parse_flags(&["?".into()]).unwrap_err();
    assert!(err.to_string().contains("cannot be empty"));
}

#[test]
fn parse_flag_bad_requestee_fails() {
    let err = parse_flags(&["review?alice".into()]).unwrap_err();
    assert!(err.to_string().contains("parentheses"));
}

#[test]
fn parse_flag_unclosed_paren_fails() {
    let err = parse_flags(&["review?(alice".into()]).unwrap_err();
    assert!(err.to_string().contains("parentheses"));
}

#[test]
fn parse_flag_unopened_paren_fails() {
    let err = parse_flags(&["review?alice)".into()]).unwrap_err();
    assert!(err.to_string().contains("parentheses"));
}

#[test]
fn parse_flag_clear() {
    let flags = parse_flags(&["reviewX".into()]).unwrap();
    assert_eq!(flags[0].name, "review");
    assert_eq!(flags[0].status, FlagStatus::Clear);
    assert!(flags[0].requestee.is_none());
}

#[test]
fn parse_hyphenated_flag_clear() {
    let flags = parse_flags(&["needs-infoX".into()]).unwrap();
    assert_eq!(flags[0].name, "needs-info");
    assert_eq!(flags[0].status, FlagStatus::Clear);
}

#[test]
fn parse_multiple_flags() {
    let flags = parse_flags(&["review+".into(), "approval?".into()]).unwrap();
    assert_eq!(flags.len(), 2);
    assert_eq!(flags[0].name, "review");
    assert_eq!(flags[0].status, FlagStatus::Grant);
    assert_eq!(flags[1].name, "approval");
    assert_eq!(flags[1].status, FlagStatus::Request);
    assert_eq!(flags[1].requestee, None);
}

#[test]
fn parse_empty_flags() {
    let flags = parse_flags(&[]).unwrap();
    assert!(flags.is_empty());
}
