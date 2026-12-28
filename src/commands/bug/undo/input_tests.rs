#![expect(clippy::unwrap_used)]

use super::*;
use crate::commands::bug::undo::tests::{file, pair};
use serde_json::json;

#[test]
fn undo_requires_exact_complete_receipt_objects() {
    let valid = file(
        "https://host",
        &[json!({"summary":pair("private","new")}), json!({})],
    );
    let receipt = parse(valid.as_bytes()).unwrap();
    assert_eq!(receipt.records.len(), 2);
    for invalid in [
        valid.replace("[1,2]", "[1,1]"),
        valid.replace("[1,2]", "[1,0]"),
        valid.replace("\"id\":2", "\"id\":1"),
        valid.replace("\"id\":2", "\"id\":2,\"extra\":null"),
        valid.replace("2026-05-03", "2026-02-30"),
        valid.replace("\"added\":\"new\"", "\"added\":0"),
        valid.replace("\"added\":\"new\"", "\"added\":\"new\",\"added\":\"again\""),
        valid.replace(
            r#"{"removed":"private","added":"new"}"#,
            r#"["new","private"]"#,
        ),
        valid.replace("\"changes\":{}", "\"changes\":null"),
        valid.replace("\"receipt\":{", "\"receipt\":null,\"extra\":{"),
        valid.replace("https://host", "https://a:b@host"),
        valid.replace("https://host", "https://host?p"),
        valid.replace("https://host", "https://host#f"),
        valid.split_inclusive('\n').take(2).collect(),
        format!("{valid}\n"),
    ] {
        assert!(parse(invalid.as_bytes()).is_err(), "{invalid}");
    }
    assert!(parse(&[255, b'\n']).is_err());
    assert!(parse(file("https://host", &vec![json!({}); 1001]).as_bytes()).is_err());
}

#[test]
fn undo_rejects_non_files_and_oversized_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big");
    assert!(read(dir.path()).is_err());
    assert!(read(&path).is_err());
    std::fs::File::create(&path)
        .unwrap()
        .set_len(LIMIT + 1)
        .unwrap();
    assert!(read(&path).is_err());
}
