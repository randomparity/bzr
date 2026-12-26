#![expect(clippy::unwrap_used)]

use super::{encode_path, encode_rest_identifier, rest, xmlrpc};
use serde::Deserialize;
use url::Url;

#[derive(Deserialize)]
struct Cases {
    bases: Vec<BaseCase>,
    identifiers: Vec<IdentifierCase>,
    origins: Vec<OriginCase>,
}

#[derive(Deserialize)]
struct BaseCase {
    base: String,
    rest: Option<String>,
    xmlrpc: Option<String>,
    origin: Option<String>,
    display: Option<String>,
}

#[derive(Deserialize)]
struct IdentifierCase {
    raw: String,
    encoded: String,
    valid_rest_identifier: bool,
}

fn cases() -> Cases {
    serde_json::from_str(include_str!("../tests/fixtures/server_urls.json")).unwrap()
}

#[test]
fn server_url_shared_bases_preserve_legacy_request_destinations() {
    for case in cases().bases {
        assert_eq!(
            Url::parse(&rest(&case.base, "bug")).ok().map(String::from),
            case.rest,
            "REST base {:?}",
            case.base
        );
        assert_eq!(
            Url::parse(&xmlrpc(&case.base)).ok().map(String::from),
            case.xmlrpc,
            "XML-RPC base {:?}",
            case.base
        );
    }
}

#[test]
fn server_url_shared_identifiers_preserve_exact_escaping_and_errors() {
    for case in cases().identifiers {
        assert_eq!(encode_path(&case.raw), case.encoded);
        let result = encode_rest_identifier(&case.raw, "product");
        if case.valid_rest_identifier {
            assert_eq!(result.unwrap(), case.encoded);
        } else {
            let error = result.unwrap_err();
            assert_eq!(error.exit_code(), 7);
            assert_eq!(
                error.to_string(),
                format!(
                    "product identifier {:?} cannot be used in a REST path. \
                     Supply a different identifier.",
                    case.raw
                )
            );
        }
    }
}

#[test]
fn server_url_prepared_base_matches_legacy_for_operation_suffixes() {
    for case in cases().bases {
        for path in [
            "bug",
            "bug/",
            "product/a%252Fb",
            "field/bug/%2E",
            "bug/%2E%2E",
        ] {
            let legacy = format!("{}/rest/{path}", case.base.trim_end_matches('/'));
            assert_eq!(Url::parse(&rest(&case.base, path)), Url::parse(&legacy));
        }
    }
}

#[test]
fn server_url_fallback_retains_exact_unusual_input_spelling() {
    for base in [
        "not a URL",
        "ftp://EXAMPLE.test/bz",
        "https://EXAMPLE.test/bz?x=1",
        "https://EXAMPLE.test/bz#fragment",
        "https://EXAMPLE.test:8443 ",
    ] {
        assert_eq!(rest(base, "bug"), format!("{base}/rest/bug"));
        assert_eq!(xmlrpc(base), format!("{base}/xmlrpc.cgi"));
    }
}

#[tokio::test]
async fn server_url_rest_and_xmlrpc_received_paths_preserve_installations_and_identifiers() {
    use crate::client::test_helpers::{test_client, test_http_client};
    use crate::types::product::UpdateProductParams;
    use crate::xmlrpc::protocol::XmlRpcClient;
    use wiremock::{matchers::any, Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({})))
        .mount(&server)
        .await;
    for suffix in [
        "",
        "/",
        "/bz",
        "/bz/",
        "/bz///",
        "/bz%20one/",
        "/bz ",
        "/bz\\",
        "/bz/.",
        "/bz/..",
    ] {
        let base = format!("{}{suffix}", server.uri());
        test_client(&base)
            .update_product("raw/a%2Fb-_.~", &UpdateProductParams::default())
            .await
            .unwrap();
        XmlRpcClient::new(test_http_client(), &base, Some("synthetic-xmlrpc-key"))
            .send_call("Bugzilla.version", std::collections::BTreeMap::new(), false)
            .await
            .unwrap();
        let requests = server.received_requests().await.unwrap();
        let rest_request = &requests[requests.len() - 2];
        let xmlrpc_request = &requests[requests.len() - 1];
        let expected_rest = Url::parse(&format!(
            "{}/rest/product/raw%2Fa%252Fb%2D%5F%2E%7E",
            base.trim_end_matches('/')
        ))
        .unwrap();
        let expected_xmlrpc =
            Url::parse(&format!("{}/xmlrpc.cgi", base.trim_end_matches('/'))).unwrap();
        assert_eq!(rest_request.url.path(), expected_rest.path(), "{base:?}");
        assert_eq!(
            xmlrpc_request.url.path(),
            expected_xmlrpc.path(),
            "{base:?}"
        );
        assert_eq!(rest_request.method, "PUT");
        assert_eq!(xmlrpc_request.method, "POST");
        assert_eq!(rest_request.headers["x-bugzilla-api-key"], "test-key");
        let body = String::from_utf8(xmlrpc_request.body.clone()).unwrap();
        assert!(body.contains("<name>Bugzilla_api_key</name>"));
        assert!(body.contains("synthetic-xmlrpc-key"));
    }
}

#[tokio::test]
async fn server_url_rest_query_values_and_fallback_received_destinations_stay_unchanged() {
    use crate::client::test_helpers::test_client_query_param;
    use wiremock::{matchers::any, Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.3"})),
        )
        .mount(&server)
        .await;
    for suffix in ["/bz%20one///", "/bz?existing=a%2Fb", "/bz#fragment"] {
        let base = format!("{}{suffix}", server.uri());
        let result = test_client_query_param(&base)
            .server_version()
            .await
            .unwrap();
        assert_eq!(result.version, "5.3");
        let mut expected =
            Url::parse(&format!("{}/rest/version", base.trim_end_matches('/'))).unwrap();
        expected.set_fragment(None);
        expected
            .query_pairs_mut()
            .append_pair("Bugzilla_api_key", "test-key");
        let requests = server.received_requests().await.unwrap();
        let request = requests.last().unwrap();
        assert_eq!(request.url.path(), expected.path(), "{base:?}");
        assert_eq!(request.url.query(), expected.query(), "{base:?}");
    }
}

#[tokio::test]
async fn server_url_anonymous_discovery_and_invalid_direct_sends_keep_error_timing() {
    use crate::client::auth::detect_server_settings_without_auth;
    use crate::client::test_helpers::{test_client_anon, test_http_client};
    use crate::types::transport::ApiMode;
    use crate::xmlrpc::protocol::XmlRpcClient;

    for base in [
        "not a URL",
        "ftp://EXAMPLE.test/bz",
        "https://example.test:8443 ",
    ] {
        // Constructors still accept the configured spelling; errors arise at the send boundary.
        let client = test_client_anon(base);
        let error = client.server_version().await.unwrap_err();
        assert_eq!(error.exit_code(), 5);
        assert_eq!(error.error_type(), "http");
        let client = XmlRpcClient::new(test_http_client(), base, None);
        let error = client
            .send_call("Bugzilla.version", std::collections::BTreeMap::new(), false)
            .await
            .unwrap_err();
        assert_eq!(error.exit_code(), 5);
        assert_eq!(error.error_type(), "http");
        let detected = detect_server_settings_without_auth(
            base,
            &crate::tls::TlsConfig::default(),
            crate::http::REQUEST_TIMEOUT,
        )
        .await
        .unwrap();
        assert_eq!(detected.server_version, None);
        assert_eq!(detected.api_mode, ApiMode::XmlRpc);
    }
}

#[tokio::test]
async fn server_url_whoami_and_version_probes_preserve_installation_paths() {
    use crate::client::auth::{detect_server_settings, detect_server_settings_without_auth};
    use crate::types::transport::AuthMethod;
    use wiremock::{matchers::path, Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(path("/bz%20one/rest/whoami"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": 1})))
        .mount(&server)
        .await;
    Mock::given(path("/bz%20one/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.3"})),
        )
        .mount(&server)
        .await;
    let base = format!("{}/bz%20one///", server.uri());
    let tls = crate::tls::TlsConfig::default();
    let detected = detect_server_settings(
        &base,
        "synthetic-probe-key",
        None,
        &tls,
        crate::http::REQUEST_TIMEOUT,
    )
    .await
    .unwrap();
    assert_eq!(detected.auth_method, Some(AuthMethod::Header));
    assert_eq!(detected.server_version.as_deref(), Some("5.3"));
    let anonymous = detect_server_settings_without_auth(&base, &tls, crate::http::REQUEST_TIMEOUT)
        .await
        .unwrap();
    assert_eq!(anonymous.server_version.as_deref(), Some("5.3"));
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 3);
    assert_eq!(requests[0].url.path(), "/bz%20one/rest/whoami");
    assert_eq!(requests[1].url.path(), "/bz%20one/rest/version");
    assert_eq!(requests[2].url.path(), "/bz%20one/rest/version");
    assert_eq!(
        requests[0].headers["x-bugzilla-api-key"],
        "synthetic-probe-key"
    );
    assert_eq!(
        requests[1].headers["x-bugzilla-api-key"],
        "synthetic-probe-key"
    );
    assert!(requests[1].url.query().is_none());
    assert!(requests[2].headers.get("x-bugzilla-api-key").is_none());
    assert!(requests[2].url.query().is_none());
}

#[tokio::test]
async fn server_url_valid_login_user_probes_and_current_proof_keep_paths_and_queries() {
    use crate::client::{auth::detect_server_settings, BugzillaClient, BugzillaClientConfig};
    use crate::types::transport::{ApiMode, AuthMethod};
    use wiremock::{matchers::path, Mock, MockServer, Request, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(path("/bz/rest/whoami"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    Mock::given(path("/bz/rest/valid_login"))
        .respond_with(|request: &Request| {
            let has_query_key = request
                .url
                .query_pairs()
                .any(|(name, value)| name == "Bugzilla_api_key" && value == "synthetic-key");
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": has_query_key}))
        })
        .mount(&server)
        .await;
    Mock::given(path("/bz/rest/user"))
        .respond_with(|request: &Request| {
            let authenticated = request.headers.contains_key("x-bugzilla-api-key")
                || request
                    .url
                    .query_pairs()
                    .any(|(name, _)| name == "Bugzilla_api_key");
            let users = if authenticated {
                vec!["synthetic-user"]
            } else {
                vec![]
            };
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"users": users}))
        })
        .mount(&server)
        .await;
    Mock::given(path("/bz/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.2"})),
        )
        .mount(&server)
        .await;
    let base = format!("{}/bz///", server.uri());
    let login = "synthetic+login/a%2F ü";
    let tls = crate::tls::TlsConfig::default();
    let detected = detect_server_settings(
        &base,
        "synthetic-key",
        Some(login),
        &tls,
        crate::http::REQUEST_TIMEOUT,
    )
    .await
    .unwrap();
    assert_eq!(detected.auth_method, Some(AuthMethod::Header));
    let client = BugzillaClient::new(BugzillaClientConfig {
        base_url: &base,
        credential: Some("synthetic-key"),
        token: None,
        auth_method: Some(AuthMethod::QueryParam),
        api_mode: ApiMode::Rest,
        email_hint: Some(login),
        server_name: "synthetic",
        tls_config: &tls,
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap();
    client.prove_current_credentials().await.unwrap();
    let requests = server.received_requests().await.unwrap();
    let login_requests: Vec<_> = requests
        .iter()
        .filter(|request| request.url.path() == "/bz/rest/valid_login")
        .collect();
    assert_eq!(login_requests.len(), 3);
    for request in login_requests {
        assert!(request
            .url
            .query_pairs()
            .any(|(name, value)| name == "login" && value == login));
    }
    let users: Vec<_> = requests
        .iter()
        .filter(|request| request.url.path() == "/bz/rest/user")
        .collect();
    assert_eq!(users.len(), 4);
    for request in users {
        assert!(request
            .url
            .query_pairs()
            .any(|(name, value)| name == "names" && value == login));
    }
}

fn profile_cases() -> serde_json::Value {
    serde_json::from_str(include_str!("../tests/fixtures/server_urls.json")).unwrap()
}

#[test]
fn server_url_profile_cases() {
    for case in profile_cases()["profile_bases"].as_array().unwrap() {
        let base = case["base"].as_str().unwrap();
        assert_eq!(
            super::hostname(base).as_deref(),
            case["hostname"].as_str(),
            "{base:?}"
        );
    }
}

#[test]
fn server_url_endpoint_cases() {
    for case in profile_cases()["endpoints"].as_array().unwrap() {
        let left = case["left"].as_str().unwrap();
        let right = case["right"].as_str().unwrap();
        assert_eq!(
            super::same_endpoint(left, right),
            case["equal"].as_bool().unwrap(),
            "{case}"
        );
    }
    for (base, key) in [
        (
            "https://EXAMPLE.test:443/bz///",
            "https://EXAMPLE.test:443/bz",
        ),
        ("not a URL/", "not a URL"),
        ("https://example.test/bz?x=/", "https://example.test/bz?x="),
    ] {
        assert_eq!(super::endpoint_key(base), key);
    }
}

#[test]
fn server_url_web_cases() {
    for case in profile_cases()["profile_bases"].as_array().unwrap() {
        let base = case["base"].as_str().unwrap();
        assert_eq!(
            super::inline_web_base(base).as_ref().map(Url::as_str),
            case["inline_web_base"].as_str(),
            "{base:?}"
        );
    }
    for case in profile_cases()["web_links"].as_array().unwrap() {
        assert_eq!(
            super::bug_web_url(case["base"].as_str().unwrap(), case["id"].as_str().unwrap()),
            case["url"].as_str().unwrap()
        );
    }
}

#[test]
fn server_url_scheme_cases() {
    for case in profile_cases()["profile_bases"].as_array().unwrap() {
        let base = case["base"].as_str().unwrap();
        assert_eq!(
            super::scheme(base).as_deref(),
            case["scheme"].as_str(),
            "{base:?}"
        );
    }
}

#[derive(Deserialize)]
struct OriginCase {
    initial: String,
    target: String,
    same: bool,
}

#[test]
fn server_url_shared_origins_preserve_tuple_identity() {
    for case in cases().origins {
        let initial = Url::parse(&case.initial).unwrap();
        let target = Url::parse(&case.target).unwrap();
        assert_eq!(super::same_tuple_origin(&initial, &target), case.same);
    }
}

#[test]
fn server_url_shared_display_preserves_diagnostic_facade() {
    for case in cases().bases {
        let Some(display) = case.display else {
            continue;
        };
        let url = Url::parse(&case.base).unwrap();
        assert_eq!(super::origin_display(&url), case.origin.unwrap());
        assert_eq!(super::diagnostic_display(&url), display);
        assert_eq!(crate::http::safe_url(&url).as_str(), display);
    }
}

#[test]
fn certificate_probe_origin_strips_non_origin_components() {
    for (input, expected) in [
        (
            "https://user:synthetic@example.test:8443/team?key=synthetic#section",
            "https://example.test:8443",
        ),
        ("https://[::1]:8443/team", "https://[::1]:8443"),
        ("https://EXAMPLE.test:443/path", "https://example.test"),
    ] {
        assert_eq!(super::certificate_probe_origin(input).unwrap(), expected);
    }
    for input in [
        "http://example.test",
        "not a URL",
        "file:///synthetic",
        "https://",
    ] {
        let error = super::certificate_probe_origin(input).unwrap_err();
        assert_eq!(error.exit_code(), 7);
        assert!(!error.to_string().contains(input));
    }
}

/// Spelling with a made-up login, and the same spelling without it.
const LOGINS: &[(&str, &str)] = &[
    ("https://USR:PWD@h.test/bz/", "https://h.test/bz/"),
    ("https://USR@h.test", "https://h.test"),
    ("https://USR:@h.test", "https://h.test"),
    ("https://:PWD@h.test", "https://h.test"),
    ("https://U%40SR:P%2FWD@H.test:443", "https://H.test:443"),
    (
        "https://U@SR:P@WD@h.test/a@b?c=d@e",
        "https://h.test/a@b?c=d@e",
    ),
    ("HTTPS:USR:PWD@h.test", "HTTPS:h.test"),
    (" https:\\\\USR:PWD@h.test\\bz", " https:\\\\h.test\\bz"),
    ("ht\ttp:/\n/USR:PWD@h.test", "ht\ttp:/\n/h.test"),
    ("https://%FF:PWD@h.test", "https://h.test"),
    ("https://:PWD%FF@h.test", "https://h.test"),
    // These have no host, or do not parse.
    ("https://USR:PWD@h.test:port/bz", "https://h.test:port/bz"),
    ("https://USR:P/W?D#@h.test", "https://h.test"),
    ("https://USR:PWD@", "https://"),
    ("https://USR:PWD%40h.test/a", "https://h.test/a"),
    ("https://USR%40h.test", "https://h.test"),
    ("https://USR@ex.test:PWD%40h.test", "https://h.test"),
    ("https://USR:P@PWD%40h.test/x", "https://h.test/x"),
    ("htps:///USR:PWD%40h.test", "htps://h.test"),
    ("//USR:PWD%40h.test", "h.test"),
    ("USR:PWD%40h.test/a%40b", "h.test/a%40b"),
    ("USR:PWD@h.test/bz", "h.test/bz"),
    ("USR@h.test", "h.test"),
    ("//USR:PWD@h.test", "h.test"),
    ("htps:///USR:PWD@h.test", "htps://h.test"),
    ("htps//USR:PWD@h.test", "h.test"),
    // The second scheme starts another host part.
    (
        "https://https://USR:PWD@h.test/bz",
        "https://https://h.test/bz",
    ),
    ("https://https:/USR:PWD@h.test", "https://https:/h.test"),
    ("https://https/USR:PWD@h.test", "https://https/h.test"),
    ("https://https//USR:PWD%40h.test", "https://https//h.test"),
    ("http:\\\\HTTPS:\\USR@h.test", "http:\\\\HTTPS:\\h.test"),
    (
        "https://htt\tps:/\n/:PWD@h.test",
        "https://htt\tps:/\n/h.test",
    ),
    ("https://htps://USR:PWD@h.test", "https://htps://h.test"),
    ("https://htps//USR:PWD@h.test", "https://htps//h.test"),
    ("https://https;//USR:PWD@h.test", "https://https;//h.test"),
    (
        "https://url=https://USR:PWD@h.test",
        "https://url=https://h.test",
    ),
    (
        "x://https://https://USR:PWD@h.test",
        "x://https://https://h.test",
    ),
    (
        "https://https://USR:P/W?D#@h.test",
        "https://https://h.test",
    ),
    (
        "https://USR:PWD@https://USR:PWD@h.test",
        "https://https://h.test",
    ),
    ("https://@https://USR:PWD@h.test", "https://@https://h.test"),
    (
        "https://%68ttps:443//USR:PWD@h.test",
        "https://%68ttps:443//h.test",
    ),
];

#[test]
fn server_url_login_is_removed_and_refused() {
    for (base, expected) in LOGINS {
        assert_eq!(super::without_login(base), *expected, "{base:?}");
        let error = super::refuse_login(base, "the server URL", Some("--url")).unwrap_err();
        assert_eq!((error.exit_code(), error.error_type()), (7, "input"));
        let detail = error.structured_detail();
        assert_eq!(detail["field"], "--url");
        assert!(!detail.contains_key("value"));
        for secret in ["USR", "PWD", "h.test"] {
            assert!(!error.to_string().contains(secret), "{base:?}: {error}");
        }
        let link = super::bug_web_url(base, "1");
        assert!(!link.contains("USR") && !link.contains("PWD"), "{link}");
        if let Ok(url) = Url::parse(base) {
            let shown = super::diagnostic_display(&url);
            assert!(!shown.contains("USR") && !shown.contains("PWD"), "{shown}");
        }
        let shown = super::for_display(base);
        assert!(!shown.contains("USR") && !shown.contains("PWD"), "{shown}");
    }
}

#[test]
fn server_url_login_is_removed_from_every_url_shape() {
    for scheme in [
        "https://",
        "http:",
        "https:/\\",
        "https://https://",
        "http://https:/",
        "https://http//",
        "https://htps://",
        "x://",
        "x:///",
        "x:",
        "//",
        "",
    ] {
        for login in [
            "USR",
            "USR:PWD",
            ":PWD",
            "USR@a.test:PWD",
            "USR%40a.test:PWD",
        ] {
            for at in ["@", "%40"] {
                for host in ["h.test", "h.test:port/a@b", "h.test/a%40b", "[::1]:80?a"] {
                    let base = format!("{scheme}{login}{at}{host}");
                    let clean = super::without_login(&base);
                    assert!(
                        !clean.contains("USR") && !clean.contains("PWD"),
                        "{base} -> {clean}"
                    );
                }
            }
        }
    }
}

#[test]
fn server_url_without_login_keeps_its_spelling() {
    let fixture = cases();
    let bases = fixture.bases.iter().map(|case| case.base.as_str());
    for base in bases
        .filter(|base| !base.starts_with("mailto:") && !base.contains("user:pass@"))
        .chain(["https://@h.test", "https://:@h.test", "h.test:80", "", "@"])
        .chain([
            "https://h.test:port/a%40b",
            "h.test/a%40b",
            "https://%40h.test",
            "https://https://h.test/a@b",
            "https://h.test//a@b",
            "https://h.test/https://u@x.test",
            "https://localhost/a@b",
            "https://localhost//?e=a@b",
            "https://[::1]//a@b",
        ])
    {
        assert_eq!(super::without_login(base), base);
        super::refuse_login(base, "the server URL", None).unwrap();
        assert_eq!(super::sendable(base), base);
    }
}

#[test]
fn server_url_requests_drop_only_logins_the_client_cannot_send() {
    for (base, sent) in [
        ("https://USR:PWD@h.test", "https://USR:PWD@h.test/rest/bug"),
        ("https://USR:%FF@h.test", "https://USR:%FF@h.test/rest/bug"),
        ("https://%FF:PWD@h.test", "https://h.test/rest/bug"),
        ("https://:PWD%FF@h.test", "https://h.test/rest/bug"),
        (
            "https://%FF@intranet//a@b",
            "https://intranet//a@b/rest/bug",
        ),
        (
            "https://https://USR:PWD@h.test",
            "https://https//USR:PWD@h.test/rest/bug",
        ),
    ] {
        assert_eq!(rest(base, "bug"), sent);
    }
}

#[test]
fn server_url_query_and_fragment_are_marked_without_their_content() {
    for (base, shown) in [
        (
            "https://H.test:443/bz/?token=SEC",
            "https://H.test:443/bz/?...",
        ),
        ("https://h.test#SEC?SEC", "https://h.test#..."),
        ("https://h.test/?a=SEC@SEC#SEC", "https://h.test/?...#..."),
        ("https://USR:PWD@h.test?SEC", "https://h.test?..."),
        ("https://localhost//?a=SEC@SEC", "https://localhost//?..."),
        ("mailto:a?SEC", "mailto:a?..."),
        ("h.test/bz?SEC", "h.test/bz?..."),
        // The text after the last `@` can be part of the query.
        ("h.test/bz?a=SEC@SEC", "?..."),
        ("https://h.test:port/bz#SEC@SEC", "https://?..."),
        ("https://h.test/?", "https://h.test/?"),
        ("https://h.test/?#", "https://h.test/?#"),
        ("https://h.test/?#SEC", "https://h.test/?#..."),
        ("https://h.test/a%3Fb", "https://h.test/a%3Fb"),
    ] {
        assert_eq!(super::for_display(base), shown, "{base:?}");
        assert_eq!(super::for_display(shown), shown);
    }
    for case in cases().bases {
        if case.base.contains(['?', '#', '@']) {
            continue;
        }
        assert_eq!(super::for_display(&case.base), case.base);
    }
}

/// Every place where a redirect target can repeat the path or query of `base`.
fn targets_that_repeat(base: &str) -> Vec<Url> {
    let sent = Url::parse(&rest(base, "bug")).unwrap();
    let repeated = super::encode_path(sent.as_str());
    let mut targets = vec![sent.clone()];
    for path in [sent.path(), &format!("{}/x", sent.path()), "/login"] {
        for (path, query) in [
            (path.to_owned(), Some(&*repeated)),
            (format!("{path}/{repeated}"), None),
        ] {
            let mut target = sent.clone();
            target.set_path(&path);
            target.set_query(query);
            target.set_fragment(None);
            targets.push(target);
        }
    }
    targets
}

#[test]
fn server_url_with_hidden_parts_replaces_every_request_url() {
    for (base, shown) in [
        ("https://h.test/bz?t=SEC", "https://h.test/bz?..."),
        ("https://h.test/bz/#SEC", "https://h.test/bz/#..."),
        (
            "https://h.test/rest/?t=SEC#SEC",
            "https://h.test/rest/?...#...",
        ),
        ("https://h.test?t=SEC#", "https://h.test/?..."),
        ("https://USR:PWD@h.test/bz?t=SEC", "https://h.test/bz?..."),
        ("https://%FF:PWD@h.test/bz#SEC", "https://h.test/bz#..."),
        (
            "https://USR:PWD@https://USR:PWD@h.test/bz",
            "https://https//h.test/bz",
        ),
        (
            "https://https://USR:PWD@h.test/bz",
            "https://https//h.test/bz",
        ),
        ("http://intranet//USR:PWD@h.test", "http://intranet//h.test"),
        (
            "http://intranet//bug%20tracker/?t=ab@SEC",
            "http://intranet//?...",
        ),
        (
            "https://https://h.test:84x/?t=ab@SEC",
            "https://https//?...",
        ),
        ("https://https://USR:PW\\D@h.test/../x", "https://https//x"),
        ("https://https://USR:PW\\D@h.test/..", "https://https//"),
        (
            "https://https://USR:PW\\D@h.test/a/../b?t=SEC#SEC",
            "https://https//h.test/b?...#...",
        ),
    ] {
        assert_eq!(super::base_diagnostic(base).unwrap(), shown, "{base}");
        let expected = format!("{}/...", shown.trim_end_matches('/'));
        for target in targets_that_repeat(base) {
            assert_eq!(super::request_display(&target), expected, "{target}");
            assert_eq!(super::diagnostic_display(&target), expected, "{target}");
        }
        let _ = xmlrpc(base);
        let target = Url::parse("https://h.test/login").unwrap();
        assert_eq!(super::request_display(&target), expected);
    }
    // The parser drops a trailing space, but a request joins its path to it.
    for base in [
        "https://https://USR:PWD@h.test/.. ",
        "https://https://USR:PW\\D@h.test/.. ",
    ] {
        assert_eq!(super::base_diagnostic(base).unwrap(), "https://https//");
        for target in targets_that_repeat(base) {
            let expected = "https://https//h.test/..%20/...";
            assert_eq!(super::request_display(&target), expected, "{target}");
            assert_eq!(super::diagnostic_display(&target), expected, "{target}");
        }
    }
    super::forget_last_base();
    let request = Url::parse("http://intranet//a?own=x").unwrap();
    assert_eq!(super::request_display(&request), request.as_str());
}

#[test]
fn server_url_with_an_ordinary_login_keeps_the_endpoint() {
    for base in [
        "https://USR:PWD@h.test/bz",
        "https://USR:PWD@h.test/bz/?",
        "https://USR:PWD@h.test:8443//a",
        "https://USR:PWD%40h.test",
        "https://%FF:PWD@h.test/bz",
        "https://:PWD%FF@h.test",
    ] {
        let clean = super::without_login(base).into_owned();
        for target in targets_that_repeat(&clean) {
            let _ = rest(base, "bug");
            // A redirect target can also contain the login in front of its host.
            for login in ["", "USR"] {
                let mut sent = target.clone();
                sent.set_username(login).unwrap();
                sent.set_password((!login.is_empty()).then_some("PWD"))
                    .unwrap();
                assert_eq!(super::request_display(&sent), target.as_str());
                let origin_and_path = target.as_str().split('?').next().unwrap();
                assert_eq!(super::diagnostic_display(&sent), origin_and_path);
            }
        }
    }
}

#[test]
fn ordinary_server_url_keeps_every_request_url() {
    for base in [
        "https://h.test",
        "https://h.test/bz/",
        "https://h.test/?#",
        "https://h.test//a@b",
        "http://intranet//bz",
    ] {
        let _ = rest("https://h.test/bz?t=SEC", "bug");
        for mut target in targets_that_repeat(base) {
            target.query_pairs_mut().append_pair("quicksearch", "a/b@c");
            assert_eq!(super::request_display(&target), target.as_str());
            let origin_and_path = target.as_str().split('?').next().unwrap();
            assert_eq!(super::diagnostic_display(&target), origin_and_path);
        }
    }
}

#[test]
fn server_url_certificate_request_keeps_urls_that_the_client_refuses() {
    for (base, request) in [
        ("https://USR:PWD@h.test:8443/bz?a#b", "https://h.test:8443"),
        ("blob:https://h.test/bz", "blob:https://h.test/bz"),
        ("mailto:a@h.test", "mailto:a@h.test"),
        ("h.test", "h.test"),
    ] {
        assert_eq!(super::certificate_request(base), request);
    }
}

proptest::proptest! {
    #[test]
    fn server_url_parsed_logins_never_survive(base in r"(https?://){0,2}(https?|ftp|ws|x|):?[/\\\\]{0,3}[a@:/\\\\?#%\t\[ ]{0,8}h\.test[@:/a]{0,3}") {
        let clean = super::without_login(&base);
        if let Ok(url) = Url::parse(&clean) {
            let has_login = !url.username().is_empty() || url.password().is_some();
            proptest::prop_assert!(!has_login, "{base:?} -> {clean:?}");
        }
        if clean == base.as_str() {
            super::refuse_login(&base, "the server URL", None).unwrap();
        }
    }
}
