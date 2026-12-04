#![expect(clippy::unwrap_used)]

use super::*;

#[test]
fn action_result_created_json_shape() {
    let result = ActionResult::created(42, ResourceKind::Bug);
    let json: serde_json::Value = serde_json::to_value(&result).unwrap();
    assert_eq!(json["id"], 42);
    assert_eq!(json["resource"], "bug");
    assert_eq!(json["action"], "created");
    assert!(json.get("name").is_none());
}

#[test]
fn action_result_created_named_includes_name() {
    let result = ActionResult::created_named(1, "widget", ResourceKind::Component);
    let json: serde_json::Value = serde_json::to_value(&result).unwrap();
    assert_eq!(json["name"], "widget");
    assert_eq!(json["resource"], "component");
}

#[test]
fn action_result_updated_json_shape() {
    let result = ActionResult::updated(42, ResourceKind::User);
    let json: serde_json::Value = serde_json::to_value(&result).unwrap();
    assert_eq!(json["id"], 42);
    assert_eq!(json["resource"], "user");
    assert_eq!(json["action"], "updated");
    assert!(json.get("name").is_none());
}

#[test]
fn action_result_updated_named_with_id_json_shape() {
    let result = ActionResult::updated_named(Some(9), "widget", ResourceKind::Component);
    let json: serde_json::Value = serde_json::to_value(&result).unwrap();
    assert_eq!(json["id"], 9);
    assert_eq!(json["name"], "widget");
    assert_eq!(json["resource"], "component");
    assert_eq!(json["action"], "updated");
}

#[test]
fn action_result_updated_named_without_id_skips_id() {
    let result = ActionResult::updated_named(None, "widget", ResourceKind::Component);
    let json: serde_json::Value = serde_json::to_value(&result).unwrap();
    assert!(json.get("id").is_none());
    assert_eq!(json["name"], "widget");
    assert_eq!(json["action"], "updated");
}

#[test]
fn write_result_uses_pretty_json() {
    let result = ActionResult::created(1, ResourceKind::Bug);
    let mut buf = Vec::new();
    write_result(&result, "human", OutputFormat::Json, &mut buf);
    let s = String::from_utf8(buf).unwrap();
    assert!(s.contains('\n'), "expected pretty-printed JSON");
    assert!(s.contains("\"id\": 1"));
    assert!(s.contains("\"resource\": \"bug\""));
}

#[test]
fn write_result_table_emits_human_message() {
    let result = ActionResult::created(1, ResourceKind::Bug);
    let mut buf = Vec::new();
    write_result(&result, "Created bug #1", OutputFormat::Table, &mut buf);
    let s = String::from_utf8(buf).unwrap();
    assert_eq!(s, "Created bug #1\n");
}

#[test]
fn write_result_table_prints_newline_message_verbatim() {
    let result = ActionResult::created(1, ResourceKind::Bug);
    let mut buf = Vec::new();
    write_result(&result, "alpha\nbeta\ngamma", OutputFormat::Table, &mut buf);
    let s = String::from_utf8(buf).unwrap();

    // The table arm prints the composed message verbatim — one line per `\n` — so
    // `src/commands/schema.rs`'s `names.join("\n")` listing is not collapsed.
    assert_eq!(s, "alpha\nbeta\ngamma\n");
}
