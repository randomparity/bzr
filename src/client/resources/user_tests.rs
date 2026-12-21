#![expect(clippy::unwrap_used)]

use wiremock::matchers::{body_json, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::client::test_helpers::{test_client, test_client_hybrid};
use crate::client::{UserDetailLevel, USER_FIELDS_DETAILED};
use crate::server_url::encode_path;
use crate::types::{CreateUserParams, UpdateUserParams};

#[tokio::test]
async fn whoami_returns_user_info() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": 42,
            "name": "alice@example.com",
            "real_name": "Alice",
            "login": "alice@example.com"
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let who = client.whoami().await.unwrap();
    assert_eq!(who.id, 42);
    assert_eq!(who.name.as_deref(), Some("alice@example.com"));
    assert_eq!(who.real_name.as_deref(), Some("Alice"));
}

#[tokio::test]
async fn login_and_logout_use_rest_token_parameters() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/login"))
        .and(query_param("login", "alice@example.test"))
        .and(query_param("password", "secret"))
        .and(query_param("restrict_login", "1"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"token": "token-1"})),
        )
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/logout"))
        .and(query_param("Bugzilla_token", "token-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({})))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let token = client
        .login("alice@example.test", "secret", true)
        .await
        .unwrap();
    client.logout(&token).await.unwrap();
}

#[tokio::test]
async fn whoami_missing_email_names_named_and_inline_recovery() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&mock)
        .await;

    let error = test_client(&mock.uri())
        .whoami()
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("Bugzilla 5.0/5.2"), "{error}");
    assert!(
        error.contains("5.3+/BMO-derived") && error.contains("native whoami"),
        "{error}"
    );
    assert!(
        error.contains("config set-server <name> --url <url> --email <email>")
            && error.contains("preserving its existing options"),
        "{error}"
    );
    assert!(error.contains("--server-email"), "{error}");
}

#[tokio::test]
async fn search_users_returns_matches() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "users": [
                {"id": 1, "name": "alice@example.com", "real_name": "Alice", "email": "alice@example.com"},
                {"id": 2, "name": "bob@example.com", "real_name": "Bob", "email": "bob@example.com"}
            ]
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let users = client
        .search_users("example", UserDetailLevel::Basic)
        .await
        .unwrap();
    assert_eq!(users.len(), 2);
    assert_eq!(users[0].name.as_deref(), Some("alice@example.com"));
    assert_eq!(users[1].real_name.as_deref(), Some("Bob"));
}

#[tokio::test]
async fn search_users_empty() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"users": []})))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let users = client
        .search_users("nobody", UserDetailLevel::Basic)
        .await
        .unwrap();
    assert!(users.is_empty());
}

#[tokio::test]
async fn search_users_details_sends_include_fields() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .and(query_param("match", "alice"))
        .and(query_param("include_fields", USER_FIELDS_DETAILED))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "users": [{
                "id": 1,
                "name": "alice@example.com",
                "real_name": "Alice",
                "email": "alice@example.com",
                "can_login": true,
                "groups": [{"id": 10, "name": "admin", "description": "Admins"}]
            }]
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let users = client
        .search_users("alice", UserDetailLevel::Detailed)
        .await
        .unwrap();
    assert_eq!(users.len(), 1);
    assert_eq!(users[0].can_login, Some(true));
    assert_eq!(users[0].groups.len(), 1);
    assert_eq!(users[0].groups[0].name.as_deref(), Some("admin"));
}

#[tokio::test]
async fn create_user_returns_string_id() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/user"))
        .and(body_json(serde_json::json!({
            "email": "new@example.com",
            "full_name": "New User",
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({"id": "99"})))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = CreateUserParams {
        email: "new@example.com".into(),
        login: None,
        full_name: Some("New User".into()),
        password: None,
    };
    let id = client.create_user(&params).await.unwrap();
    assert_eq!(id, 99);
}

#[tokio::test]
async fn create_user_forbidden() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/user"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "error": true,
            "code": 51,
            "message": "You are not authorized."
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = CreateUserParams {
        email: "x@x.com".into(),
        login: None,
        full_name: None,
        password: None,
    };
    let err = client.create_user(&params).await.unwrap_err();
    assert!(err.to_string().contains("not authorized"));
}

#[tokio::test]
async fn hybrid_create_user_api_error_does_not_fall_back() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/user"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "error": true,
            "code": 51,
            "message": "You are not authorized."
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
    let params = CreateUserParams {
        email: "x@x.com".into(),
        login: None,
        full_name: None,
        password: None,
    };
    let err = client.create_user(&params).await.unwrap_err();
    assert!(
        err.to_string().contains("not authorized"),
        "expected auth error, got: {err}"
    );
}

#[tokio::test]
async fn hybrid_create_user_with_login_uses_xmlrpc_directly() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/user"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(200).set_body_string(
            "<?xml version=\"1.0\"?><methodResponse><params><param><value><struct>\
                <member><name>id</name><value><int>4242</int></value></member>\
            </struct></value></param></params></methodResponse>",
        ))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client_hybrid(&mock.uri());
    let params = CreateUserParams {
        email: "new@example.com".into(),
        login: Some("new-user".into()),
        full_name: Some("New".into()),
        password: None,
    };
    let id = client.create_user(&params).await.unwrap();
    assert_eq!(id, 4242);
}

#[tokio::test]
async fn hybrid_create_user_http_errors_do_not_fall_back() {
    for status in [429, 500, 503, 404, 405] {
        let mock = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/rest/user"))
            .respond_with(ResponseTemplate::new(status).set_body_string("creation refused"))
            .expect(1)
            .mount(&mock)
            .await;
        Mock::given(method("POST"))
            .and(path("/xmlrpc.cgi"))
            .respond_with(ResponseTemplate::new(200).set_body_string(
                "<?xml version=\"1.0\"?><methodResponse><params><param><value><struct>\
                    <member><name>id</name><value><int>4242</int></value></member>\
                </struct></value></param></params></methodResponse>",
            ))
            .expect(0)
            .mount(&mock)
            .await;

        let client = test_client_hybrid(&mock.uri());
        let params = CreateUserParams {
            email: "new@example.com".into(),
            login: None,
            full_name: None,
            password: None,
        };
        let error = client.create_user(&params).await.unwrap_err();
        assert_eq!(
            error.to_string(),
            format!("HTTP {status}: creation refused")
        );
        assert_eq!(error.exit_code(), 5);
    }
}

#[tokio::test]
async fn hybrid_create_user_rest_success_does_not_call_xmlrpc() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/user"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 42})))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&mock)
        .await;
    let params = CreateUserParams {
        email: "new@example.com".into(),
        login: None,
        full_name: None,
        password: None,
    };
    assert_eq!(
        test_client_hybrid(&mock.uri())
            .create_user(&params)
            .await
            .unwrap(),
        42
    );
}

#[tokio::test]
async fn hybrid_create_user_malformed_success_does_not_fall_back() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/user"))
        .respond_with(ResponseTemplate::new(200).set_body_string("not JSON"))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&mock)
        .await;
    let params = CreateUserParams {
        email: "new@example.com".into(),
        login: None,
        full_name: None,
        password: None,
    };
    let error = test_client_hybrid(&mock.uri())
        .create_user(&params)
        .await
        .unwrap_err();
    assert_eq!(error.error_type(), "deserialize");
}

#[tokio::test]
async fn hybrid_create_user_connection_loss_after_receipt_does_not_fall_back() {
    use std::error::Error as _;
    use std::io::Read as _;

    const MAX_HEADER_BYTES: usize = 16 * 1024;

    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(200).set_body_string(
            "<?xml version=\"1.0\"?><methodResponse><params><param><value><struct>\
                <member><name>id</name><value><int>4242</int></value></member>\
            </struct></value></param></params></methodResponse>",
        ))
        .expect(0)
        .mount(&mock)
        .await;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut client = test_client_hybrid(&mock.uri());
    // Keep XML-RPC observable independently of the REST socket being closed.
    client.base_url = format!("http://{}", listener.local_addr().unwrap());
    let params = CreateUserParams {
        email: "new@example.com".into(),
        login: None,
        full_name: None,
        password: None,
    };
    let body = serde_json::to_vec(&params).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "bounded test-only HTTP peer; bzr stays on the current-thread runtime"
    )]
    let peer = std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + crate::http::REQUEST_TIMEOUT;
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(error) => {
                    assert_eq!(error.kind(), std::io::ErrorKind::WouldBlock);
                    assert!(
                        std::time::Instant::now() < deadline,
                        "REST POST never arrived"
                    );
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            }
        };
        stream.set_nonblocking(false).unwrap();
        let request_limit = MAX_HEADER_BYTES + body.len();
        let mut request = Vec::new();
        let mut chunk = [0_u8; 1024];
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            assert!(!remaining.is_zero(), "REST fixture deadline expired");
            stream.set_read_timeout(Some(remaining)).unwrap();
            let count = stream.read(&mut chunk).unwrap();
            assert_ne!(count, 0, "REST socket closed before the full POST arrived");
            assert!(
                request.len() + count <= request_limit,
                "REST request exceeds fixture limit"
            );
            request.extend_from_slice(&chunk[..count]);
            if let Some(header_end) = request.windows(4).position(|bytes| bytes == b"\r\n\r\n") {
                assert!(
                    header_end + 4 <= MAX_HEADER_BYTES,
                    "REST fixture header too large"
                );
                if request.len() >= header_end + 4 + body.len() {
                    break;
                }
            } else {
                assert!(
                    request.len() <= MAX_HEADER_BYTES,
                    "REST fixture header too large"
                );
            }
        }
        assert!(
            std::time::Instant::now() < deadline,
            "REST fixture deadline expired"
        );
        assert!(request.starts_with(b"POST /rest/user HTTP/1.1\r\n"));
        assert!(request.ends_with(&body));
    });
    let result = client.create_user(&params).await;
    peer.join().unwrap();
    let error = result.unwrap_err();
    let request_error = error
        .source()
        .unwrap()
        .downcast_ref::<reqwest::Error>()
        .unwrap();
    assert!(!request_error.is_timeout(), "{error}");
    assert_eq!(error.error_type(), "http");
}

#[tokio::test]
async fn rest_identifier_update_user_sends_put() {
    let mock = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/rest/user/alice%2Bqa%40example%2Ecom"))
        .and(body_json(serde_json::json!({
            "full_name": "Alice Smith",
            "names": ["alice+qa@example.com"],
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "users": [{"id": 1, "changes": {}}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = UpdateUserParams {
        names: Some(vec!["alice+qa@example.com".into()]),
        real_name: Some("Alice Smith".into()),
        ..Default::default()
    };
    client
        .update_user("alice+qa@example.com", &params)
        .await
        .unwrap();
}

#[tokio::test]
async fn update_user_forbidden() {
    let mock = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path(format!(
            "/rest/user/{}",
            encode_path("alice@example.com")
        )))
        .respond_with(ResponseTemplate::new(403).set_body_json(serde_json::json!({
            "error": true,
            "code": 51,
            "message": "You are not authorized."
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = UpdateUserParams::default();
    let err = client
        .update_user("alice@example.com", &params)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("not authorized"));
}

#[tokio::test]
async fn recovery_response_whoami_preserves_exact_fallback_predicate_and_no_email_context() {
    for (code, expected) in [(Some(102), 102), (Some(32614), 32614), (None, 32614)] {
        let mock = MockServer::start().await;
        let mut response = ResponseTemplate::new(404);
        if let Some(code) = code {
            response = response.set_body_json(
                serde_json::json!({"error": true, "code": code, "message": "fault"}),
            );
        }
        Mock::given(method("GET"))
            .and(path("/rest/whoami"))
            .respond_with(response)
            .expect(1)
            .mount(&mock)
            .await;
        let error = crate::client::test_helpers::test_client(&mock.uri())
            .whoami()
            .await
            .unwrap_err();
        assert_eq!(error.api_code(), Some(expected));
        assert_eq!(error.structured_detail()["status"], 404);
        assert_eq!(error.structured_detail()["kind"], "request");
        assert_eq!(error.structured_detail()["transient"], false);
    }
}

#[tokio::test]
async fn recovery_response_whoami_uses_email_lookup_failure_context() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/whoami"))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "error": true, "code": 32614, "message": "missing endpoint"
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .respond_with(
            ResponseTemplate::new(503)
                .insert_header("Retry-After", "12")
                .set_body_string("temporary lookup refusal"),
        )
        .expect(1)
        .mount(&mock)
        .await;
    let mut client = test_client(&mock.uri());
    client.email_hint = Some("reader@example.test".into());
    let error = client.whoami().await.unwrap_err();
    assert_eq!(error.exit_code(), 5);
    assert_eq!(error.error_type(), "http");
    assert_eq!(error.http_status(), Some(503));
    assert_eq!(error.api_code(), None);
    let detail = error.structured_detail();
    assert_eq!(detail["status"], 503);
    assert_eq!(detail["kind"], "request");
    assert_eq!(detail["transient"], true);
    assert_eq!(detail["retry_after_secs"], 12);
    assert!(!detail.contains_key("api_code"));
}

#[tokio::test]
async fn credential_binding_rest_request_uses_canonical_password_wire_name() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/user"))
        .and(body_json(serde_json::json!({
            "email": "synthetic@example.test",
            "password": "synthetic-fixture-password",
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({"id": 99})))
        .expect(1)
        .mount(&mock)
        .await;
    let params = CreateUserParams {
        email: "synthetic@example.test".into(),
        login: None,
        full_name: None,
        password: Some("synthetic-fixture-password".into()),
    };
    let id = test_client(&mock.uri()).create_user(&params).await.unwrap();
    assert_eq!(id, 99);
    assert_eq!(
        serde_json::to_value(&params).unwrap()[crate::bugzilla_auth::PASSWORD_PARAM],
        "synthetic-fixture-password"
    );
}
