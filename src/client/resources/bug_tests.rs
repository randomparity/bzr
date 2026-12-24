#![expect(clippy::unwrap_used)]

use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::client::test_helpers::{
    test_client, test_client_hybrid, test_client_with_rest_alternate,
};
use crate::types::bug::NormalizedBugSearch;

#[tokio::test]
async fn qa_contact_projection_default_rest_reads_request_and_preserve_contact() {
    let mock = MockServer::start().await;
    for endpoint in ["/rest/bug/42", "/rest/bug"] {
        Mock::given(method("GET"))
            .and(path(endpoint))
            .and(|request: &wiremock::Request| {
                request.url.query_pairs().any(|(key, value)| {
                    key == "include_fields" && value.split(',').any(|f| f == "qa_contact")
                })
            })
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "bugs": [{"id": 42, "qa_contact": "qa@example.com"}]
            })))
            .expect(1)
            .mount(&mock)
            .await;
    }
    let client = test_client(&mock.uri());
    let bug = client.get_bug("42", None, None).await.unwrap();
    assert_eq!(
        serde_json::to_value(bug).unwrap()["qa_contact"],
        "qa@example.com"
    );
    let bugs = client.search_bugs(&SearchParams::default()).await.unwrap();
    assert_eq!(
        serde_json::to_value(&bugs[0]).unwrap()["qa_contact"],
        "qa@example.com"
    );
}

#[tokio::test]
async fn get_bug_history_returns_entries() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42/history"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{
                "id": 42,
                "alias": [],
                "history": [
                    {
                        "who": "alice@example.com",
                        "when": "2025-01-15T10:30:00Z",
                        "changes": [
                            {
                                "field_name": "status",
                                "removed": "NEW",
                                "added": "ASSIGNED"
                            },
                            {
                                "field_name": "assigned_to",
                                "removed": "",
                                "added": "alice@example.com"
                            }
                        ]
                    },
                    {
                        "who": "bob@example.com",
                        "when": "2025-01-16T14:00:00Z",
                        "changes": [
                            {
                                "field_name": "status",
                                "removed": "ASSIGNED",
                                "added": "RESOLVED"
                            }
                        ]
                    }
                ]
            }]
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let history = client.get_bug_history_since(42, None).await.unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].who, "alice@example.com");
    assert_eq!(history[0].changes.len(), 2);
    assert_eq!(history[0].changes[0].field_name, "status");
    assert_eq!(history[0].changes[0].removed.as_deref(), Some("NEW"));
    assert_eq!(history[0].changes[0].added.as_deref(), Some("ASSIGNED"));
    assert_eq!(history[1].changes.len(), 1);
}

#[tokio::test]
async fn get_bug_history_empty() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/99/history"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 99, "alias": [], "history": []}]
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let history = client.get_bug_history_since(99, None).await.unwrap();
    assert!(history.is_empty());
}

#[tokio::test]
async fn get_bug_history_checks_the_returned_identity() {
    let mock = MockServer::start().await;
    for (id, bugs) in [
        (41, serde_json::json!([])),
        (42, serde_json::json!([{"id": 7, "history": []}])),
        (43, serde_json::json!([{"history": []}])),
    ] {
        Mock::given(method("GET"))
            .and(path(format!("/rest/bug/{id}/history")))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({ "bugs": bugs })),
            )
            .mount(&mock)
            .await;
    }

    let client = test_client(&mock.uri());
    let missing = client.get_bug_history_since(41, None).await.unwrap_err();
    assert_eq!(missing.exit_code(), 2, "{missing}");
    let mismatched = client.get_bug_history_since(42, None).await.unwrap_err();
    assert_eq!(mismatched.exit_code(), 10, "{mismatched}");
    // No `id` cannot contradict the one bug the request named.
    assert!(client.get_bug_history_since(43, None).await.is_ok());
}

#[tokio::test]
async fn get_bug_history_with_attachment_id() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/10/history"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{
                "id": 10,
                "alias": [],
                "history": [{
                    "who": "carol@example.com",
                    "when": "2025-02-01T09:00:00Z",
                    "changes": [{
                        "field_name": "attachments.isobsolete",
                        "removed": "0",
                        "added": "1",
                        "attachment_id": 555
                    }]
                }]
            }]
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let history = client.get_bug_history_since(10, None).await.unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].changes[0].attachment_id, Some(555));
}

#[tokio::test]
async fn get_bug_history_since_filters_by_date() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42/history"))
        .and(query_param("new_since", "2025-06-01T00:00:00Z"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{
                "id": 42,
                "alias": [],
                "history": [{
                    "who": "alice@example.com",
                    "when": "2025-06-15T10:00:00Z",
                    "changes": [{"field_name": "status", "removed": "NEW", "added": "ASSIGNED"}]
                }]
            }]
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let history = client
        .get_bug_history_since(42, Some("2025-06-01T00:00:00Z"))
        .await
        .unwrap();
    assert_eq!(history.len(), 1);
}

#[tokio::test]
async fn get_bug_passes_params() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .and(query_param("include_fields", "id,summary"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            serde_json::json!({"bugs": [{"id": 1, "summary": "test", "status": "NEW"}]}),
        ))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let bug = client.get_bug("1", Some("id,summary"), None).await.unwrap();
    assert_eq!(bug.id, 1);
}

#[tokio::test]
async fn get_bug_default_fields_include_bug_json_fields() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .and(query_param(
            "include_fields",
            "id,summary,status,resolution,dupe_of,product,component,version,assigned_to,qa_contact,priority,severity,creation_time,last_change_time,creator,url,whiteboard,keywords,alias,see_also,blocks,depends_on,cc,op_sys,platform,deadline,target_milestone,groups,estimated_time,remaining_time,flags",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            serde_json::json!({"bugs": [{"id": 1, "summary": "test", "status": "NEW"}]}),
        ))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let bug = client.get_bug("1", None, None).await.unwrap();

    assert_eq!(bug.id, 1);
}

#[tokio::test]
async fn get_bug_alias_parse_error_uses_lookup_label() {
    use crate::client::test_helpers::test_client_anon;

    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/diagnosticMarker"))
        .respond_with(ResponseTemplate::new(200).set_body_string("malformed JSON"))
        .expect(1)
        .mount(&mock)
        .await;
    let error = test_client_anon(&mock.uri())
        .get_bug("diagnosticMarker", None, None)
        .await
        .unwrap_err();
    assert_eq!(error.error_type(), "deserialize");
    let message = error.to_string();
    assert!(message.contains("REST bug lookup"));
    assert!(!message.contains("diagnosticMarker"));
}

#[tokio::test]
async fn get_bug_alias_auth_retry_keeps_lookup_label() {
    use wiremock::matchers::header_exists;

    let mock = MockServer::start().await;
    Mock::given(header_exists(crate::bugzilla_auth::AUTH_HEADER_NAME))
        .and(path("/rest/bug/diagnosticMarker"))
        .respond_with(ResponseTemplate::new(200).set_body_string("malformed JSON"))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(query_param(
        crate::bugzilla_auth::AUTH_QUERY_PARAM,
        "test-key",
    ))
    .and(path("/rest/bug/diagnosticMarker"))
    .respond_with(ResponseTemplate::new(401))
    .expect(1)
    .mount(&mock)
    .await;
    let error = test_client_with_rest_alternate(&mock.uri())
        .get_bug("diagnosticMarker", None, None)
        .await
        .unwrap_err();
    assert_eq!(error.error_type(), "deserialize");
    assert!(error.to_string().contains("REST bug lookup"));
    assert!(!error.to_string().contains("diagnosticMarker"));
}

#[tokio::test]
async fn get_bug_alias_transport_error_omits_request_url() {
    use crate::client::test_helpers::test_client_anon;

    for endpoint in ["/rest/bug/diagnosticMarker", "/rest/bug"] {
        let mock = MockServer::start().await;
        if endpoint == "/rest/bug" {
            Mock::given(path("/rest/bug/diagnosticMarker"))
                .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "error": true, "code": BUGZILLA_INTERNAL_ERROR, "message": "retry lookup"
                })))
                .expect(1)
                .mount(&mock)
                .await;
        }
        Mock::given(method("GET"))
            .and(path(endpoint))
            .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(10)))
            .expect(1)
            .mount(&mock)
            .await;
        let mut client = test_client_anon(&mock.uri());
        client.http = reqwest::Client::builder()
            .timeout(Duration::from_secs(1))
            .build()
            .unwrap();
        let error = client
            .get_bug("diagnosticMarker", None, None)
            .await
            .unwrap_err();
        assert!(
            matches!(error.underlying(), BzrError::Http(e) if e.is_timeout() && e.url().is_none())
        );
        assert!(!error.to_string().contains("diagnosticMarker"));
    }
}

#[tokio::test]
async fn get_bug_rejects_dot_aliases_before_rest_or_hybrid_requests() {
    let mock = MockServer::start().await;
    for client in [test_client(&mock.uri()), test_client_hybrid(&mock.uri())] {
        for alias in [".", ".."] {
            let error = client.get_bug(alias, None, None).await.unwrap_err();
            assert_eq!(error.error_type(), "input");
            let detail = error.structured_detail();
            assert_eq!(detail["field"], "id");
            assert_eq!(detail["value"], alias);
        }
    }
    assert!(mock.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn get_bug_xmlrpc_preserves_dot_aliases() {
    use crate::client::test_helpers::test_client_xmlrpc;
    use wiremock::matchers::body_string_contains;

    let mock = MockServer::start().await;
    let client = test_client_xmlrpc(&mock.uri());
    for alias in [".", ".."] {
        let ids = format!("<name>ids</name><value><array><data><value><string>{alias}</string>");
        Mock::given(method("POST"))
            .and(path("/xmlrpc.cgi"))
            .and(body_string_contains("<methodName>Bug.get</methodName>"))
            .and(body_string_contains(ids))
            .respond_with(ResponseTemplate::new(200).set_body_string(xmlrpc_bug_response(42, "x")))
            .expect(1)
            .mount(&mock)
            .await;
        assert_eq!(client.get_bug(alias, None, None).await.unwrap().id, 42);
    }
}

#[tokio::test]
async fn get_bug_falls_back_on_100500() {
    for (status, alias, endpoint) in [
        (200, "release-2.1", "/rest/bug/release%2D2%2E1"),
        (500, "May/June? #1", "/rest/bug/May%2FJune%3F%20%231"),
    ] {
        let mock = MockServer::start().await;

        // Direct endpoint returns 100500 (server extension crash)
        Mock::given(method("GET"))
            .and(path(endpoint))
            .and(query_param("include_fields", "id,summary,status"))
            .and(query_param("exclude_fields", "description"))
            .respond_with(
                ResponseTemplate::new(status).set_body_json(serde_json::json!({
                    "error": true,
                    "code": BUGZILLA_INTERNAL_ERROR,
                    "message": "Extension crash"
                })),
            )
            .expect(1)
            .mount(&mock)
            .await;

        // Search endpoint returns the bug successfully
        Mock::given(method("GET"))
            .and(path("/rest/bug"))
            .and(query_param("id", alias))
            .and(query_param("include_fields", "id,summary,status"))
            .and(query_param("exclude_fields", "description"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "bugs": [{"id": 99, "summary": "fallback bug", "status": "NEW"}]
            })))
            .expect(1)
            .mount(&mock)
            .await;

        let client = test_client(&mock.uri());
        let bug = client
            .get_bug(alias, Some("id,summary,status"), Some("description"))
            .await
            .unwrap();
        assert_eq!(bug.id, 99);
        assert_eq!(bug.summary.as_deref(), Some("fallback bug"));
    }
}

#[tokio::test]
async fn search_bugs_sends_option_fields() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("cc", "user@example.com"))
        .and(query_param("alias", "my-alias"))
        .and(query_param("summary", "crash"))
        .and(query_param("limit", "25"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": []
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        cc: Some("user@example.com".into()),
        alias: Some("my-alias".into()),
        summary: Some("crash".into()),
        limit: Some(25),
        ..Default::default()
    };
    let bugs = client.search_bugs(&params).await.unwrap();
    assert!(bugs.is_empty());
}

#[tokio::test]
async fn search_bugs_sends_product_filter() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("product", "Product"))
        .and(query_param("limit", "50"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{
                "id": 217_630,
                "summary": "Test bug",
                "status": "WORKING",
                "product": "Product",
                "component": "Triage",
                "assigned_to": "test@example.com",
                "priority": "P1",
                "severity": "high",
                "creation_time": "2026-03-09T09:33:08Z",
                "last_change_time": "2026-03-18T05:49:05Z"
            }]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        product: vec!["Product".into()],
        limit: Some(50),
        ..Default::default()
    };
    let bugs = client.search_bugs(&params).await.unwrap();
    assert_eq!(bugs.len(), 1);
    assert_eq!(bugs[0].id, 217_630);
}

use crate::test_helpers::xmlrpc_bug_response;

#[tokio::test]
async fn hybrid_search_rest_has_results_no_xmlrpc_call() {
    let mock = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 1, "summary": "REST bug", "status": "NEW"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&mock)
        .await;

    let client = test_client_hybrid(&mock.uri());
    let params = SearchParams {
        product: vec!["P".into()],
        ..Default::default()
    };
    let bugs = client.search_bugs(&params).await.unwrap();
    assert_eq!(bugs.len(), 1);
    assert_eq!(bugs[0].summary.as_deref(), Some("REST bug"));
}

#[tokio::test]
async fn hybrid_search_rest_empty_with_filters_falls_back_to_xmlrpc() {
    let mock = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string(xmlrpc_bug_response(99, "XML-RPC bug")),
        )
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client_hybrid(&mock.uri());
    let params = SearchParams {
        product: vec!["P".into()],
        ..Default::default()
    };
    let bugs = client.search_bugs(&params).await.unwrap();
    assert_eq!(bugs.len(), 1);
    assert_eq!(bugs[0].id, 99);
    assert_eq!(bugs[0].summary.as_deref(), Some("XML-RPC bug"));
}

#[tokio::test]
async fn hybrid_search_rest_empty_with_quicksearch_only_no_fallback() {
    // Regression: issue #152. An empty quicksearch result stays authoritative.
    // Besides risking unrelated results (#1105), an XML-RPC retry can hang for
    // the full request timeout on servers with slow XML-RPC.
    let mock = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("quicksearch", "anything"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&mock)
        .await;

    let client = test_client_hybrid(&mock.uri());
    let params = SearchParams {
        quicksearch: Some("anything".into()),
        ..Default::default()
    };
    let bugs = client.search_bugs(&params).await.unwrap();
    assert!(bugs.is_empty());
}

#[tokio::test]
async fn hybrid_search_rest_empty_with_summary_only_no_fallback() {
    let mock = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("summary", "kernel panic"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&mock)
        .await;

    let client = test_client_hybrid(&mock.uri());
    let params = SearchParams {
        summary: Some("kernel panic".into()),
        ..Default::default()
    };
    let bugs = client.search_bugs(&params).await.unwrap();
    assert!(bugs.is_empty());
}

#[tokio::test]
async fn hybrid_search_xmlrpc_fallback_timeout_returns_empty_rest_result() {
    // Regression: issue #152. When the structured-filter empty-fallback fires
    // but XML-RPC takes too long, we cap the wait and fall back to the empty
    // REST result rather than hanging the user.
    let mock = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;

    // XML-RPC mock that doesn't respond before the test cap fires.
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string(xmlrpc_bug_response(42, "would-be-result"))
                .set_delay(std::time::Duration::from_secs(10)),
        )
        .mount(&mock)
        .await;

    let client = test_client_hybrid(&mock.uri());
    let params = SearchParams {
        product: vec!["P".into()],
        ..Default::default()
    };

    let start = std::time::Instant::now();
    let bugs = client
        .search_bugs_hybrid(
            &NormalizedBugSearch::new(&params).unwrap(),
            std::time::Duration::from_millis(200),
        )
        .await
        .unwrap();
    let elapsed = start.elapsed();

    assert!(bugs.is_empty(), "expected empty REST fallback");
    assert!(
        elapsed < std::time::Duration::from_secs(2),
        "fallback cap did not fire in time: elapsed={elapsed:?}"
    );
}

#[tokio::test]
async fn hybrid_search_rest_empty_without_filters_no_fallback() {
    let mock = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&mock)
        .await;

    let client = test_client_hybrid(&mock.uri());
    let params = SearchParams::default();
    let bugs = client.search_bugs(&params).await.unwrap();
    assert!(bugs.is_empty());
}

#[tokio::test]
async fn hybrid_get_bug_rest_500_falls_back_to_xmlrpc() {
    let mock = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/42"))
        .respond_with(ResponseTemplate::new(500).set_body_string("error"))
        .mount(&mock)
        .await;

    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string(xmlrpc_bug_response(42, "XML-RPC result")),
        )
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client_hybrid(&mock.uri());
    let bug = client.get_bug("42", None, None).await.unwrap();
    assert_eq!(bug.id, 42);
    assert_eq!(bug.summary.as_deref(), Some("XML-RPC result"));
}

#[tokio::test]
async fn hybrid_get_bug_rest_401_does_not_fall_back() {
    let mock = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/42"))
        .respond_with(ResponseTemplate::new(401).set_body_json(serde_json::json!({
            "error": true,
            "code": 102,
            "message": "Invalid API key"
        })))
        .mount(&mock)
        .await;

    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&mock)
        .await;

    let client = test_client_hybrid(&mock.uri());
    let err = client.get_bug("42", None, None).await.unwrap_err();
    assert!(
        err.to_string().contains("Invalid API key"),
        "should propagate auth error, got: {err}"
    );
}

#[tokio::test]
async fn search_bugs_multi_value_sends_repeated_params() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("status", "NEW"))
        .and(query_param("status", "ASSIGNED"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 1, "summary": "Bug 1", "status": "NEW"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        status: vec!["NEW".into(), "ASSIGNED".into()],
        ..Default::default()
    };
    let bugs = client.search_bugs(&params).await.unwrap();
    assert_eq!(bugs.len(), 1);
}

#[tokio::test]
async fn search_bugs_negation_sends_boolean_chart() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("f1", "bug_status"))
        .and(query_param("o1", "notequals"))
        .and(query_param("v1", "CLOSED"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 2, "summary": "Open bug", "status": "NEW"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        status: vec!["!CLOSED".into()],
        ..Default::default()
    };
    let bugs = client.search_bugs(&params).await.unwrap();
    assert_eq!(bugs.len(), 1);
}

#[tokio::test]
async fn search_bugs_explicit_match_type_sends_boolean_chart() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("f1", "status_whiteboard"))
        .and(query_param("o1", "equals"))
        .and(query_param("v1", "exact"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 2, "summary": "Exact", "status": "NEW"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        whiteboard: vec!["exact".into()],
        whiteboard_type: Some(crate::types::bug::MatchType::Equals),
        ..Default::default()
    };
    assert_eq!(client.search_bugs(&params).await.unwrap().len(), 1);
}

#[tokio::test]
async fn search_bugs_rejects_negation_with_explicit_match_type_before_request() {
    let mock = MockServer::start().await;
    let client = test_client(&mock.uri());
    let params = SearchParams {
        whiteboard: vec!["!exact".into()],
        whiteboard_type: Some(crate::types::bug::MatchType::Equals),
        ..Default::default()
    };

    let err = client.search_bugs(&params).await.unwrap_err();
    assert!(matches!(err.underlying(), BzrError::InputValidation { .. }));
    assert!(err.to_string().contains("--status-whiteboard-type"));
    assert!(mock.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn search_bugs_mixed_positive_and_negated() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("status", "NEW"))
        .and(query_param("f1", "bug_severity"))
        .and(query_param("o1", "notequals"))
        .and(query_param("v1", "enhancement"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 3, "summary": "Real bug", "status": "NEW"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        status: vec!["NEW".into()],
        severity: vec!["!enhancement".into()],
        ..Default::default()
    };
    let bugs = client.search_bugs(&params).await.unwrap();
    assert_eq!(bugs.len(), 1);
}

#[tokio::test]
async fn search_bugs_negations_in_two_fields_use_distinct_indices() {
    // Two negated values across different fields must produce
    // f1/o1/v1 and f2/o2/v2 — not collide on the same index.
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("f1", "bug_status"))
        .and(query_param("o1", "notequals"))
        .and(query_param("v1", "CLOSED"))
        .and(query_param("f2", "bug_severity"))
        .and(query_param("o2", "notequals"))
        .and(query_param("v2", "enhancement"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        status: vec!["!CLOSED".into()],
        severity: vec!["!enhancement".into()],
        ..Default::default()
    };
    client.search_bugs(&params).await.unwrap();
}

#[tokio::test]
async fn hybrid_search_bugs_with_raw_params_does_not_xmlrpc_fallback() {
    // Raw boolean chart params require REST and bypass the Hybrid
    // mode's empty-results XML-RPC retry: an empty REST result must
    // be returned as-is, not masked by a successful XML-RPC retry.
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .mount(&mock)
        .await;
    // If the Hybrid arm were entered, it would see an empty result
    // with active filters and retry via XML-RPC, returning this
    // non-empty list and breaking the assertion below.
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string(xmlrpc_bug_response(99, "xmlrpc-only")),
        )
        .mount(&mock)
        .await;

    let client = test_client_hybrid(&mock.uri());
    let params = SearchParams {
        raw_params: vec![
            ("f1".into(), "qa_contact".into()),
            ("o1".into(), "equals".into()),
            ("v1".into(), "user@example.com".into()),
        ],
        ..Default::default()
    };
    let bugs = client.search_bugs(&params).await.unwrap();
    assert!(
        bugs.is_empty(),
        "expected empty REST result, not XML-RPC fallback; got {bugs:?}"
    );
}

#[tokio::test]
async fn hybrid_get_bug_falls_back_on_residual_100500_error() {
    // The Hybrid arm catches a residual 100500 from get_bug_rest's
    // own retry chain (direct → search) and retries on XML-RPC.
    let mock = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/42"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "error": true,
            "code": BUGZILLA_INTERNAL_ERROR,
            "message": "Extension crash"
        })))
        .mount(&mock)
        .await;

    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("id", "42"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "error": true,
            "code": BUGZILLA_INTERNAL_ERROR,
            "message": "Extension crash"
        })))
        .mount(&mock)
        .await;

    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string(xmlrpc_bug_response(42, "recovered via xmlrpc")),
        )
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client_hybrid(&mock.uri());
    let bug = client.get_bug("42", None, None).await.unwrap();
    assert_eq!(bug.id, 42);
    assert_eq!(bug.summary.as_deref(), Some("recovered via xmlrpc"));
}

#[tokio::test]
async fn search_bugs_rejects_negated_plus_raw_boolean_chart() {
    let mock = MockServer::start().await;
    let client = test_client(&mock.uri());
    let params = SearchParams {
        status: vec!["!CLOSED".into()],
        raw_params: vec![
            ("f1".into(), "qa_contact".into()),
            ("o1".into(), "equals".into()),
            ("v1".into(), "user@example.com".into()),
        ],
        ..Default::default()
    };
    let result = client.search_bugs(&params).await;
    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(
        err.to_string().contains("cannot combine negated filters"),
        "unexpected error: {err}"
    );
}

#[tokio::test]
async fn search_bugs_all_fields_reach_server() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("product", "Firefox"))
        .and(query_param("component", "General"))
        .and(query_param("status", "NEW"))
        .and(query_param("assigned_to", "dev@test.com"))
        .and(query_param("creator", "reporter@test.com"))
        .and(query_param("priority", "P1"))
        .and(query_param("severity", "major"))
        .and(query_param("cc", "watcher@test.com"))
        .and(query_param("alias", "my-bug"))
        .and(query_param("id", "42"))
        .and(query_param("limit", "10"))
        .and(query_param("summary", "crash"))
        .and(query_param("quicksearch", "qs-term"))
        .and(query_param("include_fields", "id,summary"))
        .and(query_param("exclude_fields", "cc"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 42, "summary": "crash", "status": "NEW"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        product: vec!["Firefox".into()],
        component: vec!["General".into()],
        status: vec!["NEW".into()],
        assigned_to: vec!["dev@test.com".into()],
        creator: vec!["reporter@test.com".into()],
        priority: vec!["P1".into()],
        severity: vec!["major".into()],
        cc: Some("watcher@test.com".into()),
        alias: Some("my-bug".into()),
        id: vec![42],
        limit: Some(10),
        summary: Some("crash".into()),
        quicksearch: Some("qs-term".into()),
        include_fields: Some("id,summary".into()),
        exclude_fields: Some("cc".into()),
        ..Default::default()
    };
    let bugs = client.search_bugs(&params).await.unwrap();
    assert_eq!(bugs.len(), 1);
}

#[tokio::test]
async fn search_bugs_sends_creation_time_query_param() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("creation_time", "2026-04-01T00:00:00Z"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        creation_time: Some("2026-04-01T00:00:00Z".into()),
        ..Default::default()
    };
    let bugs = client.search_bugs(&params).await.unwrap();
    assert!(bugs.is_empty());
}

#[tokio::test]
async fn search_bugs_sends_last_change_time_query_param() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("last_change_time", "2026-04-15T00:00:00Z"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        last_change_time: Some("2026-04-15T00:00:00Z".into()),
        ..Default::default()
    };
    let bugs = client.search_bugs(&params).await.unwrap();
    assert!(bugs.is_empty());
}

#[tokio::test]
async fn search_bugs_sends_whiteboard_query_param() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("whiteboard", "needs-review"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        whiteboard: vec!["needs-review".into()],
        ..Default::default()
    };
    let bugs = client.search_bugs(&params).await.unwrap();
    assert!(bugs.is_empty());
}

#[tokio::test]
async fn search_bugs_sends_target_milestone_query_param() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("target_milestone", "5.0"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        target_milestone: vec!["5.0".into()],
        ..Default::default()
    };
    let bugs = client.search_bugs(&params).await.unwrap();
    assert!(bugs.is_empty());
}

#[tokio::test]
async fn search_bugs_sends_version_query_param() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("version", "9.4"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        version: vec!["9.4".into()],
        ..Default::default()
    };
    let bugs = client.search_bugs(&params).await.unwrap();
    assert!(bugs.is_empty());
}

#[tokio::test]
async fn search_bugs_sends_op_sys_query_param() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("op_sys", "Linux"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        op_sys: vec!["Linux".into()],
        ..Default::default()
    };
    let bugs = client.search_bugs(&params).await.unwrap();
    assert!(bugs.is_empty());
}

#[tokio::test]
async fn search_bugs_sends_platform_query_param() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("platform", "x86_64"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        platform: vec!["x86_64".into()],
        ..Default::default()
    };
    let bugs = client.search_bugs(&params).await.unwrap();
    assert!(bugs.is_empty());
}

#[tokio::test]
async fn search_bugs_sends_resolution_query_param() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("resolution", "FIXED"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        resolution: vec!["FIXED".into()],
        ..Default::default()
    };
    let bugs = client.search_bugs(&params).await.unwrap();
    assert!(bugs.is_empty());
}

#[tokio::test]
async fn search_bugs_sends_qa_contact_query_param() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("qa_contact", "qa@example.com"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        qa_contact: vec!["qa@example.com".into()],
        ..Default::default()
    };
    let bugs = client.search_bugs(&params).await.unwrap();
    assert!(bugs.is_empty());
}

#[tokio::test]
async fn search_bugs_sends_url_query_param() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("url", "github.com/foo"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        url: vec!["github.com/foo".into()],
        ..Default::default()
    };
    let bugs = client.search_bugs(&params).await.unwrap();
    assert!(bugs.is_empty());
}

#[tokio::test]
async fn search_bugs_negation_resolution_uses_notequals() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("f1", "resolution"))
        .and(query_param("o1", "notequals"))
        .and(query_param("v1", "FIXED"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        resolution: vec!["!FIXED".into()],
        ..Default::default()
    };
    client.search_bugs(&params).await.unwrap();
}

#[tokio::test]
async fn search_bugs_role_negations_use_nowordssubstr() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("f1", "assigned_to"))
        .and(query_param("o1", "nowordssubstr"))
        .and(query_param("v1", "alice"))
        .and(query_param("f2", "reporter"))
        .and(query_param("o2", "nowordssubstr"))
        .and(query_param("v2", "bob"))
        .and(query_param("f3", "qa_contact"))
        .and(query_param("o3", "nowordssubstr"))
        .and(query_param("v3", "carol"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        assigned_to: vec!["!alice".into()],
        creator: vec!["!bob".into()],
        qa_contact: vec!["!carol".into()],
        ..Default::default()
    };
    client.search_bugs(&params).await.unwrap();
}

#[tokio::test]
async fn search_bugs_rejects_invalid_filters_before_any_request_in_every_api_mode() {
    let clients: [fn(&str) -> BugzillaClient; 3] = [
        test_client,
        crate::client::test_helpers::test_client_xmlrpc,
        test_client_hybrid,
    ];
    for make_client in clients {
        for params in [
            SearchParams {
                assigned_to: vec!["!".into()],
                ..Default::default()
            },
            SearchParams {
                creator: vec!["! , \t".into()],
                ..Default::default()
            },
            SearchParams {
                qa_contact: vec!["! ,,".into()],
                ..Default::default()
            },
            SearchParams {
                whiteboard: vec!["!exact".into()],
                whiteboard_type: Some(crate::types::bug::MatchType::Equals),
                ..Default::default()
            },
        ] {
            let mock = MockServer::start().await;
            let client = make_client(&mock.uri());
            let err = client.search_bugs(&params).await.unwrap_err();
            assert!(matches!(err.underlying(), BzrError::InputValidation { .. }));
            assert!(mock.received_requests().await.unwrap().is_empty());
        }
    }
}

#[tokio::test]
async fn search_bugs_negation_whiteboard_uses_notsubstring() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("f1", "status_whiteboard"))
        .and(query_param("o1", "notsubstring"))
        .and(query_param("v1", "wip"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        whiteboard: vec!["!wip".into()],
        ..Default::default()
    };
    client.search_bugs(&params).await.unwrap();
}

#[tokio::test]
async fn search_bugs_negation_url_uses_notsubstring() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("f1", "bug_file_loc"))
        .and(query_param("o1", "notsubstring"))
        .and(query_param("v1", "github.com"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        url: vec!["!github.com".into()],
        ..Default::default()
    };
    client.search_bugs(&params).await.unwrap();
}

// ── F1: id is always fetched at the client entry points ──────────

#[tokio::test]
async fn search_bugs_prepends_id_to_idless_include_fields() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("include_fields", "id,summary,status"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 7, "summary": "s", "status": "NEW"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        include_fields: Some("summary,status".into()),
        ..Default::default()
    };
    let bugs = client.search_bugs(&params).await.unwrap();
    assert_eq!(bugs.len(), 1);
}

#[tokio::test]
async fn search_bugs_strips_id_from_exclude_fields() {
    use wiremock::matchers::query_param_is_missing;
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param_is_missing("exclude_fields"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        exclude_fields: Some("id".into()),
        ..Default::default()
    };
    client.search_bugs(&params).await.unwrap();
}

#[tokio::test]
async fn get_bug_prepends_id_to_idless_include_fields() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .and(query_param("include_fields", "id,summary,status"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            serde_json::json!({"bugs": [{"id": 1, "summary": "test", "status": "NEW"}]}),
        ))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let bug = client
        .get_bug("1", Some("summary,status"), None)
        .await
        .unwrap();
    assert_eq!(bug.id, 1);
}

#[tokio::test]
async fn xmlrpc_get_bug_forwards_idless_include_fields() {
    use crate::client::test_helpers::test_client_xmlrpc;
    use wiremock::matchers::body_string_contains;

    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .and(body_string_contains("<methodName>Bug.get</methodName>"))
        .and(body_string_contains("<name>include_fields</name>"))
        .and(body_string_contains("<string>id</string>"))
        .and(body_string_contains("<string>tags</string>"))
        .respond_with(ResponseTemplate::new(200).set_body_string(xmlrpc_bug_response(1, "tagged")))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client_xmlrpc(&mock.uri());
    let bug = client.get_bug("1", Some("tags"), None).await.unwrap();

    assert_eq!(bug.id, 1);
}

#[tokio::test]
async fn get_bug_via_search_fallback_carries_id() {
    let mock = MockServer::start().await;
    // Direct endpoint crashes with 100500, forcing the search fallback.
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "error": true,
            "code": BUGZILLA_INTERNAL_ERROR,
            "message": "Extension crash"
        })))
        .mount(&mock)
        .await;
    // The search fallback must request id even though the caller omitted it.
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("id", "1"))
        .and(query_param("include_fields", "id,summary,status"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            serde_json::json!({"bugs": [{"id": 1, "summary": "test", "status": "NEW"}]}),
        ))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let bug = client
        .get_bug("1", Some("summary,status"), None)
        .await
        .unwrap();
    assert_eq!(bug.id, 1);
}

#[tokio::test]
async fn xmlrpc_search_idless_include_fields_carries_id() {
    use crate::client::test_helpers::test_client_xmlrpc;
    use wiremock::matchers::body_string_contains;
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .and(body_string_contains("<name>include_fields</name>"))
        .and(body_string_contains("<string>id</string>"))
        .and(body_string_contains("<string>summary</string>"))
        .and(body_string_contains("<string>status</string>"))
        .respond_with(ResponseTemplate::new(200).set_body_string(xmlrpc_bug_response(5, "x")))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client_xmlrpc(&mock.uri());
    let params = SearchParams {
        include_fields: Some("summary,status".into()),
        ..Default::default()
    };
    let bugs = client.search_bugs(&params).await.unwrap();
    assert_eq!(bugs.len(), 1);
}

#[tokio::test]
async fn update_bug_surfaces_200_error_envelope() {
    // Bugzilla deployments (e.g. IBM LTC) return HTTP 200 with an error
    // envelope instead of a 4xx. A PUT that only checks the status code
    // would report a rejected update as success.
    let mock = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/rest/bug/42"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "error": true,
            "code": 115,
            "message": "You are not allowed to edit this bug"
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = crate::types::UpdateBugParams::default();
    let err = client.update_bug(42, &params).await.unwrap_err();
    assert!(
        matches!(
            err.underlying(),
            crate::error::BzrError::Api { code: 115, .. }
        ),
        "expected Api error code 115, got {err:?}"
    );
}

#[tokio::test]
async fn update_bug_accepts_success_envelope() {
    let mock = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/rest/bug/42"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id": 42, "alias": [], "changes": {}}]
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = crate::types::UpdateBugParams::default();
    client.update_bug(42, &params).await.unwrap();
}

#[tokio::test]
async fn get_bug_links_nodes_requests_isolated_fields_and_parses() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param(
            "include_fields",
            "id,summary,status,depends_on,blocks,dupe_of,duplicates,regressed_by,regressions",
        ))
        .and(query_param("id", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [
                {"id": 1, "summary": "root", "status": "NEW",
                 "depends_on": [2], "blocks": [], "duplicates": [3]}
            ]
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let nodes = client.get_bug_links_nodes(&[1]).await.unwrap();
    assert_eq!(nodes.len(), 1);
    assert_eq!(nodes[0].depends_on, vec![2]);
    assert_eq!(nodes[0].duplicates, vec![3]);
}

// ── #719: the root node is read on the faultable direct path ────────────
//
// The batched search read above answers an id the caller cannot see with a
// filtered 200 and no error, so it cannot distinguish "invisible" from
// "absent". The root read uses `rest/bug/<id>` instead, and must carry the
// same isolated field set — including the three BMO relations, which
// `BugLinksNode::from_bug` cannot express.
#[tokio::test]
async fn get_bug_links_root_node_reads_direct_path_with_isolated_fields() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .and(query_param(
            "include_fields",
            "id,summary,status,depends_on,blocks,dupe_of,duplicates,regressed_by,regressions",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [
                {"id": 1, "summary": "root", "status": "NEW",
                 "depends_on": [2], "blocks": [], "duplicates": [3],
                 "regressed_by": [4], "regressions": [5]}
            ]
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let node = client.get_bug_links_root_node(1).await.unwrap();
    assert_eq!(node.id, 1);
    assert_eq!(node.depends_on, vec![2]);
    assert_eq!(node.duplicates, vec![3]);
    assert_eq!(node.regressed_by, vec![4]);
    assert_eq!(node.regressions, vec![5]);
}

#[tokio::test]
async fn get_bug_links_root_node_surfaces_the_servers_access_error() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(401).set_body_json(serde_json::json!({
            "error": true,
            "code": 102,
            "message": "You are not authorized to access bug #1."
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let err = client.get_bug_links_root_node(1).await.unwrap_err();
    assert!(
        matches!(err.underlying(), BzrError::Api { code: 102, .. }),
        "{err:?}"
    );
}

// The direct path is the one some Bugzilla extensions crash on with 100500,
// which is why `get_bug_rest` retries through search. Moving the links root
// onto the direct path has to carry that accommodation with it, or `bug links`
// stops working on the deployments ADR 0015 exists to keep working.
#[tokio::test]
async fn get_bug_links_root_node_falls_back_to_search_on_100500() {
    for status in [200, 500] {
        let mock = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/rest/bug/1"))
            .respond_with(
                ResponseTemplate::new(status).set_body_json(serde_json::json!({
                    "error": true,
                    "code": BUGZILLA_INTERNAL_ERROR,
                    "message": "Extension crash"
                })),
            )
            .expect(1)
            .mount(&mock)
            .await;
        Mock::given(method("GET"))
            .and(path("/rest/bug"))
            .and(query_param("id", "1"))
            .and(query_param("include_fields", LINKS_INCLUDE_FIELDS))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "bugs": [{"id": 1, "summary": "root", "status": "NEW",
                          "depends_on": [2], "blocks": [3], "dupe_of": 4,
                          "duplicates": [5], "regressed_by": [6], "regressions": [7]}]
            })))
            .expect(1)
            .mount(&mock)
            .await;

        let client = test_client(&mock.uri());
        let node = client.get_bug_links_root_node(1).await.unwrap();
        assert_eq!(node.id, 1);
        assert_eq!(node.depends_on, vec![2]);
        assert_eq!(node.blocks, vec![3]);
        assert_eq!(node.dupe_of, Some(4));
        assert_eq!(node.duplicates, vec![5]);
        assert_eq!(node.regressed_by, vec![6]);
        assert_eq!(node.regressions, vec![7]);
    }
}

// ADR 0015's rule travels with the fallback: search omits rows the caller
// cannot see, so an empty retry means "the fallback could not answer" and must
// re-surface the original error rather than becoming `NotFound`.
#[tokio::test]
async fn get_bug_links_root_node_empty_search_fallback_keeps_the_original_error() {
    for status in [200, 500] {
        let mock = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/rest/bug/1"))
            .respond_with(
                ResponseTemplate::new(status).set_body_json(serde_json::json!({
                    "error": true,
                    "code": BUGZILLA_INTERNAL_ERROR,
                    "message": "Extension crash"
                })),
            )
            .expect(1)
            .mount(&mock)
            .await;
        Mock::given(method("GET"))
            .and(path("/rest/bug"))
            .and(query_param("id", "1"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({ "bugs": [] })),
            )
            .expect(1)
            .mount(&mock)
            .await;

        let client = test_client(&mock.uri());
        let err = client.get_bug_links_root_node(1).await.unwrap_err();
        assert!(
            matches!(
                err.underlying(),
                BzrError::Api {
                    code: BUGZILLA_INTERNAL_ERROR,
                    ..
                }
            ),
            "{err:?}"
        );
        assert!(err.to_string().contains("Extension crash"), "{err}");
        assert!(err.to_string().contains("search fallback"), "{err}");
    }
}

#[tokio::test]
async fn get_bug_links_root_node_empty_direct_result_is_not_found() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "bugs": [] })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let err = client.get_bug_links_root_node(1).await.unwrap_err();
    assert!(
        matches!(err.underlying(), BzrError::NotFound { .. }),
        "{err:?}"
    );
}

#[tokio::test]
async fn get_bug_links_nodes_empty_ids_makes_no_request() {
    let mock = MockServer::start().await; // no mounts => any request 404s
    let client = test_client(&mock.uri());
    assert!(client.get_bug_links_nodes(&[]).await.unwrap().is_empty());
}

// ── #504: the 100500 search fallback must not lose its cause ─────────────
//
// `get_bug_rest` retries via `/rest/bug?id=<id>` when the direct lookup
// crashes with 100500, because some extensions only hook the direct path.
// Bugzilla's search path filters bugs the caller cannot see into an empty
// 200 result instead of faulting, so an empty retry used to be reported as
// `NotFound` — discarding the 100500 the server actually sent.
// ADR 0015: the original error is the answer; `NotFound` is reserved for
// the direct path returning an empty result with no error payload.

#[tokio::test]
async fn search_fallback_empty_preserves_original_100500() {
    for status in [200, 500] {
        let mock = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/rest/bug/216593"))
            .respond_with(
                ResponseTemplate::new(status).set_body_json(serde_json::json!({
                    "error": true,
                    "code": BUGZILLA_INTERNAL_ERROR,
                    "message": "Extension crash",
                })),
            )
            .expect(1)
            .mount(&mock)
            .await;
        Mock::given(method("GET"))
            .and(path("/rest/bug"))
            .and(query_param("id", "216593"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
            .expect(1)
            .mount(&mock)
            .await;

        let client = test_client(&mock.uri());
        let err = client.get_bug("216593", None, None).await.unwrap_err();

        assert!(
            matches!(
                err.underlying(),
                BzrError::Api {
                    code: BUGZILLA_INTERNAL_ERROR,
                    ..
                }
            ),
            "expected the original 100500 to survive the fallback, got {err:?}"
        );
        let msg = err.to_string();
        assert!(
            msg.contains("Extension crash"),
            "server message must be relayed: {msg}"
        );
        assert!(
            !msg.contains("not found"),
            "must not be masked as not-found: {msg}"
        );
        assert!(err.to_string().contains("search fallback"), "{err}");
    }
}

#[tokio::test]
async fn direct_empty_result_without_error_is_still_not_found() {
    // The reserved case: the server said "no rows" and said nothing else.
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/404404"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let err = client.get_bug("404404", None, None).await.unwrap_err();
    assert!(
        matches!(
            err.underlying(),
            BzrError::NotFound {
                resource: "bug",
                ..
            }
        ),
        "expected NotFound, got {err:?}"
    );
}

#[tokio::test]
async fn hybrid_empty_search_fallback_recovers_via_xmlrpc() {
    // #504 follow-on: preserving the 100500 through an *empty* search
    // fallback keeps the Hybrid arm's `Api { code: 100500 }` match alive, so
    // XML-RPC still gets its turn. Previously the empty search collapsed to
    // `NotFound`, which the Hybrid arm does not match — the recovery path was
    // unreachable and the user was told the bug did not exist.
    let mock = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/216593"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "error": true,
            "code": BUGZILLA_INTERNAL_ERROR,
            "message": "Extension crash",
        })))
        .mount(&mock)
        .await;

    // Search sees no row it may return for this caller — an empty 200.
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("id", "216593"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .mount(&mock)
        .await;

    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string(xmlrpc_bug_response(216_593, "restricted but visible")),
        )
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client_hybrid(&mock.uri());
    let bug = client.get_bug("216593", None, None).await.unwrap();
    assert_eq!(bug.id, 216_593);
    assert_eq!(bug.summary.as_deref(), Some("restricted but visible"));
}

#[tokio::test]
async fn search_bugs_sends_saved_search_and_sharer_id() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(query_param("savedsearch", "team list"))
        .and(query_param("sharer_id", "112233"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = SearchParams {
        saved_search: Some("team list".into()),
        sharer_id: Some(112_233),
        ..Default::default()
    };

    let bugs = client.search_bugs(&params).await.unwrap();
    assert!(bugs.is_empty());
}

#[tokio::test]
async fn alias_see_also_default_rest_reads() {
    let mock = MockServer::start().await;
    for endpoint in ["/rest/bug/42", "/rest/bug"] {
        Mock::given(method("GET"))
            .and(path(endpoint))
            .and(|request: &wiremock::Request| {
                request.url.query_pairs().any(|(key, value)| {
                    key == "include_fields"
                        && ["alias", "see_also"].iter().all(|field| value.split(',').any(|v| v == *field))
                })
            })
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "bugs": [{"id": 42, "alias": ["release"], "see_also": ["https://example.com/bug/1"]}]
            })))
            .expect(1)
            .mount(&mock).await;
    }
    let client = test_client(&mock.uri());
    let bug = client.get_bug("42", None, None).await.unwrap();
    let bugs = client.search_bugs(&SearchParams::default()).await.unwrap();
    for output in [
        serde_json::to_value(bug).unwrap(),
        serde_json::to_value(&bugs[0]).unwrap(),
    ] {
        assert_eq!(output["alias"], serde_json::json!(["release"]));
        assert_eq!(
            output["see_also"],
            serde_json::json!(["https://example.com/bug/1"])
        );
    }
}

#[tokio::test]
async fn rest_alternate_route_identity_distinguishes_known_and_opaque_searches() {
    for opaque in [false, true] {
        let mock = MockServer::start().await;
        Mock::given(path("/rest/bug"))
            .and(query_param(
                crate::bugzilla_auth::AUTH_QUERY_PARAM,
                "test-key",
            ))
            .respond_with(ResponseTemplate::new(401))
            .expect(1)
            .mount(&mock)
            .await;
        Mock::given(path("/rest/bug"))
            .and(wiremock::matchers::header(
                crate::bugzilla_auth::AUTH_HEADER_NAME,
                "test-key",
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
            .expect(u64::from(!opaque))
            .mount(&mock)
            .await;

        let mut params = SearchParams::default();
        if opaque {
            params
                .raw_params
                .push(("extension_filter".into(), "fixture".into()));
        }
        let result = test_client_with_rest_alternate(&mock.uri())
            .search_bugs(&params)
            .await;
        if opaque {
            assert!(matches!(
                result.as_ref().map_err(BzrError::underlying),
                Err(BzrError::HttpStatus { status: 401, .. })
            ));
        } else {
            assert_eq!(result.unwrap().len(), 0);
        }
    }
}

#[tokio::test]
async fn quicksearch_routes_all_modes_to_rest_preserving_request() {
    for api_mode in [ApiMode::Rest, ApiMode::XmlRpc, ApiMode::Hybrid] {
        for authenticated in [false, true] {
            let mock = MockServer::start().await;
            for query in ["42", "41,42", "needle", "summary:needle", "missing", ""] {
                Mock::given(method("GET"))
                    .and(path("/rest/bug"))
                    .and(query_param("quicksearch", query))
                    .and(query_param("product", "P"))
                    .and(query_param("limit", "2"))
                    .and(query_param("offset", "1"))
                    .and(query_param("include_fields", "id,summary"))
                    .and(query_param("exclude_fields", "cc"))
                    .and(move |request: &wiremock::Request| {
                        let key = request.headers.get("X-BUGZILLA-API-KEY");
                        if authenticated {
                            key.is_some_and(|key| key == "test-key")
                        } else {
                            key.is_none()
                                && !request
                                    .url
                                    .query_pairs()
                                    .any(|(key, _)| key == "Bugzilla_api_key")
                        }
                    })
                    .respond_with(
                        ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})),
                    )
                    .expect(1)
                    .mount(&mock)
                    .await;
            }
            let client = BugzillaClient::new(crate::client::BugzillaClientConfig {
                base_url: &mock.uri(),
                credential: authenticated.then_some("test-key"),
                token: None,
                auth_method: authenticated.then_some(crate::types::AuthMethod::Header),
                api_mode,
                email_hint: None,
                server_name: "test",
                tls_config: &crate::tls::TlsConfig::default(),
                request_timeout: crate::http::REQUEST_TIMEOUT,
                retry_max: 0,
            })
            .unwrap();
            for query in ["42", "41,42", "needle", "summary:needle", "missing", ""] {
                let params = SearchParams {
                    quicksearch: Some(query.into()),
                    product: vec!["P".into()],
                    limit: Some(2),
                    offset: Some(1),
                    include_fields: Some("summary".into()),
                    exclude_fields: Some("id,cc".into()),
                    ..Default::default()
                };
                assert!(client.search_bugs(&params).await.unwrap().is_empty());
            }
            let requests = mock.received_requests().await.unwrap();
            assert_eq!(requests.len(), 6);
            assert!(requests
                .iter()
                .all(|request| request.method.as_str() == "GET"));
        }
    }
}

#[tokio::test]
async fn quicksearch_hybrid_empty_with_structured_filters_stays_empty() {
    for params in [
        SearchParams {
            quicksearch: Some("missing".into()),
            product: vec!["P".into()],
            ..Default::default()
        },
        SearchParams {
            raw_params: vec![("quicksearch".into(), "missing".into())],
            product: vec!["P".into()],
            ..Default::default()
        },
    ] {
        let mock = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/rest/bug"))
            .and(query_param("quicksearch", "missing"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
            .expect(2)
            .mount(&mock)
            .await;
        Mock::given(method("POST"))
            .and(path("/xmlrpc.cgi"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string(xmlrpc_bug_response(99, "Unrelated bug")),
            )
            .expect(0)
            .mount(&mock)
            .await;
        let client = test_client_hybrid(&mock.uri());
        assert!(client.search_bugs(&params).await.unwrap().is_empty());
        assert!(client
            .search_bugs_hybrid(
                &NormalizedBugSearch::new(&params).unwrap(),
                std::time::Duration::from_secs(1),
            )
            .await
            .unwrap()
            .is_empty());
    }
}

#[tokio::test]
async fn quicksearch_rest_errors_never_fall_back() {
    for api_mode in [ApiMode::XmlRpc, ApiMode::Hybrid] {
        for (response, expected_code, expected_message) in [
            (
                ResponseTemplate::new(404).set_body_string("REST unavailable"),
                5,
                "404",
            ),
            (
                ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "error": true, "code": 1000, "message": "invalid quicksearch"
                })),
                4,
                "invalid quicksearch",
            ),
        ] {
            let mock = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/rest/bug"))
                .respond_with(response)
                .expect(1)
                .mount(&mock)
                .await;
            let mut client = test_client(&mock.uri());
            client.api_mode = api_mode;
            let error = client
                .search_bugs(&SearchParams {
                    quicksearch: Some("missing".into()),
                    product: vec!["P".into()],
                    ..Default::default()
                })
                .await
                .unwrap_err();
            assert_eq!(error.exit_code(), expected_code);
            assert!(error.to_string().contains(expected_message), "{error}");
            let requests = mock.received_requests().await.unwrap();
            assert_eq!(requests.len(), 1);
            assert_eq!(requests[0].method.as_str(), "GET");
        }
    }
}

#[tokio::test]
async fn quicksearch_transport_error_omits_query_from_error_and_retry_warning() {
    for raw in [false, true] {
        let mock = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/rest/bug"))
            .and(query_param("quicksearch", "privateQuicksearchMarker"))
            .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(10)))
            .expect(2)
            .mount(&mock)
            .await;
        let mut client = crate::client::test_helpers::test_client_xmlrpc(&mock.uri());
        client.http = reqwest::Client::builder()
            .timeout(Duration::from_secs(1))
            .build()
            .unwrap();
        client.set_retry_max(1);
        let params = if raw {
            SearchParams {
                raw_params: vec![("quicksearch".into(), "privateQuicksearchMarker".into())],
                ..Default::default()
            }
        } else {
            SearchParams {
                quicksearch: Some("privateQuicksearchMarker".into()),
                ..Default::default()
            }
        };
        let (capture, _guard) = crate::test_helpers::TracingCapture::install(tracing::Level::WARN);
        let error = client.search_bugs(&params).await.unwrap_err();
        assert_eq!(error.exit_code(), 5);
        assert!(
            !error.to_string().contains("privateQuicksearchMarker"),
            "{error}"
        );
        assert!(capture
            .output()
            .contains("transient failure; retrying after backoff"));
        assert!(!capture.output().contains("privateQuicksearchMarker"));
    }
}

// ── #1053: one chart order across REST, XML-RPC and Hybrid fallback ──

/// Positive product, negated status, explicit-substring whiteboard, and a
/// non-default order with its tie-breaker. Status precedes whiteboard in
/// `FIELD_MAPPINGS`, so this is the shape whose chart numbering used to differ
/// between the transports.
fn mixed_chart_params() -> SearchParams {
    SearchParams {
        product: vec!["P".into()],
        status: vec!["!CLOSED".into()],
        whiteboard: vec!["wip".into()],
        whiteboard_type: Some(crate::types::bug::MatchType::Substring),
        order: Some(MIXED_ORDER.into()),
        ..Default::default()
    }
}

/// `--sort priority --order desc` as the CLI resolves it.
const MIXED_ORDER: &str = "priority DESC, bug_id";

/// The one expected chart order every transport must send.
const MIXED_CHARTS: [(&str, &str, &str); 2] = [
    ("status_whiteboard", "substring", "wip"),
    ("bug_status", "notequals", "CLOSED"),
];

fn rest_query_has_mixed_charts(request: &wiremock::Request) -> bool {
    let pairs: Vec<(String, String)> = request.url.query_pairs().into_owned().collect();
    let has = |key: String, value: &str| pairs.iter().any(|(k, v)| *k == key && v == value);
    MIXED_CHARTS
        .iter()
        .zip(1..)
        .all(|(&(field, operator, value), n)| {
            has(format!("f{n}"), field)
                && has(format!("o{n}"), operator)
                && has(format!("v{n}"), value)
        })
        && has("order".into(), MIXED_ORDER)
        && has("product".into(), "P")
}

fn xmlrpc_body_has_mixed_charts(request: &wiremock::Request) -> bool {
    let body = String::from_utf8_lossy(&request.body);
    let member = |name: String, value: &str| {
        body.contains(&format!(
            "<member><name>{name}</name><value><string>{value}</string></value></member>"
        ))
    };
    MIXED_CHARTS
        .iter()
        .zip(1..)
        .all(|(&(field, operator, value), n)| {
            member(format!("f{n}"), field)
                && member(format!("o{n}"), operator)
                && member(format!("v{n}"), value)
        })
        && member("order".into(), MIXED_ORDER)
}

#[tokio::test]
async fn shared_chart_order_rest() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(rest_query_has_mixed_charts)
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": [{"id": 7}]})),
        )
        .expect(1)
        .mount(&mock)
        .await;

    let bugs = test_client(&mock.uri())
        .search_bugs(&mixed_chart_params())
        .await
        .unwrap();
    assert_eq!(bugs.len(), 1);
}

#[tokio::test]
async fn shared_chart_order_xmlrpc() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .and(xmlrpc_body_has_mixed_charts)
        .respond_with(ResponseTemplate::new(200).set_body_string(xmlrpc_bug_response(7, "found")))
        .expect(1)
        .mount(&mock)
        .await;

    let bugs = crate::client::test_helpers::test_client_xmlrpc(&mock.uri())
        .search_bugs(&mixed_chart_params())
        .await
        .unwrap();
    assert_eq!(bugs.len(), 1);
}

#[tokio::test]
async fn shared_chart_order_hybrid_fallback() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .and(rest_query_has_mixed_charts)
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .and(xmlrpc_body_has_mixed_charts)
        .respond_with(ResponseTemplate::new(200).set_body_string(xmlrpc_bug_response(7, "found")))
        .expect(1)
        .mount(&mock)
        .await;

    let bugs = test_client_hybrid(&mock.uri())
        .search_bugs(&mixed_chart_params())
        .await
        .unwrap();
    assert_eq!(bugs.len(), 1);
    assert_eq!(bugs[0].id, 7);
}
