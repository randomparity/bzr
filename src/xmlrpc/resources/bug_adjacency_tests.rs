#![expect(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::parse_strict_response;
use crate::client::test_helpers::test_client_xmlrpc;
use crate::xmlrpc::protocol::Value;
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn xml_success(id: i64, summary: Option<&str>, blocks: &[i64], depends_on: &[i64]) -> String {
    let summary = summary.map_or_else(String::new, |value| {
        format!("<member><name>summary</name><value><string>{value}</string></value></member>")
    });
    let array = |values: &[i64]| {
        values.iter().fold(String::new(), |mut output, value| {
            write!(output, "<value><int>{value}</int></value>").unwrap();
            output
        })
    };
    let blocks = array(blocks);
    let depends_on = array(depends_on);
    format!(
        r#"<?xml version="1.0"?><methodResponse><params><param><value><struct>
          <member><name>bugs</name><value><array><data><value><struct>
            <member><name>id</name><value><int>{id}</int></value></member>
            {summary}
            <member><name>status</name><value><string>NEW</string></value></member>
            <member><name>resolution</name><value><string></string></value></member>
            <member><name>blocks</name><value><array><data>{blocks}</data></array></value></member>
            <member><name>depends_on</name><value><array><data>{depends_on}</data></array></value></member>
          </struct></value></data></array></value></member>
          <member><name>faults</name><value><array><data></data></array></value></member>
        </struct></value></param></params></methodResponse>"#
    )
}

fn xml_fault(id: &str, code: i64) -> String {
    format!(
        r#"<?xml version="1.0"?><methodResponse><params><param><value><struct>
          <member><name>bugs</name><value><array><data></data></array></value></member>
          <member><name>faults</name><value><array><data><value><struct>
            <member><name>id</name><value><string>{id}</string></value></member>
            <member><name>faultCode</name><value><int>{code}</int></value></member>
            <member><name>faultString</name><value><string>discarded</string></value></member>
          </struct></value></data></array></value></member>
        </struct></value></param></params></methodResponse>"#
    )
}

#[tokio::test]
async fn bug_adjacency_xmlrpc_sends_one_identity_permissive_and_fixed_fields() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .and(body_string_contains("<methodName>Bug.get</methodName>"))
        .and(body_string_contains("<name>ids</name>"))
        .and(body_string_contains("<string>release/2026</string>"))
        .and(body_string_contains("<name>permissive</name>"))
        .and(body_string_contains("<boolean>1</boolean>"))
        .and(body_string_contains("<name>include_fields</name>"))
        .and(body_string_contains("<string>blocks</string>"))
        .and(body_string_contains("<string>depends_on</string>"))
        .respond_with(ResponseTemplate::new(200).set_body_string(xml_success(
            55,
            Some("Alias bug"),
            &[9, 8, 9],
            &[3, 2, 3],
        )))
        .expect(1)
        .mount(&server)
        .await;

    let bug = test_client_xmlrpc(&server.uri())
        .get_bug_adjacency("release/2026")
        .await
        .unwrap()
        .unwrap();

    assert_eq!(bug.id, 55);
    assert_eq!(bug.blocks, vec![8, 9]);
    assert_eq!(bug.depends_on, vec![2, 3]);
    let requests = server.received_requests().await.unwrap();
    let body = std::str::from_utf8(&requests[0].body).unwrap();
    assert_eq!(body.matches("<name>ids</name>").count(), 1);
    assert_eq!(body.matches("<string>release/2026</string>").count(), 1);
}

#[tokio::test]
async fn bug_adjacency_xmlrpc_preserves_alias_fault_identity() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(200).set_body_string(xml_fault("missing/alias", 100)))
        .expect(1)
        .mount(&server)
        .await;

    let error = test_client_xmlrpc(&server.uri())
        .get_bug_adjacency("missing/alias")
        .await
        .unwrap()
        .unwrap_err();

    assert_eq!(error, crate::types::BugAdjacencyError::NotFoundAlias);
}

#[tokio::test]
async fn bug_adjacency_xmlrpc_treats_signed_text_as_alias() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .and(body_string_contains("<string>+1</string>"))
        .respond_with(ResponseTemplate::new(200).set_body_string(xml_success(
            55,
            Some("Alias bug"),
            &[],
            &[],
        )))
        .expect(1)
        .mount(&server)
        .await;
    let bug = test_client_xmlrpc(&server.uri())
        .get_bug_adjacency("+1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(bug.id, 55);
}

fn strict_value_bug(mut bug: BTreeMap<String, Value>) -> Value {
    let mut top = BTreeMap::new();
    top.insert(
        "bugs".into(),
        Value::Array(vec![Value::Struct(std::mem::take(&mut bug))]),
    );
    top.insert("faults".into(), Value::Array(Vec::new()));
    Value::Struct(top)
}

fn minimal_value_bug(id: i64) -> BTreeMap<String, Value> {
    BTreeMap::from([
        ("id".into(), Value::Int(id)),
        ("blocks".into(), Value::Array(Vec::new())),
        ("depends_on".into(), Value::Array(Vec::new())),
    ])
}

#[test]
fn bug_adjacency_xmlrpc_ignores_structured_assignee_detail_byte_equivalently() {
    let without = parse_strict_response(&strict_value_bug(minimal_value_bug(42)), "42")
        .unwrap()
        .unwrap();
    let mut bug = minimal_value_bug(42);
    bug.insert(
        "assigned_to_detail".into(),
        Value::Struct(BTreeMap::from([
            ("unfamiliar_string".into(), Value::String("value".into())),
            ("unfamiliar_int".into(), Value::Int(7)),
            ("unfamiliar_bool".into(), Value::Bool(true)),
            ("unfamiliar_double".into(), Value::Double(1.5)),
            (
                "unfamiliar_datetime".into(),
                Value::DateTime("20260830T12:00:00".into()),
            ),
            ("unfamiliar_base64".into(), Value::Base64(vec![1, 2, 3])),
            (
                "unfamiliar_array".into(),
                Value::Array(vec![Value::Int(1), Value::String("two".into())]),
            ),
            (
                "unfamiliar_struct".into(),
                Value::Struct(BTreeMap::from([("nested".into(), Value::Bool(false))])),
            ),
        ])),
    );
    let with = parse_strict_response(&strict_value_bug(bug), "42")
        .unwrap()
        .unwrap();

    assert_eq!(
        serde_json::to_vec(&without).unwrap(),
        serde_json::to_vec(&with).unwrap()
    );
}

#[test]
fn bug_adjacency_xmlrpc_rejects_every_non_struct_assignee_detail() {
    for detail in [
        Value::String("value".into()),
        Value::Int(7),
        Value::Bool(true),
        Value::Double(1.5),
        Value::DateTime("20260830T12:00:00".into()),
        Value::Base64(vec![1, 2, 3]),
        Value::Array(Vec::new()),
    ] {
        let mut bug = minimal_value_bug(42);
        bug.insert("assigned_to_detail".into(), detail);

        assert!(matches!(
            parse_strict_response(&strict_value_bug(bug), "42"),
            Err(crate::error::BzrError::DataIntegrity(_))
        ));
    }
}

#[test]
fn bug_adjacency_xmlrpc_still_rejects_unrelated_unknown_bug_key() {
    let mut bug = minimal_value_bug(42);
    bug.insert("reporter_detail".into(), Value::Struct(BTreeMap::new()));

    assert!(matches!(
        parse_strict_response(&strict_value_bug(bug), "42"),
        Err(crate::error::BzrError::DataIntegrity(_))
    ));
}

#[test]
fn bug_adjacency_xmlrpc_rejects_mismatched_numeric_success_identity() {
    let result = parse_strict_response(&strict_value_bug(minimal_value_bug(43)), "42");
    assert!(matches!(
        result.as_ref().map_err(crate::error::BzrError::underlying),
        Err(crate::error::BzrError::DataIntegrity(_))
    ));
}

#[test]
fn bug_adjacency_xmlrpc_version_accepts_only_a_scalar_string() {
    let mut bug = minimal_value_bug(42);
    bug.insert("version".into(), Value::String(" release ".into()));
    let node = parse_strict_response(&strict_value_bug(bug.clone()), "42")
        .unwrap()
        .unwrap();
    assert_eq!(node.version.unwrap(), [" release "]);

    bug.insert(
        "version".into(),
        Value::Array(vec![Value::String("release".into())]),
    );
    assert!(matches!(
        parse_strict_response(&strict_value_bug(bug), "42"),
        Err(crate::error::BzrError::DataIntegrity(_))
    ));
}

#[test]
fn bug_adjacency_xmlrpc_rejects_invalid_relation_members() {
    for field in ["blocks", "depends_on"] {
        for member in [Value::Int(-1), Value::String("3".into())] {
            let mut bug = minimal_value_bug(42);
            bug.insert(field.into(), Value::Array(vec![Value::Int(2), member]));
            assert!(matches!(
                parse_strict_response(&strict_value_bug(bug), "42"),
                Err(crate::error::BzrError::DataIntegrity(_))
            ));
        }
    }
}

#[test]
fn bug_adjacency_xmlrpc_requires_both_adjacency_arrays() {
    for missing in ["blocks", "depends_on"] {
        let mut bug = minimal_value_bug(42);
        bug.remove(missing);
        let result = parse_strict_response(&strict_value_bug(bug), "42");
        assert!(matches!(
            result.as_ref().map_err(crate::error::BzrError::underlying),
            Err(crate::error::BzrError::DataIntegrity(_))
        ));
    }
}

#[test]
fn bug_adjacency_xmlrpc_rejects_nonexclusive_or_open_success_envelopes() {
    let bug = Value::Struct(minimal_value_bug(42));
    let fault = Value::Struct(BTreeMap::from([
        ("id".into(), Value::Int(42)),
        ("faultCode".into(), Value::Int(101)),
    ]));
    for top in [
        BTreeMap::from([
            ("bugs".into(), Value::Array(Vec::new())),
            ("faults".into(), Value::Array(Vec::new())),
        ]),
        BTreeMap::from([
            ("bugs".into(), Value::Array(vec![bug.clone(), bug.clone()])),
            ("faults".into(), Value::Array(Vec::new())),
        ]),
        BTreeMap::from([
            ("bugs".into(), Value::Array(vec![bug.clone()])),
            ("faults".into(), Value::Array(vec![fault])),
        ]),
        BTreeMap::from([
            ("bugs".into(), Value::Array(vec![bug])),
            ("extra".into(), Value::Bool(true)),
        ]),
    ] {
        let result = parse_strict_response(&Value::Struct(top), "42");
        assert!(matches!(
            result.as_ref().map_err(crate::error::BzrError::underlying),
            Err(crate::error::BzrError::DataIntegrity(_))
        ));
    }
}

#[test]
fn blockers_xmlrpc_retains_open_resolution_and_normalizes_other_scalars() {
    let missing = parse_strict_response(&strict_value_bug(minimal_value_bug(55)), "alias")
        .unwrap()
        .unwrap();
    let mut empty_bug = minimal_value_bug(55);
    for field in [
        "summary",
        "status",
        "resolution",
        "product",
        "version",
        "assigned_to",
        "last_change_time",
        "target_milestone",
    ] {
        empty_bug.insert(field.into(), Value::String(String::new()));
    }
    let mut empty = parse_strict_response(&strict_value_bug(empty_bug), "alias")
        .unwrap()
        .unwrap();

    assert_eq!(empty.resolution.take().as_deref(), Some(""));
    assert_eq!(
        serde_json::to_vec(&missing).unwrap(),
        serde_json::to_vec(&empty).unwrap()
    );
}

#[test]
fn bug_adjacency_xmlrpc_rejects_datetime_for_non_time_scalars() {
    for field in [
        "summary",
        "status",
        "resolution",
        "product",
        "version",
        "assigned_to",
        "target_milestone",
    ] {
        let mut bug = minimal_value_bug(42);
        bug.insert(field.into(), Value::DateTime("20260830T12:00:00".into()));

        let error = parse_strict_response(&strict_value_bug(bug), "42").unwrap_err();
        assert!(
            error.to_string().contains(field),
            "wrong error for {field}: {error}"
        );
    }
}

#[test]
fn bug_adjacency_xmlrpc_accepts_datetime_for_last_change_time() {
    let mut bug = minimal_value_bug(42);
    bug.insert(
        "last_change_time".into(),
        Value::DateTime("20260830T12:00:00".into()),
    );

    let parsed = parse_strict_response(&strict_value_bug(bug), "42")
        .unwrap()
        .unwrap();

    assert_eq!(
        parsed.last_change_time.as_deref(),
        Some("20260830T12:00:00")
    );
}

#[tokio::test]
async fn bug_adjacency_xmlrpc_rejects_mismatched_fault_identities() {
    for (requested, response) in [
        ("42", xml_fault("43", 101)),
        ("release/2026", xml_fault("other", 100)),
    ] {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/xmlrpc.cgi"))
            .respond_with(ResponseTemplate::new(200).set_body_string(response))
            .expect(1)
            .mount(&server)
            .await;
        let result = test_client_xmlrpc(&server.uri())
            .get_bug_adjacency(requested)
            .await;
        assert!(matches!(
            result.as_ref().map_err(crate::error::BzrError::underlying),
            Err(crate::error::BzrError::DataIntegrity(_))
        ));
    }
}

#[tokio::test]
async fn bug_adjacency_xmlrpc_non_success_is_fatal_before_body_parsing() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(500).set_body_string(xml_success(
            42,
            Some("unused"),
            &[],
            &[],
        )))
        .expect(1)
        .mount(&server)
        .await;
    let result = test_client_xmlrpc(&server.uri())
        .get_bug_adjacency("42")
        .await;
    assert!(matches!(
        result.as_ref().map_err(crate::error::BzrError::underlying),
        Err(crate::error::BzrError::HttpStatus { status: 500, .. })
    ));
}

#[tokio::test]
async fn blockers_xmlrpc_keeps_public_adjacency_normalized() {
    let server = MockServer::start().await;
    let client = test_client_xmlrpc(&server.uri());
    let empty = xml_success(55, None, &[], &[]);
    let missing = empty.replace(
        "<member><name>resolution</name><value><string></string></value></member>",
        "",
    );
    for (alias, body) in [("empty", empty), ("missing", missing)] {
        Mock::given(method("POST"))
            .and(body_string_contains(format!("<string>{alias}</string>")))
            .respond_with(ResponseTemplate::new(200).set_body_string(body))
            .expect(1)
            .mount(&server)
            .await;
    }
    let empty = client.get_bug_adjacency("empty").await.unwrap().unwrap();
    let missing = client.get_bug_adjacency("missing").await.unwrap().unwrap();
    assert_eq!(empty.resolution, None);
    assert_eq!(empty, missing);
}
