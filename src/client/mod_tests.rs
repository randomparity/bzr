#![expect(clippy::unwrap_used)]

use super::*;

#[test]
fn id_response_deserializes_string_id() {
    let response: IdResponse = serde_json::from_str(r#"{"id":"42"}"#).unwrap();
    assert_eq!(response.id, 42);
}

#[test]
fn id_response_rejects_malformed_ids() {
    for json in [r#"{"id":"-1"}"#, r#"{"id":1.5}"#, r#"{"id":true}"#] {
        assert!(serde_json::from_str::<IdResponse>(json).is_err(), "{json}");
    }
}

#[test]
fn new_trims_trailing_slash_and_keeps_email_hint() {
    let client = BugzillaClient::new(BugzillaClientConfig {
        base_url: "https://bugzilla.example.com/",
        credential: Some("test-key"),
        token: None,
        auth_method: Some(AuthMethod::Header),
        api_mode: ApiMode::Rest,
        email_hint: Some("user@example.com"),
        server_name: "prod",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap();

    assert_eq!(client.base_url, "https://bugzilla.example.com");
    assert_eq!(client.email_hint.as_deref(), Some("user@example.com"));
    assert_eq!(client.server_name(), "prod");
}

#[test]
fn auth_mode_reflects_credential_presence() {
    let credentialed = test_helpers::test_client("https://bugzilla.example.com");
    assert_eq!(credentialed.auth_mode(), crate::types::AuthMode::ApiKey);

    let anonymous = test_helpers::test_client_anon("https://bugzilla.example.com");
    assert_eq!(anonymous.auth_mode(), crate::types::AuthMode::Anonymous);

    let token = BugzillaClient::new(BugzillaClientConfig {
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
    assert_eq!(token.auth_mode(), crate::types::AuthMode::Token);
}

#[test]
fn token_client_rejects_non_rest_api_modes() {
    for api_mode in [ApiMode::XmlRpc, ApiMode::Hybrid] {
        let result = BugzillaClient::new(BugzillaClientConfig {
            base_url: "https://bugzilla.example.com",
            credential: None,
            token: Some("login-token"),
            auth_method: None,
            api_mode,
            email_hint: None,
            server_name: "test",
            tls_config: &crate::tls::TlsConfig::default(),
            request_timeout: crate::http::REQUEST_TIMEOUT,
            retry_max: 0,
        });
        assert!(matches!(
            result,
            Err(BzrError::Config(ref message)) if message.contains("REST only")
        ));
    }
}

#[tokio::test]
async fn new_retains_a_no_redirect_client_for_strict_operations() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/start"))
        .respond_with(ResponseTemplate::new(302).insert_header("location", "/landed"))
        .expect(2)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/landed"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;

    let client = BugzillaClient::new(BugzillaClientConfig {
        base_url: &server.uri(),
        credential: None,
        token: None,
        auth_method: None,
        api_mode: ApiMode::Rest,
        email_hint: None,
        server_name: "test",
        tls_config: &crate::tls::TlsConfig {
            pin_sha256: Some(crate::tls::fingerprint::compute_fingerprint(
                b"redirect fixture",
            )),
            ..Default::default()
        },
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap();
    let url = format!("{}/start", server.uri());
    let ordinary_response = client.http.get(&url).send().await.unwrap();
    assert_eq!(ordinary_response.status(), reqwest::StatusCode::OK);

    let response = client.strict_http.get(url).send().await.unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::FOUND);
}

#[tokio::test]
async fn current_credentials_valid_login_proof_requires_configured_email_and_credential() {
    let server = wiremock::MockServer::start().await;

    let no_email = test_helpers::test_client(&server.uri());
    assert!(matches!(
        no_email.prove_current_credentials().await,
        Err(BzrError::Auth(_))
    ));

    let anonymous = BugzillaClient::new(BugzillaClientConfig {
        base_url: &server.uri(),
        credential: None,
        token: None,
        auth_method: None,
        api_mode: ApiMode::Rest,
        email_hint: Some("user@example.com"),
        server_name: "test",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap();
    assert!(matches!(
        anonymous.prove_current_credentials().await,
        Err(BzrError::Auth(_))
    ));
    assert!(server.received_requests().await.unwrap().is_empty());

    let empty_email = BugzillaClient::new(BugzillaClientConfig {
        base_url: &server.uri(),
        credential: Some("test-key"),
        token: None,
        auth_method: Some(AuthMethod::Header),
        api_mode: ApiMode::Rest,
        email_hint: Some(""),
        server_name: "test",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap();
    assert!(matches!(
        empty_email.prove_current_credentials().await,
        Err(BzrError::Auth(_))
    ));
    assert!(server.received_requests().await.unwrap().is_empty());

    let empty_credential = BugzillaClient::new(BugzillaClientConfig {
        base_url: &server.uri(),
        credential: Some(""),
        token: None,
        auth_method: Some(AuthMethod::Header),
        api_mode: ApiMode::Rest,
        email_hint: Some("user@example.com"),
        server_name: "test",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap();
    assert!(matches!(
        empty_credential.prove_current_credentials().await,
        Err(BzrError::Auth(_))
    ));
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn token_current_credentials_proof_uses_token_transport() {
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/valid_login"))
        .and(query_param("login", "user@example.com"))
        .and(query_param("Bugzilla_token", "login-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": true})))
        .expect(1)
        .mount(&server)
        .await;
    let client = BugzillaClient::new(BugzillaClientConfig {
        base_url: &server.uri(),
        credential: None,
        token: Some("login-token"),
        auth_method: None,
        api_mode: ApiMode::Rest,
        email_hint: Some("user@example.com"),
        server_name: "test",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap();

    client.prove_current_credentials().await.unwrap();
}

#[tokio::test]
async fn rest_identifier_rejection_happens_before_any_resource_request() {
    use crate::types::{UpdateGroupParams, UpdateProductParams, UpdateUserParams};

    let mock = wiremock::MockServer::start().await;
    let client = test_helpers::test_client(&mock.uri());

    for identifier in ["", ".", ".."] {
        let results = [
            (
                "classification",
                client.get_classification(identifier).await.map(drop),
            ),
            (
                "product",
                client
                    .update_product(identifier, &UpdateProductParams::default())
                    .await,
            ),
            (
                "group",
                client
                    .update_group(identifier, &UpdateGroupParams::default())
                    .await,
            ),
            (
                "user",
                client
                    .update_user(identifier, &UpdateUserParams::default())
                    .await,
            ),
            (
                "user",
                client.add_user_to_group(identifier, "editbugs").await,
            ),
            (
                "user",
                client.remove_user_from_group(identifier, "editbugs").await,
            ),
        ];
        for (resource, result) in results {
            let error = result.unwrap_err();
            assert_eq!(error.error_type(), "input");
            let detail = error.structured_detail();
            assert_eq!(detail["field"], resource);
            assert_eq!(detail["value"], identifier);
        }
    }

    assert!(mock.received_requests().await.unwrap().is_empty());
}
