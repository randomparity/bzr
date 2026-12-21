//! Environment selection is exercised in isolated processes, never global test state.
#![expect(clippy::unwrap_used)]

use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::process::Output;
use std::time::Duration;
use tokio::process::Command;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn fixture(root: &tempfile::TempDir, url: &str, default: bool) -> std::path::PathBuf {
    bzr::test_helpers::write_config_to(
        root,
        &format!(
            "{}\n[servers.other]\nurl = 'https://other.invalid'\napi_mode = 'rest'\n\
             [servers.work]\nurl = '{url}'\napi_mode = 'rest'\n\
             [queries.saved]\nserver = 'work'\nproduct = ['A']\n\
             [queries.unbound]\nproduct = ['A']\n",
            if default {
                "default_server = 'other'"
            } else {
                ""
            }
        ),
    )
}

fn command(config: &Path, server: Option<&OsStr>, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_bzr"));
    command
        .kill_on_drop(true)
        .env_clear()
        .env("HOME", config.parent().unwrap())
        .env("USERPROFILE", config.parent().unwrap())
        .env("XDG_CONFIG_HOME", config.parent().unwrap())
        .env("NO_PROXY", "127.0.0.1,localhost")
        .args(["--no-color", "--api", "rest", "--config"])
        .arg(config)
        .args(args);
    if let Some(server) = server {
        command.env("BZR_SERVER", server);
    }
    command
}

async fn run(command: &mut Command) -> Output {
    tokio::time::timeout(Duration::from_secs(15), command.output())
        .await
        .unwrap()
        .unwrap()
}

fn success(output: &Output) {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[tokio::test]
async fn environment_server_web_precedence_and_unknown_name() {
    let root = tempfile::TempDir::new().unwrap();
    let config = fixture(&root, "https://work.example.test/base/", true);
    for (env, flags, base) in [
        (Some("work"), vec![], "https://work.example.test/base"),
        (None, vec![], "https://other.invalid"),
        (Some(""), vec![], "https://other.invalid"),
        (
            Some("unknown"),
            vec!["--server", "work"],
            "https://work.example.test/base",
        ),
        (
            Some("work"),
            vec!["--server-url", "https://inline.example.test"],
            "https://inline.example.test",
        ),
    ] {
        let mut args = flags;
        args.extend([
            "--json",
            "bug",
            "view",
            "--web",
            "alias&value",
            "042",
            "alias&value",
        ]);
        let output = run(&mut command(&config, env.map(OsStr::new), &args)).await;
        success(&output);
        let data =
            bzr::test_helpers::json_envelope_data(std::str::from_utf8(&output.stdout).unwrap());
        assert_eq!(
            data[0]["url"],
            format!("{base}/show_bug.cgi?id=alias%26value")
        );
        assert_eq!(data[1]["id"], "042");
        assert_eq!(data[2], data[0]);
    }
    let output = run(&mut command(
        &config,
        Some(OsStr::new("unknown")),
        &["--json", "bug", "view", "--web", "42"],
    ))
    .await;
    assert_eq!(output.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&output.stderr).contains("unknown"));
}

#[tokio::test]
async fn environment_server_inline_web_skips_profile_and_credentials() {
    let root = tempfile::TempDir::new().unwrap();
    let config = root.path().join("missing/config.toml");
    for broken in [false, true] {
        if broken {
            std::fs::create_dir_all(config.parent().unwrap()).unwrap();
            std::fs::write(&config, "[broken").unwrap();
        }
        let output = run(&mut command(
            &config,
            Some(OsStr::new("unknown")),
            &[
                "--server-url",
                "https://inline.example.test",
                "--server-api-key-env",
                "ABSENT_KEY",
                "--json",
                "bug",
                "view",
                "--web",
                "42",
            ],
        ))
        .await;
        success(&output);
        assert!(String::from_utf8_lossy(&output.stdout)
            .contains("https://inline.example.test/show_bug.cgi?id=42"));
        if broken {
            assert_eq!(std::fs::read_to_string(&config).unwrap(), "[broken");
        } else {
            assert!(!config.exists());
            assert!(!config.parent().unwrap().exists());
        }
    }
}

#[tokio::test]
async fn environment_server_query_and_url_precedence_without_default() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version": "5.3"})),
        )
        .expect(2)
        .mount(&mock)
        .await;
    let root = tempfile::TempDir::new().unwrap();
    for default in [false, true] {
        let config = fixture(&root, &mock.uri(), default);
        let matched = format!("{}/buglist.cgi?product=A", mock.uri());
        let unmatched = "https://unmatched.example.test/buglist.cgi?product=A";
        for (env, flags, action) in [
            ("work", vec![], vec!["bug", "list"]),
            ("work", vec![], vec!["query", "run", "unbound"]),
            ("unknown", vec![], vec!["query", "run", "saved"]),
            (
                "unknown",
                vec![],
                vec!["bug", "search", "--from-url", matched.as_str()],
            ),
            (
                "work",
                vec![],
                vec!["bug", "search", "--from-url", unmatched],
            ),
            (
                "unknown",
                vec!["--server", "work"],
                vec!["bug", "search", "--from-url", unmatched],
            ),
            (
                "unknown",
                vec!["--server-url", mock.uri().as_str()],
                vec!["bug", "search", "--from-url", unmatched],
            ),
        ] {
            let mut args = flags;
            args.push("--json");
            args.extend(action);
            let output = run(&mut command(&config, Some(OsStr::new(env)), &args)).await;
            success(&output);
            let warning = String::from_utf8_lossy(&output.stderr);
            assert!(!warning.contains("using default server"));
            if args.last().copied() == Some(unmatched) {
                assert!(warning.contains("unmatched.example.test"));
                if args.contains(&"--server-url") {
                    assert!(warning.contains("using inline server"));
                } else {
                    assert!(warning.contains("selected server 'work'"));
                }
            } else if args.last().copied() == Some(matched.as_str()) {
                assert!(!warning.contains("does not match"));
            }
        }
    }
    assert_eq!(
        mock.received_requests()
            .await
            .unwrap()
            .iter()
            .filter(|request| request.url.path() == "/rest/bug")
            .count(),
        14
    );
}

#[cfg(unix)]
fn malformed_server() -> OsString {
    use std::os::unix::ffi::OsStringExt;
    OsString::from_vec(b"private-server\xff".to_vec())
}

#[cfg(windows)]
fn malformed_server() -> OsString {
    use std::os::windows::ffi::OsStringExt;
    OsString::from_wide(&[0xd800])
}

#[tokio::test]
async fn environment_server_non_unicode_is_lazy() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"bugs": []})))
        .mount(&mock)
        .await;
    let root = tempfile::TempDir::new().unwrap();
    let config = fixture(&root, &mock.uri(), true);
    let malformed = malformed_server();
    for args in [
        vec!["--json", "bug", "view", "--web", "42"],
        vec!["--json", "bug", "list"],
        vec![
            "--json",
            "bug",
            "search",
            "--from-url",
            "https://unmatched.example.test/buglist.cgi?product=A",
        ],
        vec!["--json", "query", "run", "unbound"],
    ] {
        let output = run(&mut command(&config, Some(&malformed), &args)).await;
        assert_eq!(output.status.code(), Some(7));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("BZR_SERVER") && stderr.contains("unset"),
            "{stderr}"
        );
        assert!(!stderr.contains("private-server"));
    }
    let matched = format!("{}/buglist.cgi?product=A", mock.uri());
    for args in [
        vec!["--server", "work", "--json", "bug", "view", "--web", "42"],
        vec![
            "--server-url",
            "https://inline.example.test",
            "--json",
            "bug",
            "view",
            "--web",
            "42",
        ],
        vec!["--json", "query", "run", "saved"],
        vec!["--json", "bug", "search", "--from-url", matched.as_str()],
        vec!["--json", "schema", "bug"],
        vec!["--json", "config", "show"],
    ] {
        success(&run(&mut command(&config, Some(&malformed), &args)).await);
    }
}

#[tokio::test]
async fn environment_server_auth_uses_selected_named_profile() {
    let root = tempfile::TempDir::new().unwrap();
    let config = bzr::test_helpers::write_config_to(
        &root,
        "default_server='other'\n[servers.other]\nurl='https://other.invalid'\n\
        [servers.work]\nurl='https://work.invalid'\napi_key='synthetic'\n",
    );
    let output = run(&mut command(
        &config,
        Some(OsStr::new("work")),
        &[
            "--no-input",
            "auth",
            "login",
            "--email",
            "fixture@example.test",
        ],
    ))
    .await;
    assert_eq!(output.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&output.stderr).contains("already has an API-key credential"));
}

#[tokio::test]
async fn environment_server_help_and_existing_precedence() {
    let root = tempfile::TempDir::new().unwrap();
    let config = fixture(&root, "https://work.example.test", true);
    for flag in ["-h", "--help"] {
        let output = run(&mut command(
            &config,
            Some(OsStr::new("ambient-marker")),
            &[flag],
        ))
        .await;
        success(&output);
        let help = String::from_utf8(output.stdout).unwrap();
        for variable in ["BZR_OUTPUT", "BZR_CONFIG", "BZR_TIMEOUT", "BZR_SERVER"] {
            assert!(help.contains(variable), "{flag} omitted {variable}");
        }
        assert!(!help.contains("ambient-marker"));
    }
    for explicit_timeout in [false, true] {
        let mut args = vec!["--json", "--output", "ndjson"];
        if explicit_timeout {
            args.extend(["--timeout", "2"]);
        }
        args.extend(["bug", "view", "--web", "42"]);
        let output = run(command(&config, Some(OsStr::new("work")), &args)
            .env("BZR_CONFIG", root.path().join("absent.toml"))
            .env("BZR_OUTPUT", "table")
            .env("BZR_TIMEOUT", "invalid"))
        .await;
        success(&output);
        let data =
            bzr::test_helpers::json_envelope_data(std::str::from_utf8(&output.stdout).unwrap());
        assert_eq!(
            data[0]["url"],
            "https://work.example.test/show_bug.cgi?id=42"
        );
        assert_eq!(
            String::from_utf8_lossy(&output.stderr).contains("invalid BZR_TIMEOUT"),
            !explicit_timeout
        );
    }
}

#[tokio::test]
async fn inline_web_base_validation_preserves_ports_subpaths_and_aliases() {
    let root = tempfile::TempDir::new().unwrap();
    let config = root.path().join("missing.toml");
    for base in [
        "https://inline.example.test/bz?x=1",
        "https://inline.example.test/bz#home",
        "https://inline.example.test?",
        "https://inline.example.test#",
        "not-a-url",
        "https://",
        "file:///synthetic",
        "mailto:synthetic@example.test",
    ] {
        let output = run(&mut command(
            &config,
            Some(OsStr::new("unknown")),
            &["--server-url", base, "--json", "bug", "view", "--web", "42"],
        ))
        .await;
        assert_eq!(output.status.code(), Some(7), "{base}: {output:?}");
        let error: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap();
        assert_eq!(error["error"]["field"], "--server-url");
        assert!(error["error"]["message"]
            .as_str()
            .unwrap()
            .contains("base URL"));
        assert!(output.stdout.is_empty());
    }
    for base in [
        "https://inline.example.test:9443/bugzilla/",
        "http://inline.example.test:8080/bugzilla",
    ] {
        let output = run(&mut command(
            &config,
            Some(OsStr::new("unknown")),
            &[
                "--server-url",
                base,
                "--server-api-key-env",
                "ABSENT_KEY",
                "--json",
                "bug",
                "view",
                "--web",
                "alias&value",
                "042",
                "alias&value",
            ],
        ))
        .await;
        success(&output);
        let data =
            bzr::test_helpers::json_envelope_data(std::str::from_utf8(&output.stdout).unwrap());
        assert_eq!(
            data[0]["url"],
            format!(
                "{}/show_bug.cgi?id=alias%26value",
                base.trim_end_matches('/')
            )
        );
        assert_eq!(data[1]["id"], "042");
        assert_eq!(data[2], data[0]);
    }
    assert!(!config.exists());
}

#[tokio::test]
async fn inline_web_uses_parsed_url_serialization() {
    let root = tempfile::TempDir::new().unwrap();
    let config = root.path().join("missing.toml");
    let alias = "alias%2Fvalue &/";
    for (base, expected) in [
        (
            " https://INLINE.example.test:9443/bugzilla/ ",
            "https://inline.example.test:9443/bugzilla",
        ),
        (
            "\thttps://INLINE.example.test:9443/bugzilla/\n",
            "https://inline.example.test:9443/bugzilla",
        ),
        (
            "https://inline.example.test:9443 ",
            "https://inline.example.test:9443",
        ),
        (
            "https://INLINE.example.test:443/bugzilla/",
            "https://inline.example.test/bugzilla",
        ),
        (
            "http://INLINE.example.test:80/bugzilla/",
            "http://inline.example.test/bugzilla",
        ),
        (
            "https://in\tline.exa\nmple.test:9443/bug%20zilla/",
            "https://inline.example.test:9443/bug%20zilla",
        ),
    ] {
        let output = run(&mut command(
            &config,
            Some(OsStr::new("unknown")),
            &[
                "--server-url",
                base,
                "--server-api-key-env",
                "ABSENT_KEY",
                "--json",
                "bug",
                "view",
                "--web",
                alias,
                "042",
                alias,
            ],
        ))
        .await;
        success(&output);
        let data =
            bzr::test_helpers::json_envelope_data(std::str::from_utf8(&output.stdout).unwrap());
        assert_eq!(
            data[0]["url"],
            format!("{expected}/show_bug.cgi?id=alias%252Fvalue%20%26%2F")
        );
        assert_eq!(data[1]["id"], "042");
        assert_eq!(data[2], data[0]);
        let parsed = url::Url::parse(data[0]["url"].as_str().unwrap()).unwrap();
        assert_eq!(parsed.query_pairs().next().unwrap().1, alias);
    }
    assert!(!config.exists());
}
