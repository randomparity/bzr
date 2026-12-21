//! Independent process-level controls for existing HTTP diagnostic redaction.
#![expect(clippy::unwrap_used)]

use std::path::Path;
use std::process::Output;

use bzr::test_helpers::{setup_empty_isolated_env, write_config_to};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

// Literal examples deliberately do not derive from production credential declarations.
const KEY: &str = "fixture-active-1415";
const MESSAGE: &str = "ordinary-marker fixture-active-1415 Bugzilla_api_key=fixture-api-1415 \
    Bugzilla_token=fixture-token-1415 password=fixture-password-1415 ordinary-tail";
const SUMMARY: &str = "ordinary-summary password=fixture-intentional-1415";

fn fixture_config(
    tmp: &tempfile::TempDir,
    url: &str,
    api: &str,
    authenticated: bool,
) -> std::path::PathBuf {
    let credential = if authenticated {
        format!("api_key = \"{KEY}\"")
    } else {
        String::new()
    };
    write_config_to(
        tmp,
        &format!(
            r#"
default_server = "fixture"
[servers.fixture]
url = "{url}"
{credential}
[servers.fixture.discovery]
url = "{url}"
generation = 1
auth_method = "query_param"
auth_method_source = "{}"
api_mode = "{api}"
server_version = "5.2"
"#,
            bzr::config::AUTH_METHOD_SOURCE_DETECTED
        ),
    )
}

async fn cli(config: &Path, format: &str, verbose: bool, retry: &str) -> Output {
    let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_bzr"));
    command
        .kill_on_drop(true)
        .env_clear()
        .env("HOME", config.parent().unwrap())
        .env("USERPROFILE", config.parent().unwrap())
        .env("NO_PROXY", "127.0.0.1,localhost")
        .args(["--no-color", "--config"])
        .arg(config)
        .args(["--output", format, "--retry", retry, "--timeout", "5"]);
    if verbose {
        command.arg("-vvv");
    }
    command.args(["bug", "view", "42"]);
    tokio::time::timeout(std::time::Duration::from_secs(20), command.output())
        .await
        .unwrap()
        .unwrap()
}

fn fault(api: &str) -> ResponseTemplate {
    if api == "rest" {
        ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "error": true, "code": 32000, "message": MESSAGE
        }))
    } else {
        ResponseTemplate::new(200).set_body_string(format!(
            r#"<?xml version="1.0"?>
<methodResponse><fault><value><struct>
<member><name>faultCode</name><value><int>32000</int></value></member>
<member><name>faultString</name><value><string>{MESSAGE}</string></value></member>
</struct></value></fault></methodResponse>"#
        ))
    }
}

fn success(api: &str) -> ResponseTemplate {
    if api == "rest" {
        ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": [{"id":42, "summary":SUMMARY, "status":"NEW"}]
        }))
    } else {
        ResponseTemplate::new(200).set_body_string(format!(
            r#"<?xml version="1.0"?>
<methodResponse><params><param><value><struct>
<member><name>bugs</name><value><array><data><value><struct>
<member><name>id</name><value><int>42</int></value></member>
<member><name>summary</name><value><string>{SUMMARY}</string></value></member>
<member><name>status</name><value><string>NEW</string></value></member>
</struct></value></data></array></value></member>
</struct></value></param></params></methodResponse>"#
        ))
    }
}

fn route(api: &str) -> wiremock::MockBuilder {
    if api == "rest" {
        Mock::given(method("GET")).and(path("/rest/bug/42"))
    } else {
        Mock::given(method("POST")).and(path("/xmlrpc.cgi"))
    }
}

fn assert_redacted(stderr: &str, authenticated: bool) {
    for token in [
        "fixture-api-1415",
        "fixture-token-1415",
        "fixture-password-1415",
    ] {
        assert!(
            !stderr.contains(token),
            "diagnostic disclosed {token}: {stderr}"
        );
    }
    if authenticated {
        assert!(!stderr.contains(KEY), "{stderr}");
    }
    assert!(stderr.contains("[REDACTED]"), "{stderr}");
    assert!(stderr.contains("ordinary-marker"), "{stderr}");
    assert!(stderr.contains("ordinary-tail"), "{stderr}");
}

fn assert_error(output: &Output, format: &str, verbose: bool, code: i32) {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    if verbose {
        assert!(stderr.contains("DEBUG"), "{stderr}");
        if code == 4 {
            assert!(stderr.contains("TRACE"), "{stderr}");
        }
    }
    if format == "table" {
        assert!(stderr.contains("error: "), "{stderr}");
    } else {
        let line = stderr.lines().last().unwrap();
        let error: serde_json::Value = serde_json::from_str(line).unwrap();
        assert_eq!(error["error"]["exit_code"], code);
        assert_eq!(
            error["error"]["type"],
            if code == 5 { "http" } else { "api" }
        );
        assert!(error["error"]["message"]
            .as_str()
            .unwrap()
            .contains("ordinary-marker"));
        assert_eq!(error.get("schema_version").is_some(), format == "json");
        if !verbose {
            assert_eq!(stderr.lines().count(), 1);
        }
    }
}

#[tokio::test]
async fn cli_diagnostic_error_matrix() {
    for api in ["rest", "xmlrpc"] {
        for format in ["table", "json", "ndjson"] {
            for authenticated in [false, true] {
                for verbose in [false, true] {
                    let mock = MockServer::start().await;
                    let (tmp, _) = setup_empty_isolated_env();
                    let config = fixture_config(&tmp, &mock.uri(), api, authenticated);
                    route(api)
                        .respond_with(fault(api))
                        .expect(1)
                        .mount(&mock)
                        .await;
                    let output = cli(&config, format, verbose, "0").await;
                    assert_error(&output, format, verbose, 4);
                    assert_redacted(&String::from_utf8_lossy(&output.stderr), authenticated);
                    if !authenticated {
                        assert!(String::from_utf8_lossy(&output.stderr).contains(KEY));
                    }
                }
            }
        }
    }
}

#[tokio::test]
async fn cli_diagnostic_http_retry_exhaustion_matrix() {
    for api in ["rest", "xmlrpc"] {
        for format in ["table", "json", "ndjson"] {
            let mock = MockServer::start().await;
            let (tmp, _) = setup_empty_isolated_env();
            let config = fixture_config(&tmp, &mock.uri(), api, true);
            route(api)
                .respond_with(ResponseTemplate::new(503).set_body_string(MESSAGE))
                .expect(2)
                .mount(&mock)
                .await;
            let output = cli(&config, format, true, "1").await;
            assert_error(&output, format, true, 5);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert_redacted(&stderr, true);
            assert!(
                stderr.contains("transient failure; retrying after backoff"),
                "{stderr}"
            );
            assert!(stderr.contains("HTTP 503"), "{stderr}");
        }
    }
}

#[tokio::test]
async fn cli_diagnostic_retry_success_preserves_intentional_output() {
    for api in ["rest", "xmlrpc"] {
        for format in ["table", "json", "ndjson"] {
            let mock = MockServer::start().await;
            let (tmp, _) = setup_empty_isolated_env();
            let config = fixture_config(&tmp, &mock.uri(), api, true);
            route(api)
                .respond_with(ResponseTemplate::new(503).set_body_string(MESSAGE))
                .up_to_n_times(1)
                .with_priority(1)
                .mount(&mock)
                .await;
            route(api)
                .respond_with(success(api))
                .expect(1)
                .with_priority(2)
                .mount(&mock)
                .await;
            let output = cli(&config, format, true, "1").await;
            assert!(output.status.success(), "{output:?}");
            assert_eq!(mock.received_requests().await.unwrap().len(), 2);
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(stdout.contains(SUMMARY), "{stdout}");
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                stderr.contains("transient failure; retrying after backoff"),
                "{stderr}"
            );
            assert!(stderr.contains("TRACE"), "{stderr}");
            for token in [
                KEY,
                "fixture-api-1415",
                "fixture-token-1415",
                "fixture-password-1415",
                "fixture-intentional-1415",
            ] {
                assert!(
                    !stderr.contains(token),
                    "diagnostic disclosed {token}: {stderr}"
                );
            }
            if format != "table" {
                let value: serde_json::Value = serde_json::from_str(stdout.trim()).unwrap();
                let bug = if format == "json" {
                    &value["data"]
                } else {
                    &value
                };
                assert_eq!(bug["summary"], SUMMARY);
                assert_eq!(bug["id"], 42);
            }
        }
    }
}
