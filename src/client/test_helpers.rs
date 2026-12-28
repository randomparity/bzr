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

/// Self-signed TLS endpoint. Returns its URL, its certificate's pin, and the heads of the first
/// `count` requests.
pub(crate) fn recording_tls_server(
    count: usize,
) -> (String, String, std::thread::JoinHandle<Vec<String>>) {
    use std::io::{Read, Write};
    let (config, pin) = synthetic_tls_config();
    let config = std::sync::Arc::new(config);
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("https://{}", listener.local_addr().unwrap());
    let handle = std::thread::spawn(move || {
        let mut heads = Vec::new();
        while heads.len() < count {
            let tcp = accept_synthetic_tls(&listener);
            tcp.set_nonblocking(false).unwrap();
            tcp.set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let connection = rustls::ServerConnection::new(config.clone()).unwrap();
            let mut stream = rustls::StreamOwned::new(connection, tcp);
            let mut request = [0_u8; 8192];
            let read = stream.read(&mut request).unwrap();
            heads.push(String::from_utf8_lossy(&request[..read]).into_owned());
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .unwrap();
            stream.flush().unwrap();
        }
        heads
    });
    (url, pin, handle)
}

fn synthetic_tls_config() -> (rustls::ServerConfig, String) {
    let (config, pin, _) = synthetic_tls_identity();
    (config, pin)
}

fn synthetic_tls_identity() -> (rustls::ServerConfig, String, String) {
    synthetic_tls_identity_for("127.0.0.1", 4096)
}

fn synthetic_tls_identity_for(
    host: &str,
    last_year: i32,
) -> (rustls::ServerConfig, String, String) {
    let mut params = rcgen::CertificateParams::new(vec![host.into()]).unwrap();
    params.not_after = rcgen::date_time_ymd(last_year, 1, 1);
    let key = rcgen::KeyPair::generate().unwrap();
    let cert = params.self_signed(&key).unwrap();
    let pin = crate::tls::fingerprint::compute_fingerprint(cert.der());
    let pem = cert.pem();
    let cert = rustls::pki_types::CertificateDer::from(cert.der().to_vec());
    let key = rustls::pki_types::PrivateKeyDer::Pkcs8(rustls::pki_types::PrivatePkcs8KeyDer::from(
        key.serialize_der(),
    ));
    let config = rustls::ServerConfig::builder_with_provider(crate::tls::default_provider())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert], key)
        .unwrap();
    (config, pin, pem)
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

/// Owned, bounded TLS sequence that stays available for an erroneous recovery request.
pub(crate) struct TlsSequence {
    pub(crate) url: String,
    pub(crate) tls: crate::tls::TlsConfig,
    attempts: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    stop: std::sync::mpsc::Sender<()>,
    handle: Option<std::thread::JoinHandle<()>>,
    _ca: tempfile::TempDir,
}

/// How the last handshake of a [`TlsSequence`] fails.
#[derive(Clone, Copy, Debug)]
pub(crate) enum TlsRefusal {
    Pin,
    Issuer,
    /// Self-signed, by an issuer the client does not know.
    Certificate,
    WrongHost,
    Expired,
    /// The server ends the handshake before it sends a certificate.
    Closed,
    Reset,
    /// With this fatal alert.
    Alert(u8),
}

impl TlsSequence {
    /// Successful `(status, body)` replies precede one refusing handshake.
    pub(crate) fn new(before: Vec<(u16, &'static str)>, refusal: TlsRefusal) -> Self {
        let (good, pin, pem) = synthetic_tls_identity();
        let (bad, _, bad_pem) = match refusal {
            TlsRefusal::WrongHost => synthetic_tls_identity_for("other.example.test", 4096),
            TlsRefusal::Expired => synthetic_tls_identity_for("127.0.0.1", 2001),
            _ => synthetic_tls_identity(),
        };
        let ca = tempfile::TempDir::new().unwrap();
        let ca_path = ca.path().join("synthetic-ca.pem");
        let trusted = match refusal {
            TlsRefusal::WrongHost | TlsRefusal::Expired => format!("{pem}{bad_pem}"),
            _ => pem,
        };
        std::fs::write(&ca_path, trusted).unwrap();
        let mut tls = crate::tls::TlsConfig {
            pin_sha256: Some(pin),
            server_name: Some("resolved-profile".into()),
            ..Default::default()
        };
        match refusal {
            TlsRefusal::Pin | TlsRefusal::Closed | TlsRefusal::Reset | TlsRefusal::Alert(_) => {}
            TlsRefusal::Issuer => tls.pin_issuer_der = Some("AA==".into()),
            TlsRefusal::Certificate | TlsRefusal::WrongHost | TlsRefusal::Expired => {
                tls.pin_sha256 = None;
                tls.ca_cert_path = Some(ca_path);
            }
        }
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("https://{}", listener.local_addr().unwrap());
        let attempts = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let observed = attempts.clone();
        let (stop, stopped) = std::sync::mpsc::channel();
        let handle = std::thread::spawn(move || {
            let good = std::sync::Arc::new(good);
            let bad = std::sync::Arc::new(bad);
            while stopped.try_recv().is_err() {
                let tcp = match listener.accept() {
                    Ok((tcp, _)) => tcp,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(5));
                        continue;
                    }
                    Err(error) => panic!("synthetic TLS sequence accept: {error}"),
                };
                let index = observed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let refusing = index == before.len();
                if refusing && end_tls_handshake(&tcp, refusal) {
                    continue;
                }
                let config = if refusing { bad.clone() } else { good.clone() };
                let response = before.get(index).copied().unwrap_or((200, "{}"));
                serve_tls_sequence_step(tcp, config, response, refusing);
            }
        });
        Self {
            url,
            tls,
            attempts,
            stop,
            handle: Some(handle),
            _ca: ca,
        }
    }

    pub(crate) fn attempts(&self) -> usize {
        self.attempts.load(std::sync::atomic::Ordering::SeqCst)
    }

    pub(crate) fn client(
        &self,
        mode: ApiMode,
        policy: crate::tls::TlsErrorPolicy,
    ) -> BugzillaClient {
        let mut client = BugzillaClient::new(BugzillaClientConfig {
            base_url: &self.url,
            credential: Some("synthetic-key"),
            token: None,
            auth_method: Some(AuthMethod::Header),
            api_mode: mode,
            email_hint: Some("synthetic@example.test"),
            server_name: "resolved-profile",
            tls_config: &self.tls,
            request_timeout: std::time::Duration::from_secs(3),
            retry_max: 1,
        })
        .unwrap();
        client.set_tls_error_policy(policy);
        client
    }
}

impl Drop for TlsSequence {
    fn drop(&mut self) {
        self.stop.send(()).unwrap();
        if let Some(handle) = self.handle.take() {
            handle.join().unwrap();
        }
    }
}

/// End the handshake without a certificate, if `refusal` asks for that.
fn end_tls_handshake(mut tcp: &std::net::TcpStream, refusal: TlsRefusal) -> bool {
    use std::io::{Read, Write};
    tcp.set_nonblocking(false).unwrap();
    let mut hello = [0_u8; 8192];
    match refusal {
        // Closing a socket that holds unread data resets the connection.
        TlsRefusal::Reset => assert!(tcp.peek(&mut hello).unwrap() > 0),
        TlsRefusal::Closed => assert!(tcp.read(&mut hello).unwrap() > 0),
        TlsRefusal::Alert(description) => {
            assert!(tcp.read(&mut hello).unwrap() > 0);
            tcp.write_all(&[21, 3, 3, 0, 2, 2, description]).unwrap();
        }
        _ => return false,
    }
    true
}

fn serve_tls_sequence_step(
    tcp: std::net::TcpStream,
    config: std::sync::Arc<rustls::ServerConfig>,
    (status, body): (u16, &str),
    refusing: bool,
) {
    use std::io::{Read, Write};
    tcp.set_nonblocking(false).unwrap();
    tcp.set_read_timeout(Some(std::time::Duration::from_secs(3)))
        .unwrap();
    tcp.set_write_timeout(Some(std::time::Duration::from_secs(3)))
        .unwrap();
    let mut stream = rustls::StreamOwned::new(rustls::ServerConnection::new(config).unwrap(), tcp);
    let mut request = [0_u8; 8192];
    let received = stream.read(&mut request);
    if refusing {
        assert!(
            received.is_err(),
            "refusing handshake unexpectedly accepted"
        );
        return;
    }
    assert!(received.unwrap() > 0);
    write!(stream, "HTTP/1.1 {status} Synthetic\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    stream.flush().unwrap();
}
