#![expect(clippy::unwrap_used, clippy::panic)]

use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::client::test_helpers::{
    test_client, test_client_anon, test_client_query_param, test_client_with_rest_alternate,
};
use crate::client::{BugzillaClientConfig, UserDetailLevel};
use crate::types::transport::{ApiMode, AuthMethod};

fn has_no_auth_header(req: &wiremock::Request) -> bool {
    !req.headers
        .contains_key(crate::bugzilla_auth::AUTH_HEADER_NAME)
}

fn has_no_auth_query_param(req: &wiremock::Request) -> bool {
    req.url
        .query_pairs()
        .all(|(name, _)| name != crate::bugzilla_auth::AUTH_QUERY_PARAM)
}

#[test]
fn apply_auth_adds_query_param_credentials() {
    let client = test_client_query_param("https://bugzilla.example.com");
    let request = client
        .apply_auth(client.http.get(client.url("bug")))
        .build()
        .unwrap();
    let expected_query = format!("{AUTH_QUERY_PARAM}=test-key");
    assert_eq!(request.url().query(), Some(expected_query.as_str()));
}

#[test]
fn red_hat_client_overrides_pinned_query_auth_with_bearer() {
    let client = test_client_query_param("https://bugzilla.redhat.com");
    let request = client
        .apply_auth(client.http.get(client.url("bug")))
        .build()
        .unwrap();

    assert_eq!(
        request
            .headers()
            .get(reqwest::header::AUTHORIZATION)
            .unwrap(),
        "Bearer test-key"
    );
    assert!(request
        .headers()
        .get(crate::bugzilla_auth::AUTH_HEADER_NAME)
        .is_none());
    assert!(request.url().query().is_none());
}

#[test]
fn token_client_adds_only_bugzilla_token_query_auth() {
    let client = BugzillaClient::new(BugzillaClientConfig {
        base_url: "https://bugzilla.example.com",
        credential: None,
        token: Some("login-token"),
        auth_method: None,
        api_mode: ApiMode::Rest,
        email_hint: None,
        server_name: "test",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap();
    let request = client
        .apply_auth(client.http.get(client.url("bug")))
        .build()
        .unwrap();
    assert_eq!(request.url().query(), Some("Bugzilla_token=login-token"));
    assert!(request
        .headers()
        .get(crate::bugzilla_auth::AUTH_HEADER_NAME)
        .is_none());
}

#[tokio::test]
async fn token_client_does_not_retry_401_with_api_key_auth() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .and(query_param(
            crate::bugzilla_auth::TOKEN_QUERY_PARAM,
            "login-token",
        ))
        .and(has_no_auth_header)
        .respond_with(ResponseTemplate::new(401).set_body_string("unauthorized"))
        .expect(1)
        .mount(&mock)
        .await;
    let client = BugzillaClient::new(BugzillaClientConfig {
        base_url: &mock.uri(),
        credential: None,
        token: Some("login-token"),
        auth_method: None,
        api_mode: ApiMode::Rest,
        email_hint: None,
        server_name: "test",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap();
    assert!(client
        .search_users("alice", UserDetailLevel::Basic)
        .await
        .is_err());
    assert_eq!(mock.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn anonymous_client_sends_no_api_key_header_or_query() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.1.2"})),
        )
        .expect(1)
        .mount(&mock)
        .await;

    let client = BugzillaClient::new(BugzillaClientConfig {
        base_url: &mock.uri(),
        credential: None,
        token: None,
        auth_method: None,
        api_mode: ApiMode::Rest,
        email_hint: None,
        server_name: "test",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap();

    let value = client.get_json_value("version").await.unwrap();
    assert_eq!(value["version"], "5.1.2");

    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0]
        .headers
        .get(crate::bugzilla_auth::AUTH_HEADER_NAME)
        .is_none());
    assert!(requests[0]
        .url
        .query_pairs()
        .all(|(name, _)| name != crate::bugzilla_auth::AUTH_QUERY_PARAM));
}

#[test]
fn alternate_auth_rejects_invalid_header_characters() {
    let client = BugzillaClient::new(BugzillaClientConfig {
        base_url: "https://bugzilla.example.com",
        credential: Some("bad\nkey"),
        token: None,
        auth_method: Some(AuthMethod::QueryParam),
        api_mode: ApiMode::Rest,
        email_hint: None,
        server_name: "test",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap();

    let builder = client.http.get(client.url("bug"));
    let err = client
        .apply_alternate_auth(builder, "bad\nkey")
        .unwrap_err();
    assert!(err.to_string().contains("invalid header characters"));
}

#[tokio::test]
async fn rest_alternate_eligibility_header_read_keeps_the_original_error() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .respond_with(login_required())
        .mount(&mock)
        .await;

    let mut client = test_client(&mock.uri());
    client.allow_rest_read_auth_alternate();
    let error = client
        .search_users("alice", UserDetailLevel::Basic)
        .await
        .unwrap_err();
    assert!(matches!(
        error.underlying(),
        BzrError::Api { code: 410, .. }
    ));
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].headers.contains_key(AUTH_HEADER_NAME));
    assert!(has_no_auth_query_param(&requests[0]));
}

#[tokio::test]
async fn rest_alternate_eligibility_requires_client_opt_in() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .and(query_param(AUTH_QUERY_PARAM, "test-key"))
        .respond_with(login_required())
        .expect(1)
        .mount(&mock)
        .await;

    let error = test_client_query_param(&mock.uri())
        .search_users("user", UserDetailLevel::Basic)
        .await
        .unwrap_err();
    assert!(matches!(
        error.underlying(),
        BzrError::Api { code: 410, .. }
    ));
    assert_eq!(mock.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn rest_alternate_eligibility_requires_known_read_and_get_or_head() {
    let mock = MockServer::start().await;
    Mock::given(|_: &wiremock::Request| true)
        .and(query_param(AUTH_QUERY_PARAM, "test-key"))
        .respond_with(login_required())
        .expect(4)
        .mount(&mock)
        .await;
    Mock::given(method("HEAD"))
        .and(wiremock::matchers::header(AUTH_HEADER_NAME, "test-key"))
        .and(has_no_auth_query_param)
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&mock)
        .await;
    let client = test_client_with_rest_alternate(&mock.uri());
    let url = client.url("version");
    let ordinary = client.apply_auth(client.http.get(&url));
    assert!(client.send(ordinary).await.is_err());
    for verb in [Method::POST, Method::OPTIONS] {
        let request = client.apply_auth(client.http.request(verb, &url));
        assert!(client.send_read(request).await.is_err());
    }
    let head = client.apply_auth(client.http.head(&url));
    assert_eq!(client.send_read(head).await.unwrap().status(), 200);
    assert_eq!(mock.received_requests().await.unwrap().len(), 5);
}

#[tokio::test]
async fn rest_alternate_eligibility_keeps_a_non_replayable_request_single_send() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(query_param(AUTH_QUERY_PARAM, "test-key"))
        .and(has_no_auth_header)
        .respond_with(login_required())
        .expect(1)
        .mount(&mock)
        .await;

    let mut client = test_client_with_rest_alternate(&mock.uri());
    client.set_retry_max(1);
    let body = reqwest::Body::wrap(reqwest::Body::from("fixture"));
    let builder = client.http.get(client.url("version")).body(body);
    let request = client.apply_auth(builder);
    assert!(request.try_clone().is_none());
    let error = client.send_read(request).await.unwrap_err();

    assert!(
        matches!(error.underlying(), BzrError::Api { code: 410, message }
        if message == "You must log in")
    );
    assert_eq!(mock.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn rest_alternate_eligibility_session_operations_use_configured_auth() {
    let _credentials = crate::bugzilla_auth::active_api_key_test_guard(None);
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(query_param(AUTH_QUERY_PARAM, "test-key"))
        .respond_with(login_required())
        .expect(2)
        .mount(&mock)
        .await;
    let client = test_client_with_rest_alternate(&mock.uri());
    let login = client
        .login("user@example.com", "fixture-password", false)
        .await;
    assert!(matches!(
        login.as_ref().map_err(BzrError::underlying),
        Err(BzrError::Api { code: 410, .. })
    ));
    let logout = client.logout("fixture-token").await;
    assert!(matches!(
        logout.as_ref().map_err(BzrError::underlying),
        Err(BzrError::Api { code: 410, .. })
    ));
    assert_eq!(mock.received_requests().await.unwrap().len(), 2);
}

#[tokio::test]
async fn auth_fallback_query_param_to_header_on_401() {
    let mock = MockServer::start().await;
    // Success response requires header auth (registered first)
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .and(wiremock::matchers::header(
            crate::bugzilla_auth::AUTH_HEADER_NAME,
            "test-key",
        ))
        .and(has_no_auth_query_param)
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "users": [{"id": 2, "name": "bob@example.com"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;
    // First request returns 401. wiremock stable-sorts by priority and takes
    // the FIRST match, so with equal priorities the first-registered mock wins;
    // what separates these two is the auth matchers above, which the header
    // attempt fails, not registration order.
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .respond_with(ResponseTemplate::new(401).set_body_json(serde_json::json!({
            "error": true,
            "code": 410,
            "message": "You must log in."
        })))
        .up_to_n_times(1)
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client_with_rest_alternate(&mock.uri());
    let users = client
        .search_users("bob", UserDetailLevel::Basic)
        .await
        .unwrap();
    assert_eq!(users.len(), 1);
    assert_eq!(users[0].name.as_deref(), Some("bob@example.com"));
}

#[tokio::test]
async fn rest_alternate_once_survives_an_earlier_transient_retry() {
    let mock = MockServer::start().await;
    Mock::given(query_param(AUTH_QUERY_PARAM, "test-key"))
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "0"))
        .up_to_n_times(1)
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(query_param(AUTH_QUERY_PARAM, "test-key"))
        .respond_with(login_required())
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(wiremock::matchers::header(AUTH_HEADER_NAME, "test-key"))
        .and(has_no_auth_query_param)
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"users": []})))
        .expect(1)
        .mount(&mock)
        .await;

    let mut client = test_client_with_rest_alternate(&mock.uri());
    client.set_retry_max(1);
    let users = client
        .search_users("fixture", UserDetailLevel::Basic)
        .await
        .unwrap();
    assert!(users.is_empty());
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 3);
    assert!(has_no_auth_header(&requests[0]));
    assert!(has_no_auth_header(&requests[1]));
    assert!(has_no_auth_query_param(&requests[2]));
}

#[tokio::test]
async fn rest_alternate_once_after_retryable_status() {
    assert_rest_alternate_spent(ResponseTemplate::new(429).insert_header("Retry-After", "0")).await;
}

#[tokio::test]
async fn rest_alternate_once_after_pre_header_timeout() {
    assert_rest_alternate_spent(
        ResponseTemplate::new(200).set_delay(std::time::Duration::from_secs(3)),
    )
    .await;
}

async fn assert_rest_alternate_spent(alternate: ResponseTemplate) {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .and(query_param(AUTH_QUERY_PARAM, "test-key"))
        .and(query_param("match", "carol"))
        .and(has_no_auth_header)
        .respond_with(login_required())
        .expect(2)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .and(wiremock::matchers::header(AUTH_HEADER_NAME, "test-key"))
        .and(query_param("match", "carol"))
        .and(has_no_auth_query_param)
        .respond_with(alternate)
        .mount(&mock)
        .await;

    let mut client = BugzillaClient::new(BugzillaClientConfig {
        base_url: &mock.uri(),
        credential: Some("test-key"),
        token: None,
        auth_method: Some(AuthMethod::QueryParam),
        api_mode: ApiMode::Rest,
        email_hint: None,
        server_name: "test",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout: std::time::Duration::from_secs(1),
        retry_max: 1,
    })
    .unwrap();
    client.allow_rest_read_auth_alternate();
    let error = client
        .search_users("carol", UserDetailLevel::Basic)
        .await
        .unwrap_err();

    assert!(matches!(
        error.underlying(),
        BzrError::Api { code: 410, .. }
    ));
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 3);
    assert!(has_no_auth_header(&requests[0]));
    assert!(has_no_auth_query_param(&requests[1]));
    assert!(has_no_auth_header(&requests[2]));
}

#[tokio::test]
async fn auth_fallback_both_fail_returns_original_error() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .respond_with(ResponseTemplate::new(401).set_body_json(serde_json::json!({
            "error": true,
            "code": 410,
            "message": "You must log in."
        })))
        .expect(2)
        .mount(&mock)
        .await;

    let client = test_client_with_rest_alternate(&mock.uri());
    let err = client
        .search_users("anyone", UserDetailLevel::Basic)
        .await
        .unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("410") || msg.contains("log in"),
        "expected auth error: {msg}"
    );
}

#[tokio::test]
async fn anonymous_client_does_not_retry_401_with_alternate_auth() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .respond_with(ResponseTemplate::new(401).set_body_json(serde_json::json!({
            "error": true,
            "code": 410,
            "message": "You must log in."
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let client = BugzillaClient::new(BugzillaClientConfig {
        base_url: &mock.uri(),
        credential: None,
        token: None,
        auth_method: None,
        api_mode: ApiMode::Rest,
        email_hint: None,
        server_name: "test",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap();

    let err = client
        .search_users("alice", UserDetailLevel::Basic)
        .await
        .unwrap_err();

    assert!(err.to_string().contains("410"));
    assert_eq!(mock.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn strict_adjacency_sends_once_without_alternate_auth_or_retry() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/"))
        .and(wiremock::matchers::header(
            crate::bugzilla_auth::AUTH_HEADER_NAME,
            "test-key",
        ))
        .and(has_no_auth_query_param)
        .respond_with(ResponseTemplate::new(401).set_body_string("unauthorized"))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/"))
        .and(query_param(
            crate::bugzilla_auth::AUTH_QUERY_PARAM,
            "test-key",
        ))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "error": true,
            "code": 102
        })))
        .expect(0)
        .mount(&mock)
        .await;

    let mut client = test_client(&mock.uri());
    client.set_retry_max(10);
    assert!(client.get_bug_adjacency("42").await.is_err());
}

#[tokio::test]
async fn strict_adjacency_does_not_spend_transient_retry_budget() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/"))
        .respond_with(ResponseTemplate::new(503).set_body_string("busy"))
        .expect(1)
        .mount(&mock)
        .await;

    let mut client = test_client(&mock.uri());
    client.set_retry_max(10);
    assert!(client.get_bug_adjacency("42").await.is_err());
}

#[tokio::test]
async fn non_401_errors_do_not_trigger_fallback() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .respond_with(ResponseTemplate::new(403).set_body_json(serde_json::json!({
            "error": true,
            "code": 51,
            "message": "You are not authorized."
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client_with_rest_alternate(&mock.uri());
    let err = client
        .search_users("anyone", UserDetailLevel::Basic)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("not authorized"));
}

// ── Transient retry (#311) ──────────────────────────────────────────

fn bug_ok_body() -> serde_json::Value {
    serde_json::json!({ "bugs": [{ "id": 1, "summary": "ok", "status": "NEW" }] })
}

#[tokio::test]
async fn retry_recovers_after_transient_503() {
    let mock = MockServer::start().await;
    // First attempt 503, then a healthy 200. Higher priority (lower number)
    // and up_to_n_times(1) makes the 503 serve exactly once.
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(503).set_body_string("busy"))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(bug_ok_body()))
        .with_priority(2)
        .mount(&mock)
        .await;

    let mut client = test_client(&mock.uri());
    client.set_retry_max(1);
    let bug = client.get_bug("1", None, None).await.unwrap();
    assert_eq!(bug.id, 1);
}

#[tokio::test]
async fn retry_recovers_after_429_with_retry_after() {
    let mock = MockServer::start().await;
    // Retry-After: 0 keeps the test fast while still exercising header parsing.
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("Retry-After", "0")
                .set_body_string("slow down"),
        )
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(bug_ok_body()))
        .with_priority(2)
        .mount(&mock)
        .await;

    let mut client = test_client(&mock.uri());
    client.set_retry_max(1);
    assert_eq!(client.get_bug("1", None, None).await.unwrap().id, 1);
}

#[tokio::test]
async fn no_retry_on_post_and_put_429_preserves_error_details() {
    for verb in [reqwest::Method::POST, reqwest::Method::PUT] {
        for (response_body, exit_code) in [
            ("mutation may already be applied", 5),
            (
                r#"{"error":true,"code":123,"message":"quota reached after mutation"}"#,
                4,
            ),
        ] {
            let mock = MockServer::start().await;
            Mock::given(method(verb.as_str()))
                .and(path("/rest/bug/1"))
                .respond_with(
                    ResponseTemplate::new(429)
                        .insert_header("Retry-After", "0")
                        .set_body_string(response_body),
                )
                .expect(1)
                .mount(&mock)
                .await;
            let mut client = test_client(&mock.uri());
            client.set_retry_max(1);
            let error =
                client
                    .send(client.http.request(verb.clone(), client.url("bug/1")).json(
                        &serde_json::json!({"comment": {"body": "one comment"}, "work_time": 1}),
                    ))
                    .await
                    .unwrap_err();
            assert_eq!(error.exit_code(), exit_code);
            assert_eq!(error.structured_detail()["transient"], true);
            assert_eq!(error.structured_detail()["retryable"], false);
            assert_eq!(error.structured_detail()["retry_after_secs"], 0);
            if exit_code == 5 {
                let BzrError::HttpStatus { status, body } = error.underlying() else {
                    panic!("expected the original HTTP refusal");
                };
                assert_eq!(*status, 429);
                assert_eq!(body, response_body);
            } else {
                let BzrError::Api { code, message } = error.underlying() else {
                    panic!("expected the original Bugzilla refusal");
                };
                assert_eq!(*code, 123);
                assert_eq!(message, "quota reached after mutation");
            }
        }
    }
}

#[tokio::test]
async fn retry_recovers_head_after_429() {
    let mock = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "0"))
        .up_to_n_times(1)
        .expect(1)
        .with_priority(1)
        .mount(&mock)
        .await;
    Mock::given(method("HEAD"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .with_priority(2)
        .mount(&mock)
        .await;
    let mut client = test_client(&mock.uri());
    client.set_retry_max(1);
    let response = client
        .send(client.http.head(client.url("bug/1")))
        .await
        .unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::OK);
}

#[tokio::test]
async fn retry_exhausted_surfaces_http_error() {
    let mock = MockServer::start().await;
    // Always 500; with retry_max=1 the endpoint is hit exactly twice
    // (initial + one retry) and the final error is returned.
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(500).set_body_string("boom"))
        .expect(2)
        .mount(&mock)
        .await;

    let mut client = test_client(&mock.uri());
    client.set_retry_max(1);
    let err = client.get_bug("1", None, None).await.unwrap_err();
    assert_eq!(err.exit_code(), 5, "exhausted retries keep HTTP exit code");
}

#[tokio::test]
async fn no_retry_on_client_error_404() {
    let mock = MockServer::start().await;
    // 404 is a caller error: it must be hit exactly once even with a budget.
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(404).set_body_string("missing"))
        .expect(1)
        .mount(&mock)
        .await;

    let mut client = test_client(&mock.uri());
    client.set_retry_max(3);
    assert!(client.get_bug("1", None, None).await.is_err());
}

#[tokio::test]
async fn no_retry_on_post_5xx_mutation() {
    let mock = MockServer::start().await;
    // A POST Bug.create returning 503 must NOT be retried even with a budget:
    // the create may already have been applied, so a replay could duplicate it.
    Mock::given(method("POST"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(503).set_body_string("busy"))
        .expect(1)
        .mount(&mock)
        .await;

    let mut client = test_client(&mock.uri());
    client.set_retry_max(3);
    let params = crate::types::CreateBugParams::default();
    assert!(client.create_bug(&params).await.is_err());
}

#[tokio::test]
async fn no_retry_on_put_update_5xx() {
    let mock = MockServer::start().await;
    // PUT Bug.update is HTTP-idempotent but not effect-idempotent in bzr
    // (`--work-time` accumulates, `--comment` posts atomically), so a 5xx must
    // not be retried: the endpoint is hit exactly once despite the budget.
    Mock::given(method("PUT"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(503).set_body_string("busy"))
        .expect(1)
        .mount(&mock)
        .await;

    let mut client = test_client(&mock.uri());
    client.set_retry_max(3);
    let params = crate::types::UpdateBugParams::default();
    assert!(client.update_bug(1, &params).await.is_err());
}

#[tokio::test]
async fn no_retry_when_budget_zero() {
    let mock = MockServer::start().await;
    // Default budget is 0: a 503 is not retried (hit exactly once).
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(503).set_body_string("busy"))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    assert!(client.get_bug("1", None, None).await.is_err());
}

// ── Alternate-auth body classification (#715, ADR 0057) ─────────────

/// Mount the two halves of a 401 alternate-auth fallback on `route`. The mocks
/// share identical matchers, so ordering alone separates them: wiremock
/// stable-sorts by priority and serves the first match, and equal priorities
/// keep insertion order — so `first` is registered first and capped at one
/// serve, and the retry falls through to `retried`.
async fn mount_auth_fallback_on(
    mock: &MockServer,
    route: &str,
    first: ResponseTemplate,
    retried: ResponseTemplate,
) {
    Mock::given(method("GET"))
        .and(path(route.to_string()))
        .respond_with(first)
        .up_to_n_times(1)
        .expect(1)
        .mount(mock)
        .await;
    Mock::given(method("GET"))
        .and(path(route.to_string()))
        .respond_with(retried)
        .expect(1)
        .mount(mock)
        .await;
}

/// The common case: the fallback on `/rest/bug/1`.
async fn mount_auth_fallback(
    mock: &MockServer,
    first: ResponseTemplate,
    retried: ResponseTemplate,
) {
    mount_auth_fallback_on(mock, "/rest/bug/1", first, retried).await;
}

fn bugzilla_error(code: i64, message: &str) -> serde_json::Value {
    serde_json::json!({"error": true, "code": code, "message": message})
}

fn login_required() -> ResponseTemplate {
    ResponseTemplate::new(401).set_body_json(bugzilla_error(410, "You must log in"))
}

#[tokio::test]
async fn auth_fallback_relays_a_policy_refusal_from_the_retried_body() {
    let mock = MockServer::start().await;
    mount_auth_fallback(
        &mock,
        login_required(),
        ResponseTemplate::new(401).set_body_json(bugzilla_error(
            120,
            "you are not allowed to restrict bugs to this group in the 'FuncTestProd' product",
        )),
    )
    .await;

    let client = test_client_with_rest_alternate(&mock.uri());
    let err = client.get_json_value("bug/1").await.unwrap_err();
    assert_eq!(err.structured_detail()["status"], 401);
    assert_eq!(err.structured_detail()["kind"], "request");
    match err.underlying() {
        BzrError::Api { code, message } => {
            assert_eq!(*code, 120, "the retried body's code must win");
            assert!(
                message.contains("not allowed to restrict bugs"),
                "the retried body's message must win: {message}"
            );
        }
        other => panic!("expected a relayed Api error, got {other:?}"),
    }
}

#[tokio::test]
async fn auth_fallback_keeps_the_original_401_when_the_retry_also_fails_to_log_in() {
    let mock = MockServer::start().await;
    // The two bodies must differ, or `Original` and `Refused` would build the
    // identical error from identical bytes and the test would pass whatever the
    // band check does. 300 is `invalid_login_or_password`.
    mount_auth_fallback(
        &mock,
        login_required(),
        ResponseTemplate::new(401).set_body_json(bugzilla_error(
            300,
            "The username or password you entered is not valid",
        )),
    )
    .await;

    let client = test_client_with_rest_alternate(&mock.uri());
    let err = client.get_json_value("bug/1").await.unwrap_err();
    assert_eq!(err.structured_detail()["status"], 401);
    assert_eq!(err.structured_detail()["kind"], "request");
    match err.underlying() {
        BzrError::Api { code, message } => {
            assert_eq!(*code, 410, "an authentication code must not be relayed");
            assert!(
                message.contains("must log in"),
                "the original's message must stand: {message}"
            );
        }
        other => panic!("expected the original Api 410, got {other:?}"),
    }
}

#[tokio::test]
async fn auth_fallback_keeps_the_original_401_when_the_retry_carries_no_envelope() {
    let mock = MockServer::start().await;
    mount_auth_fallback(
        &mock,
        login_required(),
        ResponseTemplate::new(401).set_body_string("<html>Proxy Authentication Required</html>"),
    )
    .await;

    let client = test_client_with_rest_alternate(&mock.uri());
    let err = client.get_json_value("bug/1").await.unwrap_err();
    match err.underlying() {
        BzrError::Api { code, .. } => assert_eq!(*code, 410),
        other => panic!("expected the original Api 410, got {other:?}"),
    }
}

#[tokio::test]
async fn auth_fallback_keeps_the_original_401_when_the_retried_envelope_has_no_code() {
    let mock = MockServer::start().await;
    mount_auth_fallback(
        &mock,
        login_required(),
        ResponseTemplate::new(401)
            .set_body_json(serde_json::json!({"error": true, "message": "refused"})),
    )
    .await;

    let client = test_client_with_rest_alternate(&mock.uri());
    let err = client.get_json_value("bug/1").await.unwrap_err();
    match err.underlying() {
        BzrError::Api { code, .. } => assert_eq!(*code, 410),
        other => panic!("expected the original Api 410, got {other:?}"),
    }
}

#[tokio::test]
async fn auth_fallback_relays_a_403_policy_refusal() {
    let mock = MockServer::start().await;
    mount_auth_fallback(
        &mock,
        login_required(),
        ResponseTemplate::new(403).set_body_json(bugzilla_error(120, "refused by policy")),
    )
    .await;

    let client = test_client_with_rest_alternate(&mock.uri());
    let err = client.get_json_value("bug/1").await.unwrap_err();
    assert_eq!(err.structured_detail()["status"], 403);
    assert_eq!(err.structured_detail()["kind"], "request");
    match err.underlying() {
        BzrError::Api { code, .. } => assert_eq!(*code, 120),
        other => panic!("expected the relayed Api 120, got {other:?}"),
    }
}

#[tokio::test]
async fn auth_fallback_keeps_the_original_when_a_403_retry_carries_an_auth_code() {
    // This is the case that proves FORBIDDEN belongs in the classification
    // guard. With 403 classified, the retried authentication code keeps the
    // original 410. Without it, the 403 is Replaced and `check_response_status`
    // reports the retried 300 — so the two routes disagree here, unlike the
    // relay case above, where both produce the same Api { code: 120 }.
    let mock = MockServer::start().await;
    mount_auth_fallback(
        &mock,
        login_required(),
        ResponseTemplate::new(403).set_body_json(bugzilla_error(
            300,
            "The username or password you entered is not valid",
        )),
    )
    .await;

    let client = test_client_with_rest_alternate(&mock.uri());
    let err = client.get_json_value("bug/1").await.unwrap_err();
    match err.underlying() {
        BzrError::Api { code, .. } => assert_eq!(*code, 410, "the original 401 must stand"),
        other => panic!("expected the original Api 410, got {other:?}"),
    }
}

#[tokio::test]
async fn auth_fallback_treats_a_retried_410_as_an_authentication_failure() {
    // Pins the `|| code == LOGIN_REQUIRED` half of the band check, which the
    // 300..=399 band does not cover. The first attempt answers 300 so the
    // expected value cannot be produced by the retried body: without the
    // LOGIN_REQUIRED clause the retried 410 is relayed and the assertion sees
    // 410 instead of 300. That is #715's own failure mode arriving from the
    // other direction — "You must log in" reported as a policy refusal.
    let mock = MockServer::start().await;
    mount_auth_fallback(
        &mock,
        ResponseTemplate::new(401).set_body_json(bugzilla_error(
            300,
            "The username or password you entered is not valid",
        )),
        ResponseTemplate::new(401).set_body_json(bugzilla_error(410, "You must log in")),
    )
    .await;

    let client = test_client_with_rest_alternate(&mock.uri());
    let err = client.get_json_value("bug/1").await.unwrap_err();
    match err.underlying() {
        BzrError::Api { code, .. } => assert_eq!(*code, 300, "410 is an authentication code"),
        other => panic!("expected the original Api 300, got {other:?}"),
    }
}

#[tokio::test]
async fn auth_fallback_relays_a_refusal_when_the_original_401_carried_no_envelope() {
    // The second user-visible transition recorded in ADR 0057: when the first
    // attempt's 401 carries no Bugzilla envelope — an HTML challenge page from
    // a fronting proxy, say — and the retry's does, the reported error moves
    // from `HttpStatus` (exit 5, error.type "http", structured key "status") to
    // `Api` (exit 4, error.type "api", structured key "api_code"). The retried
    // envelope is the server's real answer; the bare 401 was not.
    let mock = MockServer::start().await;
    mount_auth_fallback(
        &mock,
        ResponseTemplate::new(401).set_body_string("<html>Unauthorized</html>"),
        ResponseTemplate::new(401).set_body_json(bugzilla_error(120, "policy refusal")),
    )
    .await;

    let client = test_client_with_rest_alternate(&mock.uri());
    let err = client.get_json_value("bug/1").await.unwrap_err();
    assert_eq!(
        err.exit_code(),
        4,
        "an envelope-carrying retry reports as Api"
    );
    assert_eq!(err.error_type(), "api");
    match err.underlying() {
        BzrError::Api { code, .. } => assert_eq!(*code, 120),
        other => panic!("expected the relayed Api 120, got {other:?}"),
    }
}

#[tokio::test]
async fn auth_fallback_band_edges_separate_login_failure_from_refusal() {
    // 300 and 399 are inside Bugzilla's documented authentication band, so the
    // original 410 stands. 299 and 400 are outside it and are relayed as
    // themselves — 400 in particular, because it is a status code, not a
    // Bugzilla error code.
    for (retried_code, expected) in [(299, 299), (300, 410), (399, 410), (400, 400)] {
        let mock = MockServer::start().await;
        mount_auth_fallback(
            &mock,
            login_required(),
            ResponseTemplate::new(401).set_body_json(bugzilla_error(retried_code, "refused")),
        )
        .await;

        let client = test_client_with_rest_alternate(&mock.uri());
        let err = client.get_json_value("bug/1").await.unwrap_err();
        match err.underlying() {
            BzrError::Api { code, .. } => {
                assert_eq!(*code, expected, "retried code {retried_code}");
            }
            other => panic!("retried code {retried_code}: expected Api, got {other:?}"),
        }
    }
}

/// A minimal `bug view` payload — enough fields for the view formatter.
fn view_ok_bug_body(id: u64, summary: &str) -> serde_json::Value {
    serde_json::json!({
        "bugs": [{
            "id": id,
            "summary": summary,
            "status": "NEW",
            "resolution": "",
            "assigned_to": "nobody@test.com",
            "priority": "P1",
            "severity": "normal",
            "product": "TestProduct",
            "component": "General",
            "creation_time": "2025-01-01T00:00:00Z",
            "last_change_time": "2025-01-01T00:00:00Z"
        }]
    })
}

fn permissive_view_action(ids: &[&str]) -> crate::cli::BugAction {
    crate::cli::BugAction::View(crate::cli::ViewArgs {
        ids: ids.iter().map(|s| (*s).to_string()).collect(),
        permissive: true,
        web: false,
        field_args: crate::cli::FieldArgs {
            fields: None,
            exclude_fields: None,
        },
    })
}

/// ADR 0057 Consequences: relaying the retry's `api_code` is the one place this
/// change moves a process exit code. `api_code` is control flow — code 102 is a
/// per-resource fault `--permissive` skips (`BzrError::is_permissive_bug_view_error`),
/// while the original attempt's 410 is not — so a batch that previously aborted
/// with exit 4 now completes with exit 0 and the bug listed as failed. Driving
/// the command is what makes that observable; asserting the predicate on the
/// error would never exercise the exit-0 path.
#[tokio::test]
async fn relayed_per_resource_refusal_makes_permissive_view_exit_zero_not_four() {
    let (mock, _tmp, config_path) = crate::test_helpers::setup_isolated_env().await;
    let config = std::fs::read_to_string(&config_path).unwrap();
    std::fs::write(
        &config_path,
        config.replace("auth_method = \"header\"", "auth_method = \"query_param\""),
    )
    .unwrap();
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(view_ok_bug_body(1, "first")))
        .mount(&mock)
        .await;
    mount_auth_fallback_on(
        &mock,
        "/rest/bug/2",
        login_required(),
        ResponseTemplate::new(401).set_body_json(bugzilla_error(
            102,
            "You are not authorized to access bug #2",
        )),
    )
    .await;

    let action = permissive_view_action(&["1", "2"]);
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(
            None,
            crate::types::OutputFormat::Json,
            None,
        )
        .with_config_path_override(Some(config_path.clone())),
        &mut io.writers(),
    )
    .await;
    let output = io.out_str().to_string();
    assert!(
        result.is_ok(),
        "a relayed per-resource code must be suppressible: {result:?}"
    );
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["failed"].as_array().unwrap().len(), 1);
    assert_eq!(parsed["failed"][0]["id"], "2");
}

/// ADR 0123 preserves the initial per-resource refusal in a permissive batch.
#[tokio::test]
async fn initial_policy_refusal_is_suppressed_in_permissive_view() {
    let (mock, _tmp, config_path) = crate::test_helpers::setup_isolated_env().await;
    let config = std::fs::read_to_string(&config_path).unwrap();
    std::fs::write(
        &config_path,
        config.replace("auth_method = \"header\"", "auth_method = \"query_param\""),
    )
    .unwrap();
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(view_ok_bug_body(1, "first")))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/2"))
        .respond_with(ResponseTemplate::new(401).set_body_json(bugzilla_error(102, "refused")))
        .expect(1)
        .mount(&mock)
        .await;

    let action = permissive_view_action(&["1", "2"]);
    let mut io = crate::test_helpers::CapturedIo::new();
    let outcome = crate::commands::bug::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(
            None,
            crate::types::OutputFormat::Json,
            None,
        )
        .with_config_path_override(Some(config_path.clone())),
        &mut io.writers(),
    )
    .await;
    outcome.unwrap();
    let data = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(data["failed"][0]["id"], "2");
}

#[tokio::test]
async fn initial_auth_code_selects_alternate_only_for_authentication_errors() {
    for (code, alternate) in [
        (102, false),
        (299, false),
        (300, true),
        (399, true),
        (400, false),
        (410, true),
    ] {
        let mock = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(401).set_body_json(bugzilla_error(code, "first")))
            .up_to_n_times(1)
            .expect(1)
            .mount(&mock)
            .await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ok": true})))
            .expect(u64::from(alternate))
            .mount(&mock)
            .await;
        let result = test_client_with_rest_alternate(&mock.uri())
            .get_json_value("bug/1")
            .await;
        if alternate {
            assert_eq!(result.unwrap()["ok"], true);
        } else {
            let error = result.unwrap_err();
            let detail = error.structured_detail();
            assert_eq!(detail["status"], 401);
            assert_eq!(detail["kind"], "request");
            assert!(
                matches!(error.underlying(), BzrError::Api { code: actual, message }
                if *actual == code && message == "first")
            );
        }
    }
}

#[tokio::test]
async fn initial_positional_array_remains_eligible_and_keeps_original_error() {
    let mock = MockServer::start().await;
    mount_auth_fallback(
        &mock,
        ResponseTemplate::new(401).set_body_json(serde_json::json!([true, 102, "original"])),
        login_required(),
    )
    .await;
    let err = test_client_with_rest_alternate(&mock.uri())
        .get_json_value("bug/1")
        .await
        .unwrap_err();
    assert!(
        matches!(err.underlying(), BzrError::Api { code: 102, message } if message == "original")
    );
}

#[tokio::test]
async fn initial_auth_refusal_is_reclassified_after_a_transient_retry() {
    let mock = MockServer::start().await;
    for response in [
        login_required(),
        ResponseTemplate::new(429).insert_header("Retry-After", "0"),
        ResponseTemplate::new(401).set_body_json(bugzilla_error(102, "last")),
    ] {
        Mock::given(method("GET"))
            .respond_with(response)
            .up_to_n_times(1)
            .expect(1)
            .mount(&mock)
            .await;
    }
    let mut client = test_client_with_rest_alternate(&mock.uri());
    client.set_retry_max(1);
    let err = client.get_json_value("bug/1").await.unwrap_err();
    assert!(matches!(err.underlying(), BzrError::Api { code: 102, message } if message == "last"));
    assert_eq!(mock.received_requests().await.unwrap().len(), 3);
}

enum FixtureBody {
    LoginRequired,
    Interrupted,
    Oversized,
}

async fn serve_fixture_refusal(stream: tokio::net::TcpStream, body: &FixtureBody) {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    loop {
        line.clear();
        assert_ne!(reader.read_line(&mut line).await.unwrap(), 0);
        if line == "\r\n" {
            break;
        }
    }

    let login = br#"{"error":true,"code":410,"message":"first"}"#;
    let length = match body {
        FixtureBody::LoginRequired => login.len() as u64,
        FixtureBody::Interrupted => 3,
        FixtureBody::Oversized => crate::http::MAX_RESPONSE_BODY_BYTES + 1,
    };
    let headers = format!(
        "HTTP/1.1 401 Unauthorized\r\nConnection: close\r\nContent-Length: {length}\r\n\r\n"
    );
    let stream = reader.get_mut();
    stream.write_all(headers.as_bytes()).await.unwrap();
    match body {
        FixtureBody::LoginRequired => stream.write_all(login).await.unwrap(),
        FixtureBody::Interrupted => stream.write_all(b"x").await.unwrap(),
        FixtureBody::Oversized => {
            const CHUNK: &[u8; 8192] = &[b' '; 8192];
            let size = usize::try_from(length).unwrap();
            for _ in 0..size / CHUNK.len() {
                stream.write_all(CHUNK).await.unwrap();
            }
            stream
                .write_all(&CHUNK[..size % CHUNK.len()])
                .await
                .unwrap();
        }
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "the disposable HTTP fixture needs no client credential context"
)]
async fn auth_read_error(responses: &'static [FixtureBody]) -> BzrError {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut client =
        test_client_with_rest_alternate(&format!("http://{}", listener.local_addr().unwrap()));
    client.set_retry_max(1);
    let fixture = tokio::spawn(async move {
        for response in responses {
            let (stream, _) = listener.accept().await.unwrap();
            serve_fixture_refusal(stream, response).await;
        }
        listener.into_std().unwrap()
    });
    let exchange = async {
        let err = client.get_json_value("bug/1").await.unwrap_err();
        // Keep the listener bound until the client finishes: an unexpected replay
        // would queue here or wait for a response and hit the exchange deadline.
        let listener = fixture.await.unwrap();
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        err
    };
    tokio::time::timeout(std::time::Duration::from_secs(30), exchange)
        .await
        .unwrap()
}

#[tokio::test]
async fn initial_oversized_auth_refusal_preserves_status() {
    let err = auth_read_error(&[FixtureBody::Oversized]).await;
    assert!(
        matches!(err.underlying(), BzrError::ResponseTooLarge { operation, limit_bytes, status: Some(401) }
        if operation == "error response" && *limit_bytes == crate::http::MAX_RESPONSE_BODY_BYTES)
    );
}

#[tokio::test]
async fn initial_or_alternate_interrupted_body_returns_the_initial_error() {
    let err = auth_read_error(&[FixtureBody::Interrupted]).await;
    assert!(
        matches!(err.underlying(), BzrError::HttpStatus { status: 401, body } if body.contains("failed to read"))
    );
    let err = auth_read_error(&[FixtureBody::LoginRequired, FixtureBody::Interrupted]).await;
    assert!(matches!(err.underlying(), BzrError::Api { code: 410, message } if message == "first"));
}

fn auth_variant_clients(uri: &str) -> Vec<(&'static str, BugzillaClient)> {
    let mut bearer = test_client(uri);
    bearer.auth = Some(PreparedAuth::Bearer(HeaderValue::from_static(
        "Bearer test-key",
    )));
    let token = BugzillaClient::new(BugzillaClientConfig {
        base_url: uri,
        credential: None,
        token: Some("login-token"),
        auth_method: None,
        api_mode: ApiMode::Rest,
        email_hint: None,
        server_name: "test",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap();
    vec![
        ("anonymous", test_client_anon(uri)),
        ("header", test_client(uri)),
        ("query", test_client_query_param(uri)),
        ("query with alternate", test_client_with_rest_alternate(uri)),
        ("bearer", bearer),
        ("token", token),
    ]
}

#[tokio::test]
async fn retry_and_method_rules_hold_for_every_auth_variant() {
    let mock = MockServer::start().await;
    for (verb, budget, sends, recovers) in [
        (Method::GET, 0, 1, false),
        (Method::GET, 1, 2, true),
        (Method::POST, 0, 1, false),
        (Method::POST, 1, 1, false),
    ] {
        for (name, mut client) in auth_variant_clients(&mock.uri()) {
            mock.reset().await;
            Mock::given(wiremock::matchers::any())
                .respond_with(ResponseTemplate::new(503).insert_header("Retry-After", "0"))
                .up_to_n_times(1)
                .with_priority(1)
                .mount(&mock)
                .await;
            Mock::given(wiremock::matchers::any())
                .respond_with(ResponseTemplate::new(200).set_body_json(bug_ok_body()))
                .with_priority(2)
                .mount(&mock)
                .await;
            client.set_retry_max(budget);
            let request = client.http.request(verb.clone(), client.url("bug/1"));
            let result = client.send_read(client.apply_auth(request)).await;
            let case = format!("{name} {verb} budget {budget}");
            assert_eq!(result.is_ok(), recovers, "{case}");
            assert_eq!(
                mock.received_requests().await.unwrap().len(),
                sends,
                "{case}"
            );
        }
    }
}

#[tokio::test]
async fn send_returns_a_builder_error_without_sending() {
    let mock = MockServer::start().await;
    let client = test_client(&mock.uri());
    // A URL with no host fails to build, and reqwest attaches the URL to that error.
    for label in [None, Some("fixture label")] {
        let builder = client.http.get("unix:/private/bug/1");
        let error = client
            .send_with_diagnostic_label(builder, label)
            .await
            .unwrap_err();
        let BzrError::Http(inner) = &error else {
            panic!("expected a transport error, got {error:?}");
        };
        assert!(inner.is_builder(), "{error:?}");
        assert_eq!(inner.url().is_some(), label.is_none(), "{error:?}");
    }
    assert!(mock.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn pinned_header_hint_ignores_non_header_credentials_and_unclassified_bodies() {
    let bodies = [
        r#"{"error":false,"code":102,"message":"refused"}"#,
        r#"{"error":true,"message":"refused"}"#,
        r#"[true,102,"refused"]"#,
        "not JSON",
    ];
    for body in bodies {
        let mock = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/rest/bug/1"))
            .respond_with(ResponseTemplate::new(401).set_body_string(body))
            .expect(1)
            .mount(&mock)
            .await;
        let mut client = test_client(&mock.uri());
        client.pinned_auth_method = Some(AuthMethod::Header);
        let error = client.get_json_value("bug/1").await.unwrap_err();
        assert!(
            !error.to_string().contains("Hint: stock Bugzilla"),
            "{body}"
        );
        assert_eq!(mock.received_requests().await.unwrap().len(), 1);
    }
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(401).set_body_json(bugzilla_error(102, "refused")))
        .expect(1)
        .mount(&mock)
        .await;
    let mut client = test_client_anon(&mock.uri());
    client.pinned_auth_method = Some(AuthMethod::Header);
    let error = client.get_json_value("bug/1").await.unwrap_err();
    assert!(!error.to_string().contains("Hint: stock Bugzilla"));
}

#[tokio::test]
async fn pinned_header_hint_preserves_mutation_refusal_without_replay() {
    let mock = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/rest/bug/1"))
        .respond_with(ResponseTemplate::new(401).set_body_json(bugzilla_error(102, "refused")))
        .expect(1)
        .mount(&mock)
        .await;
    let mut client = test_client(&mock.uri());
    client.pinned_auth_method = Some(AuthMethod::Header);
    let error = client
        .put_json("bug/1", &serde_json::json!({}))
        .await
        .unwrap_err();
    assert_eq!(error.exit_code(), 4);
    assert_eq!(error.structured_detail()["api_code"], 102);
    assert!(error.to_string().contains("Hint: stock Bugzilla"));
    assert_eq!(mock.received_requests().await.unwrap().len(), 1);
}
