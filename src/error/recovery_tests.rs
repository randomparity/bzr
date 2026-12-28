#![expect(clippy::unwrap_used)]

use super::*;
use crate::error::{DispatchError, FaultCodeStatus};
use clap::Parser;

#[test]
fn replay_safe_requires_a_proven_inline_read_and_route() {
    let reads: &[&[&str]] = &[
        &["bug", "view", "42"],
        &["bug", "list"],
        &["bug", "my"],
        &["bug", "requests", "--user", "alice@example.org"],
        &["bug", "search", "term"],
        &["bug", "history", "42"],
        &["bug", "links", "42"],
        &["bug", "adjacency", "42"],
        &["comment", "list", "42"],
        &["comment", "search-tags", "term"],
        &["attachment", "list", "42"],
        &["attachment", "view", "42"],
        &["product", "list"],
        &["product", "view", "p"],
        &["component", "list", "--product", "p"],
        &["component", "view", "p", "c"],
        &["user", "search", "a"],
        &["group", "view", "g"],
        &["group", "list-users", "--group", "g"],
        &["field", "aliases"],
        &["field", "list"],
        &["classification", "list"],
        &["classification", "view", "c"],
        &["server", "info"],
        &["server", "capabilities"],
        &["whoami"],
    ];
    for args in reads {
        let mut argv = vec!["bzr", "--server-url", "https://example.test/bugzilla"];
        argv.extend_from_slice(args);
        let cli = Cli::try_parse_from(argv).unwrap();
        assert!(is_replay_safe(&cli), "{args:?}");
        let mut argv = vec!["bzr"];
        argv.extend_from_slice(args);
        assert!(
            !is_replay_safe(&Cli::try_parse_from(argv).unwrap()),
            "named: {args:?}"
        );
    }
    for base in [
        "https://example.test?x=1",
        "https://example.test#fragment",
        "https://example.test?",
        "https://example.test#",
        "file:///tmp/server",
        "invalid",
    ] {
        let cli = Cli::try_parse_from(["bzr", "--server-url", base, "bug", "view", "42"]).unwrap();
        assert!(!is_replay_safe(&cli), "{base}");
    }
}

#[test]
fn replay_safe_rejects_side_effects_and_unproved_commands() {
    let commands: &[&[&str]] = &[
        &["bug", "view", "42", "--web"],
        &["bug", "update", "42", "--summary", "x"],
        &["--dry-run", "bug", "update", "42", "--summary", "x"],
        &[
            "bug",
            "search",
            "--from-url",
            "https://example.test/buglist.cgi?product=p",
            "--save-as",
            "q",
        ],
        &[
            "bug",
            "search",
            "--from-url",
            "https://example.test/buglist.cgi?product=p",
        ],
        &[
            "bug",
            "search",
            "--from-url",
            "https://example.test/buglist.cgi?extension_filter=fixture",
        ],
        &["query", "run", "q"],
        &["attachment", "download", "42"],
        &["attachment", "download", "42", "--out", "-"],
        &["query", "save", "q", "--product", "p"],
        &["config", "show"],
        &["schema"],
        &["--server-tls-pin-now", "bug", "view", "42"],
    ];
    for args in commands {
        let mut argv = vec!["bzr", "--server-url", "https://example.test"];
        argv.extend_from_slice(args);
        assert!(
            !is_replay_safe(&Cli::try_parse_from(argv).unwrap()),
            "{args:?}"
        );
    }
    assert!(Cli::try_parse_from(["bzr", "unknown-command"]).is_err());
}

#[test]
fn recovery_metadata_context_preserves_identity_and_bounds_safe_replay() {
    for safe in [false, true] {
        let error = BzrError::Api {
            code: 100_500,
            message: "fault".into(),
        }
        .with_http_response(503, Some(70), None);
        assert_eq!(error.api_code(), Some(100_500));
        assert_eq!(error.http_status(), Some(503));
        assert_eq!(error.underlying().http_status(), None);
        assert_eq!(error.exit_code(), 4);
        assert!(!error.is_transport_failure());
        let detail = DispatchError::from_operation(error, safe).structured_detail();
        assert_eq!(detail["transient"], true);
        assert_eq!(detail["retryable"], safe);
        assert_eq!(detail["retry_after_secs"], 70);
    }
    let error = BzrError::HttpStatus {
        status: 400,
        body: "read failed".into(),
    }
    .with_http_response(400, Some(5), Some(HttpErrorKind::Timeout));
    assert!(error.is_transient());
    assert_eq!(error.http_status(), Some(400));
    assert_eq!(error.underlying().http_status(), Some(400));
    assert_eq!(error.structured_detail()["kind"], "timeout");
    assert!(!error.structured_detail().contains_key("retry_after_secs"));
    let error = BzrError::ResponseTooLarge {
        operation: "read".into(),
        limit_bytes: 1,
        status: Some(503),
    }
    .with_http_response(503, Some(4), None);
    assert!(!error.is_transient());
    assert!(!error.is_transport_failure());
    assert_eq!(error.http_status(), Some(503));
    assert_eq!(error.underlying().http_status(), Some(503));
    let fault = BzrError::XmlRpcFault {
        message: "fault".into(),
        code_status: FaultCodeStatus::Missing,
    };
    assert_eq!(fault.api_code(), None);
    let error = BzrError::XmlRpcFallback {
        message: "both failed".into(),
        source: Box::new(fault),
    };
    assert_eq!(error.exit_code(), 4);
    assert!(error.is_transport_failure());
    assert!(!error.is_permissive_bug_view_error());
    assert_eq!(error.structured_detail()["api_code_status"], "missing");
}

#[tokio::test]
async fn recovery_tls_cause_does_not_use_request_url_text() {
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(std::time::Duration::from_secs(1))
        .build()
        .unwrap();
    for path in [
        "/cert",
        "/ssl",
        "/tls",
        "/bugzilla",
        "/PIN_MISMATCH",
        "/ISSUER_CHANGED",
    ] {
        let error = client
            .get(format!("http://{}{path}", socket.local_addr().unwrap()))
            .send()
            .await
            .unwrap_err();
        assert!(error.is_connect());
        let kind = if error.is_timeout() {
            "timeout"
        } else {
            "connect"
        };
        let detail = DispatchError::from_operation(BzrError::Http(error), true).structured_detail();
        assert_eq!(detail["kind"], kind);
        assert_eq!(detail["transient"], true, "{path}");
        assert_eq!(detail["retryable"], true, "{path}");
    }
}

#[test]
fn recovery_tls_cause_keeps_certificate_failures_fixed() {
    for error in [
        rustls::Error::InvalidCertificate(rustls::CertificateError::UnknownIssuer),
        rustls::Error::General(
            "PIN_MISMATCH for test: expected sha256//old==, got sha256//new==, issuer CN=Test CA"
                .into(),
        ),
        rustls::Error::General(
            "ISSUER_CHANGED for test: issuer DER mismatch (expected 64 bytes, got 65 bytes)".into(),
        ),
    ] {
        assert!(is_fixed_tls_failure(true, Some(&error)), "{error}");
        assert!(!is_fixed_tls_failure(false, Some(&error)));
    }
    assert!(!is_fixed_tls_failure(true, None));
}
