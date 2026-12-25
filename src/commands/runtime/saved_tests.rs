#![expect(clippy::unwrap_used)]

//! Field selection on `template list|show` and `query list|show` (#1468), run
//! from the command line down. No config here has a server or a credential.

use serde_json::{json, Value};

use crate::test_helpers::{
    json_envelope_data, run_cli_at, setup_empty_isolated_env, write_config_to,
};
use crate::types::output::OutputFormat::{self, Json, Ndjson, Table};

/// `product` and `name` are saved names that look like field names.
const SAVED: &str = r#"
[templates.product]
product = "Fedora"
component = "kernel"
cc = ["a@example.com"]
[templates.name]
priority = "high"

[queries.product]
product = ["Fedora"]
fields = "id,summary"
exclude_fields = "summary"
[queries.name]
quicksearch = "crash"
"#;

async fn run_with(config: &str, format: OutputFormat, args: &[&str]) -> (String, String, i32) {
    let (tmp, _) = setup_empty_isolated_env();
    run_cli_at(&write_config_to(&tmp, config), format, args).await
}

#[tokio::test]
async fn saved_selection_projects_json_and_ndjson() {
    let cases: [(&[&str], Value); 10] = [
        (
            &["template", "list", "--fields", "product"],
            json!({"product": {"product": "Fedora"}, "name": {}}),
        ),
        (
            &["template", "list", "--exclude-fields", "product,cc"],
            json!({"product": {"component": "kernel"}, "name": {"priority": "high"}}),
        ),
        (
            &["template", "list", "--fields", "deadline"],
            json!({"product": {}, "name": {}}),
        ),
        (
            &[
                "template",
                "show",
                "product",
                "--fields",
                "name,cc,priority",
            ],
            json!({"name": "product", "cc": ["a@example.com"]}),
        ),
        (
            &["template", "show", "name", "--exclude-fields", "name"],
            json!({"priority": "high"}),
        ),
        (
            &["query", "list", "--fields", "kind,product"],
            json!({"product": {"kind": "list", "product": ["Fedora"]}, "name": {"kind": "search"}}),
        ),
        (
            &["query", "list", "--exclude-fields", "kind,fields,product"],
            json!({"product": {"exclude_fields": "summary"}, "name": {"quicksearch": "crash"}}),
        ),
        (
            &[
                "query",
                "show",
                "product",
                "--fields",
                "fields,exclude_fields",
            ],
            json!({"fields": "id,summary", "exclude_fields": "summary"}),
        ),
        (
            &[
                "query",
                "show",
                "name",
                "--fields",
                "name,kind",
                "--exclude-fields",
                "kind",
            ],
            json!({"name": "name"}),
        ),
        (&["query", "show", "name", "--fields", "limit"], json!({})),
    ];
    for (args, expected) in cases {
        let (out, err, exit) = run_with(SAVED, Json, args).await;
        assert_eq!((exit, err.as_str()), (0, ""), "{args:?}");
        assert_eq!(json_envelope_data(&out), expected, "{args:?}");
        let (out, _, _) = run_with(SAVED, Ndjson, args).await;
        assert_eq!(out.lines().count(), 1, "{args:?}");
        assert_eq!(
            serde_json::from_str::<Value>(&out).unwrap(),
            expected,
            "{args:?}"
        );
    }
}

/// One entry each, because the order of the entries is not fixed.
#[tokio::test]
async fn saved_default_bytes() {
    let config = r#"
[templates.t]
product = "Fedora"
component = "kernel"
cc = ["a@example.com"]
[queries.q]
product = ["Fedora"]
limit = 5
fields = "id"
"#;
    let version = crate::output::SCHEMA_VERSION;
    for (args, expected) in [
        (
            &["template", "list"][..],
            r#"{"t":{"product":"Fedora","component":"kernel","cc":["a@example.com"]}}"#,
        ),
        (
            &["template", "show", "t"],
            r#"{"name":"t","product":"Fedora","component":"kernel","cc":["a@example.com"]}"#,
        ),
        (
            &["query", "list"],
            r#"{"q":{"kind":"list","product":["Fedora"],"limit":5,"fields":"id"}}"#,
        ),
        (
            &["query", "show", "q"],
            r#"{"name":"q","kind":"list","product":["Fedora"],"limit":5,"fields":"id"}"#,
        ),
    ] {
        let (out, _, _) = run_with(config, Ndjson, args).await;
        assert_eq!(out, format!("{expected}\n"));
        let envelope = format!(r#"{{"schema_version":"{version}","data":{expected}}}"#);
        let envelope: Value = serde_json::from_str(&envelope).unwrap();
        let (out, _, _) = run_with(config, Json, args).await;
        assert_eq!(out, format!("{envelope:#}\n"));
    }
}

#[tokio::test]
async fn saved_selection_on_empty_lists() {
    for resource in ["template", "query"] {
        let args = [resource, "list", "--fields", "product"];
        let (out, _, exit) = run_with("", Json, &args).await;
        assert_eq!((exit, json_envelope_data(&out)), (0, json!({})));
        let (out, _, exit) = run_with("", Ndjson, &args).await;
        assert_eq!((exit, out.as_str()), (0, "{}\n"));
        let (_, _, exit) = run_with("", Json, &[resource, "list", "--fields", "nope"]).await;
        assert_eq!(exit, 7);
    }
}

/// The config is malformed, so exit 7 shows that the selection is checked first.
#[tokio::test]
async fn saved_selection_rejected_before_config_is_read() {
    let all_template = crate::types::template::TEMPLATE_FIELDS.join(",");
    let all_query = crate::types::query::QUERY_FIELDS.join(",");
    let cases: [&[&str]; 10] = [
        &["template", "list", "--fields", "nope"],
        &["template", "list", "--fields", "name"],
        &["template", "list", "--exclude-fields", &all_template],
        &["template", "show", "t", "--exclude-fields", "nope"],
        &[
            "template",
            "show",
            "t",
            "--fields",
            "cc",
            "--exclude-fields",
            "cc",
        ],
        &["query", "list", "--fields", "nope"],
        &["query", "list", "--exclude-fields", "name"],
        &["query", "list", "--exclude-fields", &all_query],
        &["query", "show", "q", "--fields", "nope"],
        &[
            "query",
            "show",
            "q",
            "--fields",
            "kind",
            "--exclude-fields",
            "kind",
        ],
    ];
    for args in cases {
        for format in [Json, Ndjson] {
            let (out, _, exit) = run_with("not toml", format, args).await;
            assert_eq!((exit, out.as_str()), (7, ""), "{args:?}");
        }
    }
    let (_, _, exit) = run_with("not toml", Json, &["query", "list", "--fields", "kind"]).await;
    assert_eq!(exit, 3);
}

#[tokio::test]
async fn saved_selection_table_warns_and_is_ignored() {
    for args in [
        &["template", "list"][..],
        &["template", "show", "product"],
        &["query", "list"],
        &["query", "show", "product"],
    ] {
        let (plain, err, _) = run_with(SAVED, Table, args).await;
        assert_eq!(err, "");
        let args = [args, &["--fields", "nope"]].concat();
        let (out, err, exit) = run_with(SAVED, Table, &args).await;
        assert_eq!((exit, out), (0, plain), "{args:?}");
        assert_eq!(err.lines().count(), 1, "{err}");
        assert!(err.contains("ignoring for table output"));
    }
}
