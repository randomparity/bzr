#![expect(clippy::unwrap_used)]

use super::{is_page_name, sha256_hex, Manifest, MANIFEST_NAME};

const HASH_A: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const HASH_B: &str = "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";

#[test]
fn page_name_grammar_accepts_generated_names() {
    for name in ["bzr.1", "bzr-bug.1", "bzr-bug-view.1", "bzr-a1-2b.1"] {
        assert!(is_page_name(name), "{name} should be a page name");
    }
}

#[test]
fn page_name_grammar_rejects_other_names() {
    for name in [
        "",
        "bzr",
        "bzr-.1",
        "bzr--x.1",
        "bzr-x-.1",
        "bzr-X.1",
        "bzr-a_b.1",
        "../bzr.1",
        "sub/bzr.1",
        "bzr-a.1.1",
        "bzr.2",
        "xbzr.1",
        MANIFEST_NAME,
    ] {
        assert!(!is_page_name(name), "{name:?} should not be a page name");
    }
}

#[test]
fn sha256_hex_is_lowercase_digest() {
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn render_then_parse_round_trips_in_lexical_order() {
    let mut manifest = Manifest::default();
    manifest.entries.insert("bzr-z.1".into(), HASH_B.into());
    manifest.entries.insert("bzr.1".into(), HASH_A.into());
    let text = manifest.render();
    assert_eq!(
        text,
        // Bytewise order: `-` (0x2d) sorts before `.` (0x2e).
        format!("BZR-MANPAGES 1\n{HASH_B}\tbzr-z.1\n{HASH_A}\tbzr.1\n")
    );
    assert_eq!(Manifest::parse(text.as_bytes()).unwrap(), manifest);
}

#[test]
fn header_only_parses_as_empty() {
    let manifest = Manifest::parse(b"BZR-MANPAGES 1\n").unwrap();
    assert!(manifest.entries.is_empty());
}

#[test]
fn parse_rejects_malformed_records() {
    let cases: Vec<(String, &str)> = vec![
        (String::new(), "missing header"),
        ("BZR-MANPAGES 2\n".into(), "unknown header"),
        ("BZR-MANPAGES 1".into(), "missing trailing LF"),
        (
            format!("BZR-MANPAGES 1\n{HASH_A}\tbzr.1"),
            "missing trailing LF",
        ),
        (
            format!("BZR-MANPAGES 1\n{}\tbzr.1\n", HASH_B.to_uppercase()),
            "uppercase hex",
        ),
        (
            format!("BZR-MANPAGES 1\n{}\tbzr.1\n", &HASH_A[1..]),
            "short hash",
        ),
        (
            format!("BZR-MANPAGES 1\n{HASH_A} bzr.1\n"),
            "space separator",
        ),
        (format!("BZR-MANPAGES 1\n{HASH_A}\t../bzr.1\n"), "traversal"),
        (
            format!("BZR-MANPAGES 1\n{HASH_A}\tbzr.1\n{HASH_B}\tbzr.1\n"),
            "duplicate",
        ),
        (format!("BZR-MANPAGES 1\n{HASH_A}\tbzr.1\n\n"), "blank line"),
        (format!("BZR-MANPAGES 1\r\n{HASH_A}\tbzr.1\n"), "CRLF"),
        ("BZR-MANPAGES 1\nébzr.1\n".into(), "non-ASCII"),
    ];
    for (text, label) in cases {
        assert!(
            Manifest::parse(text.as_bytes()).is_err(),
            "{label}: {text:?} should be rejected"
        );
    }
}
