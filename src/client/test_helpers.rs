#![expect(clippy::unwrap_used)]

use super::*;

pub fn test_http_client() -> reqwest::Client {
    crate::tls::build_tls_client(
        &crate::tls::TlsConfig::default(),
        crate::http::REQUEST_TIMEOUT,
    )
    .unwrap()
}

pub fn test_client(base_url: &str) -> BugzillaClient {
    BugzillaClient::new(BugzillaClientConfig {
        base_url,
        credential: Some("test-key"),
        token: None,
        auth_method: Some(AuthMethod::Header),
        api_mode: ApiMode::Rest,
        email_hint: None,
        server_name: "test",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap()
}

pub fn test_client_hybrid(base_url: &str) -> BugzillaClient {
    BugzillaClient::new(BugzillaClientConfig {
        base_url,
        credential: Some("test-key"),
        token: None,
        auth_method: Some(AuthMethod::Header),
        api_mode: ApiMode::Hybrid,
        email_hint: None,
        server_name: "test",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap()
}

pub fn test_client_hybrid_with_timeout(
    base_url: &str,
    request_timeout: std::time::Duration,
) -> BugzillaClient {
    BugzillaClient::new(BugzillaClientConfig {
        base_url,
        credential: Some("test-key"),
        token: None,
        auth_method: Some(AuthMethod::Header),
        api_mode: ApiMode::Hybrid,
        email_hint: None,
        server_name: "test",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout,
        retry_max: 0,
    })
    .unwrap()
}

pub fn test_client_anon(base_url: &str) -> BugzillaClient {
    BugzillaClient::new(BugzillaClientConfig {
        base_url,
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
    .unwrap()
}

pub fn test_client_query_param(base_url: &str) -> BugzillaClient {
    BugzillaClient::new(BugzillaClientConfig {
        base_url,
        credential: Some("test-key"),
        token: None,
        auth_method: Some(AuthMethod::QueryParam),
        api_mode: ApiMode::Rest,
        email_hint: None,
        server_name: "test",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap()
}

#[cfg(test)]
pub(crate) fn test_client_with_rest_alternate(base_url: &str) -> BugzillaClient {
    let mut client = test_client_query_param(base_url);
    client.allow_rest_read_auth_alternate();
    client
}

pub fn test_client_xmlrpc(base_url: &str) -> BugzillaClient {
    BugzillaClient::new(BugzillaClientConfig {
        base_url,
        credential: Some("test-key"),
        token: None,
        auth_method: Some(AuthMethod::Header),
        api_mode: ApiMode::XmlRpc,
        email_hint: None,
        server_name: "test",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap()
}
