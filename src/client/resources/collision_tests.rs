#![expect(clippy::unwrap_used)]

use serde_json::{json, Value};
use wiremock::matchers::{body_string_contains, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::bugzilla_auth::{AUTH_HEADER_NAME, AUTH_QUERY_PARAM};
use crate::client::test_helpers::{
    test_client, test_client_anon, test_client_hybrid, test_client_with_rest_alternate,
    test_client_xmlrpc,
};
use crate::error::BzrError;

const SINCE: &str = "2026-06-19T10:00:00Z";
const LEAP: &str = "2026-06-30T23:59:60Z";
const NOON: &str = "2026-06-30T12:00:60Z";
const PRIVATE: &str = "private-comment-marker";

async fn rest(route: &str, status: u16, body: &str) -> MockServer {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("/rest/bug/42/{route}")))
        .and(header(AUTH_HEADER_NAME, "test-key"))
        .and(query_param("new_since", SINCE))
        .respond_with(ResponseTemplate::new(status).set_body_string(body))
        .expect(1)
        .mount(&mock)
        .await;
    mock
}

fn history(events: &Value) -> Value {
    json!({"bugs":[{"id":42,"history":events}]})
}

#[tokio::test]
async fn collision_history_rows() {
    let change = json!({"field_name":"summary","removed":"x","added":"y"});
    let event = json!({"who":"a","when":LEAP,"changes":[change]});
    let bug = json!({"id":42,"history":[event]});
    let valid = history(&json!([event]));
    let mock = rest("history", 200, &valid.to_string()).await;
    let entries = test_client_hybrid(&mock.uri())
        .collision_history(42, SINCE)
        .await
        .unwrap();
    assert_eq!(entries[0].when, LEAP);
    assert_eq!(entries[0].changes[0].removed.as_deref(), Some("x"));
    assert_eq!(entries[0].changes[0].added.as_deref(), Some("y"));
    let mock = rest("history", 200, &history(&json!([])).to_string()).await;
    assert!(test_client(&mock.uri())
        .collision_history(42, SINCE)
        .await
        .unwrap()
        .is_empty());

    for bad in [
        json!({"bugs":[bug,bug]}),
        json!({"bugs":[{"history":[]}]}),
        json!({"bugs":[{"id":43,"history":[]}]}),
        json!({"bugs":[{"id":42}]}),
        json!({"bugs":[]}),
        json!({"bugs":{}}),
        json!([[bug]]),
        json!({"bugs":[[42,[event]]]}),
        history(&json!([["a", LEAP, [change]]])),
        history(&json!([{"who":"a","when":LEAP,"changes":[["summary","x","y"]]}])),
        history(&json!([{"who":"a","when":LEAP,"changes":[]}])),
        history(&json!([{"who":"a","when":LEAP,"changes":[{"field_name":" "}]}])),
        history(&json!([{"who":" ","when":LEAP,"changes":[change]}])),
        history(&json!([{"who":"a","when":"2026-02-30T01:02:03Z","changes":[change]}])),
        history(&json!([event,{"who":"a","when":NOON,"changes":[change]}])),
    ] {
        let mock = rest("history", 200, &bad.to_string()).await;
        assert!(
            test_client(&mock.uri())
                .collision_history(42, SINCE)
                .await
                .is_err(),
            "{bad}"
        );
    }
    let server = MockServer::start().await;
    assert!(test_client_xmlrpc(&server.uri())
        .collision_history(42, SINCE)
        .await
        .is_err());
    assert!(server.received_requests().await.unwrap().is_empty());
}

fn comment() -> Value {
    json!({"id":9,"creator":"a","creation_time":LEAP,"text":PRIVATE,"is_private":true})
}

#[tokio::test]
async fn collision_comment_rows() {
    let row = comment();
    for body in [
        json!({"comments":[]}),
        json!({"bugs":{},"comments":[]}),
        json!({"bugs":{"42":{"comments":[]}},"comments":{}}),
    ] {
        let mock = rest("comment", 200, &body.to_string()).await;
        assert!(test_client(&mock.uri())
            .collision_comments(42, SINCE)
            .await
            .unwrap()
            .is_empty());
    }
    for mut item in [
        row.clone(),
        json!({"id":8,"bug_id":42,"creator":"b",
        "creation_time":"2026-06-30T23:59:60"}),
    ] {
        for body in [
            json!({"comments":[item]}),
            json!({"bugs":{"42":{"comments":[item]}}}),
        ] {
            let mock = rest("comment", 200, &body.to_string()).await;
            let rows = test_client(&mock.uri())
                .collision_comments(42, SINCE)
                .await
                .unwrap();
            assert_eq!(rows[0].creation_time.as_deref(), Some(LEAP));
            assert_eq!(rows[0].creator.as_deref(), item["creator"].as_str());
            assert_eq!(rows[0].text, None);
        }
        item["bug_id"] = Value::Null;
        for body in [
            json!({"comments":[item]}),
            json!({"bugs":{"42":{"comments":[item]}}}),
        ] {
            reject_thread(&body).await;
        }
    }
    for bad in [
        json!([[row]]),
        json!({"bugs":{"42":[[row]]}}),
        json!({"comments":[[9,42,null,"a",LEAP]]}),
        json!({"bugs":{"42":{"comments":[[9,42,null,"a",LEAP]]}}}),
        json!({"bugs":{"43":{"comments":[row]}},"comments":[]}),
        json!({"bugs":{"42":{"comments":[]}},"comments":[row]}),
        json!({"bugs":null,"comments":[]}),
        json!({"bugs":{"42":{}}}),
        json!({"comments":[row,row]}),
        json!({"comments":{}}),
        json!({}),
    ] {
        reject_thread(&bad).await;
    }
    for (key, val) in [
        ("id", json!(0)),
        ("id", json!(-1)),
        ("bug_id", json!(43)),
        ("bug_id", json!("42")),
        ("creator", json!(" ")),
        ("creator", json!("")),
        ("creator", Value::Null),
        ("creation_time", Value::Null),
        ("creation_time", json!(NOON)),
        ("creation_time", json!("2026-06-19")),
        ("creation_time", json!("2026-06-19T00:00:00+01:00")),
    ] {
        let mut bad = row.clone();
        bad[key] = val;
        reject_thread(&json!({"comments":[bad]})).await;
        reject_thread(&json!({"bugs":{"42":{"comments":[bad]}}})).await;
    }
}

async fn reject_thread(body: &Value) {
    let mock = rest("comment", 200, &body.to_string()).await;
    assert!(
        test_client(&mock.uri())
            .collision_comments(42, SINCE)
            .await
            .is_err(),
        "{body}"
    );
}

#[tokio::test]
async fn collision_duplicate_members() {
    for body in [
        r#"{"bugs":[{"id":43,"id":42,"history":[]}]}"#,
        r#"{"bugs":[],"bugs":[{"id":42,"history":[]}]}"#,
        r#"{"bugs":[{"id":42,"history":[]}]} []"#,
        r#"{"bugs":[{"id":42,"history":[{"who":"a","who":"b",
        "when":"2026-06-19T11:00:00Z","changes":[{"field_name":"summary"}]}]}]}"#,
        r#"{"bugs":[{"id":42,"history":[{"who":"a","when":"2026-06-19T11:00:00Z",
        "changes":[{"field_name":"x","field_name":"y"}]}]}]}"#,
    ] {
        let mock = rest("history", 200, body).await;
        assert!(
            test_client(&mock.uri())
                .collision_history(42, SINCE)
                .await
                .is_err(),
            "{body}"
        );
    }
    for body in [
        r#"{"bugs":{"42":{"comments":[{"id":1,"bug_id":43,"bug_id":42,
        "creator":"a","creation_time":"2026-06-19T11:00:00Z"}]}}}"#,
        r#"{"comments":null,"comments":[]}"#,
        r#"{"bugs":{"42":{},"42":{"comments":[]}}}"#,
        r#"{"error":true,"error":false,"comments":[]}"#,
        r#"{"error":"true","comments":[]}"#,
    ] {
        let mock = rest("comment", 200, body).await;
        assert!(
            test_client(&mock.uri())
                .collision_comments(42, SINCE)
                .await
                .is_err(),
            "{body}"
        );
    }
}

fn member(key: &str, value: &str) -> String {
    format!("<member><name>{key}</name><value>{value}</value></member>")
}
fn xml_response(entry: &str) -> String {
    let bug = member("42", &format!("<struct>{entry}</struct>"));
    let bugs = member("bugs", &format!("<struct>{bug}</struct>"));
    format!("<methodResponse><params><param><value><struct>{bugs}</struct></value></param></params></methodResponse>")
}

async fn xml(status: u16, body: &str, rest_calls: u64) -> MockServer {
    let mock = MockServer::start().await;
    Mock::given(path("/xmlrpc.cgi"))
        .and(body_string_contains("Bug.comments"))
        .and(body_string_contains(AUTH_QUERY_PARAM))
        .and(body_string_contains("test-key"))
        .and(body_string_contains("new_since"))
        .and(body_string_contains(SINCE))
        .respond_with(ResponseTemplate::new(status).set_body_string(body))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(path("/rest/bug/42/comment"))
        .and(header(AUTH_HEADER_NAME, "test-key"))
        .and(query_param("new_since", SINCE))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"comments":[]})))
        .expect(rest_calls)
        .mount(&mock)
        .await;
    mock
}

#[tokio::test]
async fn collision_missing_comments() {
    let mock = xml(200, &xml_response(""), 0).await;
    let result = test_client_hybrid(&mock.uri())
        .get_comments_since(42, Some(SINCE))
        .await;
    assert!(matches!(result, Err(BzrError::Deserialize(_))));
    let wrong = xml_response(&member("comments", "<string>wrong</string>"));
    let mock = xml(200, &wrong, 1).await;
    assert!(test_client_hybrid(&mock.uri())
        .get_comments_since(42, Some(SINCE))
        .await
        .unwrap()
        .is_empty());
    for empty in ["<array/>", "<array></array>", "<array><data/></array>"] {
        let body = xml_response(&member("comments", empty));
        let mock = xml(200, &body, 0).await;
        assert!(test_client_xmlrpc(&mock.uri())
            .get_comments_since(42, Some(SINCE))
            .await
            .unwrap()
            .is_empty());
        let mock = xml(200, &body, 0).await;
        assert!(test_client_hybrid(&mock.uri())
            .collision_comments(42, SINCE)
            .await
            .unwrap()
            .is_empty());
    }
}

fn xml_row(fields: &str) -> String {
    format!("<value><struct>{fields}</struct></value>")
}

fn xml_rows(rows: &str) -> String {
    xml_response(&member(
        "comments",
        &format!("<array><data>{rows}</data></array>"),
    ))
}

#[tokio::test]
async fn collision_xml_comments() {
    let id = member("id", "<int>7</int>");
    let who = member("creator", "<string>a</string>");
    let text = member("text", PRIVATE);
    let when = member(
        "creation_time",
        "<dateTime.iso8601>20260630T23:59:60</dateTime.iso8601>",
    );
    let fields = format!("{id}{who}{text}{when}");
    let row = xml_row(&fields);
    let empty = member("comments", "<array/>");
    for extra in ["<int>43</int>", "<int>-1</int>", "<string>42</string>"] {
        let parent = member("bug_id", extra);
        reject_xml(&xml_rows(&xml_row(&format!("{fields}{parent}")))).await;
    }
    for bad in [
        xml_response(""),
        xml_rows(&row).replace(
            "<member><name>bugs</name>",
            &format!("{empty}<member><name>bugs</name>"),
        ),
        xml_response(&format!("{empty}{empty}")),
        xml_response(&member("comments", "<array><unexpected/></array>")),
        xml_response(&member("comments", "<string>wrong</string>")),
        xml_rows("<value><struct/></value>"),
        xml_rows("<value><int>1</int></value>"),
        xml_rows(&format!("{row}{row}")),
        xml_rows(&xml_row(&format!("{id}{fields}"))),
        xml_rows(&row.replace("7</int>", "0</int>")),
        xml_rows(&row.replace("a</string>", "  </string>")),
        xml_rows(&row.replace("a</string>", "</string>")),
        xml_rows(&row.replace("23:59:60", "12:00:60")),
        xml_rows(&row).replace(">42<", ">41<"),
        xml_rows(&row).replace("</param>", "</param><param/>"),
        format!("{}<extra/>", xml_rows(&row)),
    ] {
        reject_xml(&bad).await;
    }
    let parent = member("bug_id", "<int>42</int>");
    let naive = member("creation_time", "<string>2026-06-30T23:59:60</string>");
    for valid in [row, xml_row(&format!("{id}{parent}{who}{naive}"))] {
        let mock = xml(200, &xml_rows(&valid), 0).await;
        let result = test_client_hybrid(&mock.uri())
            .collision_comments(42, SINCE)
            .await
            .unwrap();
        assert_eq!(result[0].id, 7);
        assert_eq!(result[0].creation_time.as_deref(), Some(LEAP));
        assert_eq!(result[0].text, None);
    }
}

async fn reject_xml(body: &str) {
    let mock = xml(200, body, 0).await;
    assert!(
        test_client_hybrid(&mock.uri())
            .collision_comments(42, SINCE)
            .await
            .is_err(),
        "{body}"
    );
}

#[tokio::test]
async fn collision_errors() {
    let refusal = r#"{"error":true,"code":102,"message":"denied","comments":[]}"#;
    for status in [200, 403] {
        let mock = rest("comment", status, refusal).await;
        let err = test_client(&mock.uri())
            .collision_comments(42, SINCE)
            .await
            .unwrap_err();
        assert_eq!(err.api_code(), Some(102));
        assert!(err.to_string().contains("denied"));
    }
    let fault = "<methodResponse><fault><value><struct>
    <member><name>faultCode</name><value><int>102</int></value></member>
    <member><name>faultString</name><value>denied</value></member>
    </struct></value></fault></methodResponse>";
    let mock = xml(200, fault, 0).await;
    let error = test_client_hybrid(&mock.uri())
        .collision_comments(42, SINCE)
        .await
        .unwrap_err();
    assert_eq!(error.api_code(), Some(102));
    assert!(error.to_string().contains("denied"));
    let mock = xml(502, PRIVATE, 1).await;
    assert!(test_client_hybrid(&mock.uri())
        .collision_comments(42, SINCE)
        .await
        .unwrap()
        .is_empty());

    for status in [206, 300] {
        let mock = xml(status, &xml_rows(""), 0).await;
        let err = test_client_xmlrpc(&mock.uri())
            .collision_comments(42, SINCE)
            .await
            .unwrap_err();
        assert_eq!(err.http_status(), Some(status));
        let mock = rest("history", status, &history(&json!([])).to_string()).await;
        let err = test_client(&mock.uri())
            .collision_history(42, SINCE)
            .await
            .unwrap_err();
        assert_eq!(err.http_status(), Some(status));
    }
}

#[tokio::test]
async fn collision_private_diagnostics() {
    let positional = json!([true, 102, PRIVATE]).to_string();
    let invalid = json!({"comments":[{"text":PRIVATE}]}).to_string();
    let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::TRACE);
    for (status, body) in [
        (403, positional.as_str()),
        (400, PRIVATE),
        (200, invalid.as_str()),
    ] {
        let mock = rest("comment", status, body).await;
        let err = test_client(&mock.uri())
            .collision_comments(42, SINCE)
            .await
            .unwrap_err();
        assert!(!format!("{err:?}").contains(PRIVATE));
        assert!(!capture.output().contains(PRIVATE));
    }
    for (status, body) in [(403, PRIVATE), (200, "<private-comment-marker/>")] {
        let mock = xml(status, body, 0).await;
        let err = test_client_xmlrpc(&mock.uri())
            .collision_comments(42, SINCE)
            .await
            .unwrap_err();
        assert!(!format!("{err:?}").contains(PRIVATE));
        assert!(!capture.output().contains(PRIVATE));
    }
}

#[tokio::test]
async fn collision_alternate_auth_preserves_named_errors_only() {
    let positional = json!([true, 102, PRIVATE]);
    let denied = json!({"error":true,"code":102,"message":"denied"});
    let login = json!({"error":true,"code":410,"message":"login required"});
    for (body, alternate, code, status, message) in [
        (&positional, &Value::Null, None, 401, ""),
        (&denied, &Value::Null, Some(102), 401, "denied"),
        (&login, &positional, Some(410), 401, "login required"),
        (&login, &denied, Some(102), 403, "denied"),
    ] {
        let mock = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(401).set_body_json(body))
            .up_to_n_times(1)
            .expect(1)
            .mount(&mock)
            .await;
        Mock::given(method("GET"))
            .and(header(AUTH_HEADER_NAME, "test-key"))
            .respond_with(ResponseTemplate::new(403).set_body_json(alternate))
            .mount(&mock)
            .await;
        let error = test_client_with_rest_alternate(&mock.uri())
            .collision_comments(42, SINCE)
            .await
            .unwrap_err();
        assert!(!format!("{error:?}").contains(PRIVATE));
        assert_eq!(error.api_code(), code);
        assert_eq!(error.http_status(), Some(status));
        assert!(error.to_string().contains(message));
    }
}

#[tokio::test]
async fn collision_comment_visibility() {
    let mock = MockServer::start().await;
    Mock::given(path("/rest/bug/42/comment"))
        .respond_with(|request: &wiremock::Request| {
            let mut rows = vec![json!({"id":1,"creator":"a","creation_time":LEAP})];
            if request.headers.contains_key(AUTH_HEADER_NAME) {
                rows.push(comment());
            }
            ResponseTemplate::new(200).set_body_json(json!({"comments":rows}))
        })
        .expect(2)
        .mount(&mock)
        .await;
    let public = test_client_anon(&mock.uri())
        .collision_comments(42, SINCE)
        .await
        .unwrap();
    assert_eq!(public.len(), 1);
    assert_eq!(public[0].id, 1);
    let all = test_client(&mock.uri())
        .collision_comments(42, SINCE)
        .await
        .unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all[1].is_private, Some(true));
    assert_eq!(all[1].text, None);
}
