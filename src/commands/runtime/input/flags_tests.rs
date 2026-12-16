#![expect(clippy::unwrap_used, clippy::panic)]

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

/// Unpack a requestee rejection, asserting the exit code, structured field,
/// and that the message is one physical line naming the redacted value.
fn requestee_rejection(flag: &str) -> (String, String) {
    let err = parse_flags(&[flag.to_string()]).unwrap_err();
    assert_eq!(err.exit_code(), 7);
    let BzrError::InputValidation {
        message,
        field,
        value,
    } = err
    else {
        panic!("expected input validation error for {flag:?}, got {err:?}");
    };
    let value = value.unwrap();
    assert_eq!(field.as_deref(), Some("flags"));
    assert!(!message.contains('\n'), "{message:?}");
    assert!(
        message.contains(&format!("invalid flag '{value}'")),
        "{message:?}"
    );
    (message, value)
}

#[test]
fn parse_flag_rejects_requestees_on_grant_deny_and_clear() {
    for status in ['+', '-', 'X'] {
        let (message, value) =
            requestee_rejection(&format!("needs-info{status}(alice+tag@example.com)"));
        assert_eq!(value, "needs-([REDACTED])");
        assert!(message.contains("requestee requires status '?'"));
        assert!(!message.contains("alice"), "{message:?}");
    }
}

#[test]
fn parse_flag_rejects_blank_requestees() {
    for requestee in ["", " \t", "\u{2003}", "\n"] {
        let (message, value) = requestee_rejection(&format!("review?({requestee})"));
        assert_eq!(value, "review?([REDACTED])");
        assert!(message.contains("requestee cannot be blank"));
    }
}

#[test]
fn requestee_rejection_escapes_controls_in_name_and_omits_requestee() {
    let (message, value) =
        requestee_rejection("rev\niew\u{1b}[31m\u{202e}+(mallory\nerror: forged\u{202e})");
    assert_eq!(value, "rev\\niew\\u{1b}[31m\\u{202e}+([REDACTED])");
    assert!(!message.chars().any(char::is_control), "{message:?}");
    assert!(!message.contains("mallory"), "{message:?}");
    assert!(!message.contains("forged"), "{message:?}");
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

#[test]
fn requestee_rejection_redacts_earlier_parenthesized_groups() {
    for (flag, expected) in [
        ("review?(alice)X(bob)", "review?([REDACTED])"),
        ("needs-info+(alice-(bob))", "needs-([REDACTED])"),
    ] {
        let (message, value) = requestee_rejection(flag);
        assert_eq!(value, expected);
        assert!(!message.contains("alice"), "{message:?}");
        assert!(!message.contains("bob"), "{message:?}");
    }
}

#[test]
fn missing_status_redacts_requestee_and_escapes_name() {
    let (message, value) = requestee_rejection("rev\x1b[31miew(alice@example.com)");
    assert_eq!(value, "rev\\u{1b}[31miew([REDACTED])");
    assert!(message.contains("must contain"));
    assert!(!message.contains("alice"));
}

#[test]
fn empty_name_redacts_requestee() {
    let (message, value) = requestee_rejection("?(alice\x1b[31m@example.com)");
    assert_eq!(value, "?([REDACTED])");
    assert!(message.contains("flag name cannot be empty"));
    assert!(!message.contains("alice"));
}

#[test]
fn malformed_parentheses_redact_requestee_and_escape_name() {
    for suffix in [
        "(alice",
        "alice)",
        "alice+tag@example.com",
        "(alice+tag@example.com",
    ] {
        let (message, value) = requestee_rejection(&format!("rev\x1b[31miew?{suffix}"));
        assert_eq!(value, "rev\\u{1b}[31miew?([REDACTED])");
        assert!(message.contains("requestee must be in parentheses"));
        assert!(!message.contains("alice"));
    }
}

#[test]
fn malformed_requestee_redacts_ambiguous_hyphenated_suffix() {
    let (message, value) = requestee_rejection("needs-info?alice+tag@example.com");
    assert_eq!(value, "needs-([REDACTED])");
    assert!(!message.contains("alice"));
}

#[test]
fn misplaced_parentheses_redact_the_entire_rejected_suffix() {
    for status in ['+', '-', 'X', '?'] {
        let (message, value) = requestee_rejection(&format!("review{status}alice@example.com()"));
        assert_eq!(value, format!("review{status}([REDACTED])"));
        assert!(!message.contains("alice"));
    }
}

#[test]
fn later_status_cannot_expose_a_malformed_requestee() {
    for initial in ['+', '-', '?', 'X'] {
        for later in ['+', '-', '?', 'X'] {
            for ending in [")", "()"] {
                let input = format!("review{initial}alice@example.com{later}{ending}");
                let (message, value) = requestee_rejection(&input);
                assert_eq!(value, format!("review{initial}([REDACTED])"));
                assert!(!message.contains("alice"));
            }
        }
    }
}
