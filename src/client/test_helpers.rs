#![expect(clippy::unwrap_used, clippy::panic, clippy::disallowed_methods)]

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

/// Synthetic TLS endpoint: optionally accept auth with the pinned leaf, then
/// present a different leaf so only the following version handshake is refused.
pub(crate) fn pin_refusal_server(
    auth_first: bool,
    issuer_change: bool,
) -> (String, crate::tls::TlsConfig, std::thread::JoinHandle<()>) {
    use std::sync::Arc;
    let (first, pin) = synthetic_tls_config();
    let (second, _) = synthetic_tls_config();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("https://{}", listener.local_addr().unwrap());
    let tls = crate::tls::TlsConfig {
        pin_sha256: Some(pin),
        // The pinned leaf still matches on the auth handshake. The other leaf
        // exercises the existing issuer refusal before its pin mismatch.
        pin_issuer_der: issuer_change.then(|| "AA==".into()),
        server_name: Some("synthetic".into()),
        ..Default::default()
    };
    let handle = std::thread::spawn(move || {
        use std::io::{Read, Write};
        let configurations = if auth_first {
            vec![first, second]
        } else {
            vec![second]
        };
        for (index, config) in configurations.into_iter().enumerate() {
            let tcp = accept_synthetic_tls(&listener);
            tcp.set_nonblocking(false).unwrap();
            tcp.set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            tcp.set_write_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let connection = rustls::ServerConnection::new(Arc::new(config)).unwrap();
            let mut stream = rustls::StreamOwned::new(connection, tcp);
            let mut request = [0_u8; 8192];
            let read = stream.read(&mut request);
            if auth_first && index == 0 {
                assert!(read.unwrap() > 0);
                let body = r#"{"id":1,"name":"synthetic@example.test"}"#;
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\n\
                    Content-Type: application/json\r\n\
                    Content-Length: {}\r\n\
                    Connection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
                stream.flush().unwrap();
            }
        }
    });
    (url, tls, handle)
}

fn synthetic_tls_config() -> (rustls::ServerConfig, String) {
    let params = rcgen::CertificateParams::new(vec!["127.0.0.1".into()]).unwrap();
    let key = rcgen::KeyPair::generate().unwrap();
    let cert = params.self_signed(&key).unwrap();
    let pin = crate::tls::fingerprint::compute_fingerprint(cert.der());
    let cert = rustls::pki_types::CertificateDer::from(cert.der().to_vec());
    let key = rustls::pki_types::PrivateKeyDer::Pkcs8(rustls::pki_types::PrivatePkcs8KeyDer::from(
        key.serialize_der(),
    ));
    let config = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(vec![cert], key)
        .unwrap();
    (config, pin)
}

fn accept_synthetic_tls(listener: &std::net::TcpListener) -> std::net::TcpStream {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        match listener.accept() {
            Ok((stream, _)) => return stream,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(
                    std::time::Instant::now() < deadline,
                    "synthetic TLS client did not connect"
                );
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(error) => panic!("synthetic TLS accept: {error}"),
        }
    }
}
