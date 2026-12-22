#![expect(clippy::unwrap_used)]

use super::*;

#[test]
fn build_tls_client_default_succeeds() {
    let client = build_tls_client(&TlsConfig::default(), crate::http::REQUEST_TIMEOUT);
    assert!(client.is_ok());
}

#[test]
fn build_tls_client_insecure_succeeds() {
    let config = TlsConfig {
        insecure: true,
        ..Default::default()
    };
    assert!(build_tls_client(&config, crate::http::REQUEST_TIMEOUT).is_ok());
}

#[test]
fn build_tls_client_pinned_succeeds() {
    let config = TlsConfig {
        pin_sha256: Some(crate::tls::fingerprint::compute_fingerprint(b"test")),
        server_name: Some("test".into()),
        ..Default::default()
    };
    assert!(build_tls_client(&config, crate::http::REQUEST_TIMEOUT).is_ok());
}

#[test]
fn build_no_redirect_tls_client_reuses_verification_modes() {
    let insecure = TlsConfig {
        insecure: true,
        ..Default::default()
    };
    assert!(build_no_redirect_tls_client(&insecure, crate::http::REQUEST_TIMEOUT).is_ok());

    let pinned = TlsConfig {
        pin_sha256: Some(crate::tls::fingerprint::compute_fingerprint(b"strict")),
        pin_issuer_der: Some(base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            b"issuer",
        )),
        server_name: Some("strict.test".into()),
        ..Default::default()
    };
    assert!(build_no_redirect_tls_client(&pinned, crate::http::REQUEST_TIMEOUT).is_ok());

    let missing_ca = TlsConfig {
        ca_cert_path: Some("/nonexistent/strict-ca.pem".into()),
        ..Default::default()
    };
    assert!(build_no_redirect_tls_client(&missing_ca, crate::http::REQUEST_TIMEOUT).is_err());
}

#[test]
fn build_tls_client_bad_pin_fails() {
    let config = TlsConfig {
        pin_sha256: Some("not-a-valid-pin".into()),
        ..Default::default()
    };
    assert!(build_tls_client(&config, crate::http::REQUEST_TIMEOUT).is_err());
}

#[test]
fn build_tls_client_missing_ca_cert_fails() {
    let config = TlsConfig {
        ca_cert_path: Some("/nonexistent/ca.pem".into()),
        ..Default::default()
    };
    let err = build_tls_client(&config, crate::http::REQUEST_TIMEOUT).unwrap_err();
    assert!(
        err.to_string().contains("failed to read"),
        "should report missing file: {err}"
    );
}

#[tokio::test]
async fn no_redirect_tls_client_stops_at_same_host_redirect() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/start"))
        .respond_with(ResponseTemplate::new(302).insert_header("location", "/landed"))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/landed"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&server)
        .await;

    let client =
        build_no_redirect_tls_client(&TlsConfig::default(), crate::http::REQUEST_TIMEOUT).unwrap();
    let response = client
        .get(format!("{}/start", server.uri()))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::FOUND);
}

/// Stand up two loopback mock servers where `origin` issues a `301` to a
/// different host (`127.0.0.1` vs `localhost`) so a followed redirect is
/// genuinely cross-host. Returns `(origin, target)`; `target` records every
/// request that reaches it.
async fn cross_host_redirect_pair() -> (wiremock::MockServer, wiremock::MockServer) {
    use wiremock::matchers::any;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let target = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(200))
        .mount(&target)
        .await;
    let target_port = target.address().port();

    let origin = MockServer::start().await;
    let location = format!("http://localhost:{target_port}/landed");
    Mock::given(any())
        .respond_with(ResponseTemplate::new(301).insert_header("location", location.as_str()))
        .mount(&origin)
        .await;

    (origin, target)
}

#[tokio::test]
async fn api_key_header_not_forwarded_across_cross_host_redirect() {
    let (origin, target) = cross_host_redirect_pair().await;
    let client = build_tls_client(&TlsConfig::default(), crate::http::REQUEST_TIMEOUT).unwrap();

    // Mirror the real client's header-auth attach.
    let _ = client
        .get(format!("{}/start", origin.uri()))
        .header(crate::bugzilla_auth::AUTH_HEADER_NAME, "SECRET-API-KEY")
        .send()
        .await;

    let leaked = target.received_requests().await.unwrap().iter().any(|r| {
        r.headers
            .contains_key(crate::bugzilla_auth::AUTH_HEADER_NAME)
    });
    assert!(
        !leaked,
        "API key header must not be forwarded to a different host across a redirect"
    );
}

#[tokio::test]
async fn api_key_query_param_not_forwarded_across_cross_host_redirect() {
    let (origin, target) = cross_host_redirect_pair().await;
    let client = build_tls_client(&TlsConfig::default(), crate::http::REQUEST_TIMEOUT).unwrap();

    let _ = client
        .get(format!("{}/start", origin.uri()))
        .query(&[(crate::bugzilla_auth::AUTH_QUERY_PARAM, "SECRET-QP-KEY")])
        .send()
        .await;

    let leaked = target.received_requests().await.unwrap().iter().any(|r| {
        r.url
            .query()
            .is_some_and(|q| q.contains(crate::bugzilla_auth::AUTH_QUERY_PARAM))
    });
    assert!(
        !leaked,
        "API key query param must not be forwarded to a different host across a redirect"
    );
}

#[tokio::test]
async fn same_host_redirect_is_followed_with_credentials() {
    use wiremock::matchers::{any, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    // A single server that 301s /start -> /landed on itself: a genuinely
    // same-host (same host AND port) redirect, which the policy must follow
    // and over which the credential is legitimately retained.
    let server = MockServer::start().await;
    Mock::given(path("/start"))
        .respond_with(ResponseTemplate::new(301).insert_header("location", "/landed"))
        .mount(&server)
        .await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;

    let client = build_tls_client(&TlsConfig::default(), crate::http::REQUEST_TIMEOUT).unwrap();
    let resp = client
        .get(format!("{}/start", server.uri()))
        .header(crate::bugzilla_auth::AUTH_HEADER_NAME, "SECRET-API-KEY")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200, "same-host redirect should be followed");

    let landed_with_key = server.received_requests().await.unwrap().iter().any(|r| {
        r.url.path() == "/landed"
            && r.headers
                .contains_key(crate::bugzilla_auth::AUTH_HEADER_NAME)
    });
    assert!(
        landed_with_key,
        "same-host redirect should reach /landed carrying the API key header"
    );
}

#[test]
fn redirect_origin_policy() {
    let mut failures = Vec::new();
    for (initial, target, allowed) in [
        (
            "https://example.com:8443/start",
            "http://example.com:8443/next",
            false,
        ),
        (
            "http://example.com:8000/",
            "http://example.com:8001/",
            false,
        ),
        ("https://example.com/", "https://other.example/", false),
        ("http://example.com/", "https://example.com/", false),
        ("https://example.com/", "https://example.com:443/next", true),
        ("http://example.com/", "http://example.com:80/next", true),
        ("https://EXAMPLE.com/", "https://example.com/next?q=x", true),
        ("data:text/plain,a", "data:text/plain,b", false),
    ] {
        let previous = [reqwest::Url::parse(initial).unwrap()];
        let target = reqwest::Url::parse(target).unwrap();
        if validate_redirect(&previous, &target).is_ok() != allowed {
            failures.push((initial, target, allowed));
        }
    }
    let target = reqwest::Url::parse("https://example.com/").unwrap();
    assert!(validate_redirect(&[], &target).is_err());
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn redirect_origin_policy_uses_initial_origin() {
    let target = reqwest::Url::parse("https://example.com/").unwrap();
    let previous = [
        reqwest::Url::parse("http://example.com/").unwrap(),
        target.clone(),
    ];
    assert!(validate_redirect(&previous, &target).is_err());
}
#[test]
fn redirect_origin_policy_limit() {
    let target = reqwest::Url::parse("https://example.com/").unwrap();
    let previous = vec![target.clone(); MAX_REDIRECTS - 1];
    assert!(validate_redirect(&previous, &target).is_ok());
    let previous = vec![target.clone(); MAX_REDIRECTS];
    assert_eq!(
        validate_redirect(&previous, &target).unwrap_err(),
        "exceeded 10 redirects"
    );
}

#[test]
fn redirect_origin_policy_redacts_rejection() {
    let previous = [reqwest::Url::parse("https://example.com/").unwrap()];
    let target = reqwest::Url::parse(
        "http://user:password@other.example/private?Bugzilla_api_key=synthetic-key)tail\
         &Bugzilla_token=synthetic-token)tail#fragment",
    )
    .unwrap();
    let error = validate_redirect(&previous, &target).unwrap_err();
    assert_eq!(
        error,
        "refusing to follow cross-origin redirect to http://other.example (would leak credentials)"
    );
}

#[test]
fn redirect_upgrade_diagnostic() {
    for (initial, destination, upgrade) in [
        ("http://example.com/", "https://example.com/", true),
        ("http://example.com:80/", "https://example.com:443/", true),
        (
            "http://example.com:8443/",
            "https://example.com:8443/",
            true,
        ),
        ("http://example.com:443/", "https://example.com/", true),
        ("http://example.com/", "https://example.com:80/", true),
        (
            "http://example.com:8000/",
            "https://example.com:8443/",
            false,
        ),
        ("http://example.com/", "https://example.com:8443/", false),
        ("http://example.com/", "https://other.example/", false),
        ("https://example.com/", "http://example.com/", false),
        ("https://example.com/", "https://example.com:8443/", false),
    ] {
        let previous = [reqwest::Url::parse(initial).unwrap()];
        let mut target = reqwest::Url::parse(destination).unwrap();
        target.set_username("synthetic-user").unwrap();
        target.set_password(Some("synthetic-password")).unwrap();
        target.set_path("/private");
        target.set_query(Some("Bugzilla_api_key=synthetic-key"));
        target.set_fragment(Some("private-fragment"));
        let origin = target.origin().ascii_serialization();
        let expected = if upgrade {
            format!(
                "refusing to follow redirect to {origin}: server redirects to HTTPS; \
                 configure the server URL with https:// to avoid sending credentials over HTTP"
            )
        } else {
            format!("refusing to follow cross-origin redirect to {origin} (would leak credentials)")
        };
        assert_eq!(
            validate_redirect(&previous, &target).unwrap_err(),
            expected,
            "{initial} -> {destination}"
        );
    }
}

#[test]
fn redirect_shared_origin_cases() {
    let cases: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/fixtures/server_urls.json")).unwrap();
    for case in cases["origins"].as_array().unwrap() {
        let previous = [reqwest::Url::parse(case["initial"].as_str().unwrap()).unwrap()];
        let target = reqwest::Url::parse(case["target"].as_str().unwrap()).unwrap();
        assert_eq!(
            validate_redirect(&previous, &target).is_ok(),
            case["same"].as_bool().unwrap(),
            "{case}"
        );
    }
}
