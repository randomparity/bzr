#![expect(clippy::expect_used)]

use super::*;
use std::ffi::OsStr;
use std::sync::{Mutex, OnceLock};

fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    static ENV_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    ENV_LOCK
        .get_or_init(|| Mutex::new(()))
        .lock()
        .expect("env lock poisoned")
}

fn with_bzr_output<T>(value: Option<&str>, f: impl FnOnce() -> T) -> T {
    let _guard = env_lock();
    let old = std::env::var("BZR_OUTPUT").ok();
    match value {
        Some(value) => unsafe { std::env::set_var("BZR_OUTPUT", value) },
        None => unsafe { std::env::remove_var("BZR_OUTPUT") },
    }

    let result = f();

    match old {
        Some(old) => unsafe { std::env::set_var("BZR_OUTPUT", old) },
        None => unsafe { std::env::remove_var("BZR_OUTPUT") },
    }

    result
}

/// Parse a `Cli` with all flags at their defaults, for the `resolve_format`
/// tests that only mutate public flag fields. Uses the real parser (rather
/// than a struct literal) because the `command` field is crate-internal.
fn base_cli() -> Cli {
    use clap::Parser;
    Cli::try_parse_from(["bzr", "whoami"]).expect("base cli parses")
}

#[test]
fn resolve_format_json_flag() {
    let mut cli = base_cli();
    cli.json = true;
    let fmt = resolve_format(&cli).expect("should resolve");
    assert_eq!(fmt, OutputFormat::Json);
}

#[test]
fn resolve_format_output_json() {
    let mut cli = base_cli();
    cli.output = Some(OutputFormat::Json);
    let fmt = resolve_format(&cli).expect("should resolve");
    assert_eq!(fmt, OutputFormat::Json);
}

#[test]
fn resolve_format_output_table() {
    let mut cli = base_cli();
    cli.output = Some(OutputFormat::Table);
    let fmt = resolve_format(&cli).expect("should resolve");
    assert_eq!(fmt, OutputFormat::Table);
}

#[test]
fn resolve_format_json_overrides_output() {
    let mut cli = base_cli();
    cli.json = true;
    cli.output = Some(OutputFormat::Table);
    let fmt = resolve_format(&cli).expect("should resolve");
    assert_eq!(fmt, OutputFormat::Json);
}

#[test]
fn resolve_format_output_overrides_env() {
    with_bzr_output(Some("json"), || {
        let mut cli = base_cli();
        cli.output = Some(OutputFormat::Table);
        let fmt = resolve_format(&cli).expect("should resolve");
        assert_eq!(fmt, OutputFormat::Table);
    });
}

#[test]
fn resolve_format_json_overrides_env() {
    with_bzr_output(Some("table"), || {
        let mut cli = base_cli();
        cli.json = true;
        let fmt = resolve_format(&cli).expect("should resolve");
        assert_eq!(fmt, OutputFormat::Json);
    });
}

#[test]
fn resolve_format_env_json() {
    with_bzr_output(Some("json"), || {
        let cli = base_cli();
        let fmt = resolve_format(&cli).expect("should resolve");
        assert_eq!(fmt, OutputFormat::Json);
    });
}

#[test]
fn resolve_format_invalid_env_returns_input_validation_error() {
    with_bzr_output(Some("xml"), || {
        let cli = base_cli();
        let err = resolve_format(&cli).expect_err("invalid format should fail");
        assert!(matches!(err, BzrError::InputValidation { .. }));
    });
}

#[test]
fn tracing_filter_quiet_returns_off() {
    assert_eq!(tracing_filter_directive(true, 0, false), Some("off"));
}

#[test]
fn tracing_filter_quiet_overrides_verbose() {
    assert_eq!(tracing_filter_directive(true, 3, false), Some("off"));
}

#[test]
fn tracing_filter_quiet_overrides_rust_log() {
    assert_eq!(tracing_filter_directive(true, 0, true), Some("off"));
}

#[test]
fn tracing_filter_rust_log_defers() {
    assert_eq!(tracing_filter_directive(false, 0, true), None);
}

#[test]
fn tracing_filter_default_warn() {
    assert_eq!(tracing_filter_directive(false, 0, false), Some("bzr=warn"));
}

#[test]
fn tracing_filter_verbose_levels() {
    assert_eq!(tracing_filter_directive(false, 1, false), Some("bzr=info"));
    assert_eq!(tracing_filter_directive(false, 2, false), Some("bzr=debug"));
    assert_eq!(tracing_filter_directive(false, 3, false), Some("bzr=trace"));
    assert_eq!(
        tracing_filter_directive(false, 10, false),
        Some("bzr=trace")
    );
}

#[test]
fn resolve_format_falls_back_to_tty_detection() {
    // With no flags and no BZR_OUTPUT env var, resolve_format() reaches
    // the is_terminal() branch. Output depends on whether stdout is a TTY
    // when tests run, but either way the call must succeed.
    with_bzr_output(None, || {
        let cli = base_cli();
        let fmt = resolve_format(&cli).expect("should resolve");
        assert!(matches!(fmt, OutputFormat::Json | OutputFormat::Table));
    });
}

#[test]
fn table_width_for_format_skips_resolver_for_json_family() {
    use std::cell::Cell;

    let called = Cell::new(false);
    let width = table_width_for_format(OutputFormat::Json, || {
        called.set(true);
        bzr::output::writers::resolve_table_width(None, Some(80))
    });

    assert_eq!(width, bzr::output::writers::TableWidth::default());
    assert!(!called.get());
}

#[test]
fn table_width_for_format_resolves_table_output() {
    let width = table_width_for_format(OutputFormat::Table, || {
        bzr::output::writers::resolve_table_width(None, Some(80))
    });

    assert_eq!(
        width,
        bzr::output::writers::resolve_table_width(None, Some(80))
    );
}

#[test]
fn exit_code_maps_known_error_to_exit_code() {
    // Spot-check that exit_code() produces an ExitCode for an in-range value.
    // The ExitCode type is opaque, so we only verify the call succeeds.
    let err = BzrError::input("bad input".into());
    let code = exit_code(err.exit_code());
    // ExitCode does not implement PartialEq; compare via Debug instead.
    let rendered = format!("{code:?}");
    assert!(
        rendered.contains(&err.exit_code().to_string()),
        "expected ExitCode debug to include {}, got {rendered}",
        err.exit_code()
    );
}

#[test]
fn exit_code_maps_non_validation_variant() {
    // Cover the non-validation branch as well.
    let err = BzrError::Auth("boom".into());
    let code = exit_code(err.exit_code());
    let rendered = format!("{code:?}");
    assert!(rendered.contains(&err.exit_code().to_string()));
}

#[test]
fn exit_code_maps_highest_code() {
    let err = BzrError::MidAirCollision {
        evidence: Box::new(bzr::error::collision::CollisionEvidence::unavailable(
            "fixture",
        )),
        id: 123,
        expected: "2026-06-22T01:02:03Z".into(),
        actual: "2026-06-22T01:02:04Z".into(),
    };
    assert_eq!(err.exit_code(), 14);
    let code = exit_code(err.exit_code());
    let rendered = format!("{code:?}");
    assert!(
        rendered.contains("14"),
        "expected ExitCode debug to include 14, got {rendered}"
    );
}

#[test]
fn handle_format_error_escapes_and_returns_exit_code() {
    let err = BzrError::Config("bad\u{1b}[2J".into());
    let mut buf = Vec::new();
    let code = handle_format_error(&err, OutputFormat::Table, &mut buf);

    let rendered = String::from_utf8(buf).expect("sink output must be UTF-8");
    assert!(
        rendered.starts_with("error: "),
        "conventional prefix: {rendered:?}"
    );
    assert!(
        rendered.contains("\\u{1b}"),
        "the ESC must be escaped in the format-resolution error line: {rendered:?}"
    );
    assert!(
        !rendered.contains('\u{1b}'),
        "no raw control may reach the sink: {rendered:?}"
    );
    let dbg = format!("{code:?}");
    assert!(
        dbg.contains(&err.exit_code().to_string()),
        "must return the error's exit code, got {dbg}"
    );
}

#[test]
fn format_dispatch_error_renders_json() {
    let err = BzrError::Config("bad config".into());
    let err = DispatchError::from(err);
    let out = format_dispatch_error(&err, OutputFormat::Json);
    let parsed: serde_json::Value = serde_json::from_str(&out).expect("output must be valid JSON");
    assert_eq!(
        parsed["schema_version"],
        bzr::output::SCHEMA_VERSION,
        "--json error output must carry the schema_version envelope: {out}"
    );
    let inner = parsed.get("error").expect("has error key");
    assert_eq!(inner["type"], err.error_type());
    assert_eq!(inner["exit_code"], err.exit_code());
    assert!(
        inner["message"]
            .as_str()
            .expect("message is string")
            .contains("bad config"),
        "message should contain underlying error: {out}"
    );
}

#[test]
fn format_dispatch_error_ndjson_renders_compact_json_object() {
    // Under --output ndjson the error must stay a parseable JSON object (one
    // compact line), not degrade to the human `error: …` table form.
    let err = BzrError::Config("bad config".into());
    let err = DispatchError::from(err);
    let out = format_dispatch_error(&err, OutputFormat::Ndjson);
    assert!(
        !out.starts_with("error:"),
        "ndjson error must be JSON: {out}"
    );
    assert!(!out.contains('\n'), "ndjson error must be one line: {out}");
    let parsed: serde_json::Value = serde_json::from_str(&out).expect("output must be valid JSON");
    assert_eq!(parsed["error"]["exit_code"], err.exit_code());
    assert!(
        parsed.get("schema_version").is_none(),
        "ndjson error must stay bare (no schema_version): {out}"
    );
}

#[test]
fn format_dispatch_error_collision_carries_retry_tokens() {
    let err = BzrError::MidAirCollision {
        evidence: Box::new(bzr::error::collision::CollisionEvidence::unavailable(
            "fixture",
        )),
        id: 12345,
        expected: "TOKEN-A".into(),
        actual: "2026-06-22T01:02:04Z".into(),
    };
    let err = DispatchError::from(err);
    for format in [OutputFormat::Json, OutputFormat::Ndjson] {
        let out = format_dispatch_error(&err, format);
        let parsed: serde_json::Value =
            serde_json::from_str(&out).expect("output must be valid JSON");
        let inner = &parsed["error"];
        assert_eq!(inner["type"], "collision", "{out}");
        assert_eq!(inner["bug_id"], 12345, "{out}");
        assert_eq!(inner["last_change_time"], "2026-06-22T01:02:04Z", "{out}");
        assert_eq!(inner["if_match_token"], "TOKEN-A", "{out}");
    }
}

#[test]
fn format_dispatch_error_input_field_carries_field_and_value() {
    let err = BzrError::input_field(
        "deadline: 'nope' is not a valid date".into(),
        "deadline",
        Some("nope".into()),
    );
    let err = DispatchError::from(err);
    let out = format_dispatch_error(&err, OutputFormat::Json);
    let parsed: serde_json::Value = serde_json::from_str(&out).expect("output must be valid JSON");
    assert_eq!(parsed["error"]["field"], "deadline", "{out}");
    assert_eq!(parsed["error"]["value"], "nope", "{out}");
}

#[test]
fn format_dispatch_error_universal_keys_present_and_correct_across_variants() {
    // The foreign-wrapped variant Http(reqwest::Error) has no public
    // constructor and is covered transitively by the shared formatter path.
    let errors = [
        BzrError::Config("c".into()),
        BzrError::input("bad flag".into()),
        BzrError::input_field("m".into(), "f", Some("v".into())),
        BzrError::NotFound {
            resource: "bug",
            id: "1".into(),
        },
        BzrError::UnsupportedServerCapability {
            capability: "RedHat".into(),
            status: bzr::error::CAPABILITY_ABSENT,
            operation: "saved search 'triage'".into(),
            detail: "server does not implement it".into(),
        },
        BzrError::ResponseTooLarge {
            operation: "response body".into(),
            limit_bytes: 67_108_864,
            status: Some(503),
        },
        BzrError::HttpStatus {
            status: 404,
            body: "nf".into(),
        },
        BzrError::Api {
            code: 101,
            message: "bad".into(),
        },
        BzrError::BatchPartialFailure {
            succeeded: 1,
            failed: 2,
        },
        BzrError::MidAirCollision {
            evidence: Box::new(bzr::error::collision::CollisionEvidence::unavailable(
                "fixture",
            )),
            id: 9,
            expected: "a".into(),
            actual: "b".into(),
        },
    ];
    for err in errors.map(DispatchError::from) {
        let out = format_dispatch_error(&err, OutputFormat::Ndjson);
        let parsed: serde_json::Value =
            serde_json::from_str(&out).expect("output must be valid JSON");
        let inner = &parsed["error"];
        assert_eq!(inner["type"], err.error_type(), "{out}");
        assert_eq!(inner["exit_code"], err.exit_code(), "{out}");
        assert_eq!(
            inner["message"].as_str().expect("message is string"),
            err.to_string(),
            "{out}"
        );
    }
}

async fn schema_from_command(name: &str) -> serde_json::Value {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut writers = bzr::output::writers::Writers::new(&mut out, &mut err);

    bzr::commands::schema::execute(
        Some(name),
        &bzr::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None),
        &mut writers,
    )
    .await
    .expect("schema must be published");

    serde_json::from_slice(&out).expect("schema output must be valid JSON")
}

fn assert_error_matches_schema(schema: &serde_json::Value, value: &serde_json::Value) {
    let envelope_required = schema
        .get("required")
        .and_then(serde_json::Value::as_array)
        .expect("schema must declare required top-level fields");
    assert!(
        envelope_required.iter().any(|field| field == "error"),
        "schema must require the top-level error envelope"
    );

    let error_schema = schema
        .pointer("/properties/error")
        .expect("schema must describe error property");
    let required = error_schema
        .get("required")
        .and_then(serde_json::Value::as_array)
        .expect("error property must declare required fields");
    let mut required_names: Vec<_> = required
        .iter()
        .map(|field| field.as_str().expect("required field must be a string"))
        .collect();
    required_names.sort_unstable();
    assert_eq!(required_names, ["exit_code", "message", "type"]);
    let error = value
        .get("error")
        .and_then(serde_json::Value::as_object)
        .expect("formatted value must contain an error object");
    let properties = error_schema
        .get("properties")
        .and_then(serde_json::Value::as_object)
        .expect("error property must declare nested properties");

    for key in ["type", "message", "exit_code"] {
        assert!(
            required.iter().any(|field| field == key),
            "schema must require error.{key}"
        );
        assert!(error.contains_key(key), "formatted error missing {key}");
        assert!(
            properties.contains_key(key),
            "schema must describe error.{key}"
        );
    }

    assert!(error["type"].is_string());
    assert!(error["message"].is_string());
    assert!(error["exit_code"].is_i64() || error["exit_code"].is_u64());

    let exit_code = error["exit_code"]
        .as_i64()
        .expect("formatted exit_code must fit in i64");
    let exit_code_schema = properties
        .get("exit_code")
        .expect("schema must describe error.exit_code");
    let minimum = exit_code_schema
        .get("minimum")
        .and_then(serde_json::Value::as_i64)
        .expect("schema must declare error.exit_code minimum");
    let maximum = exit_code_schema
        .get("maximum")
        .and_then(serde_json::Value::as_i64)
        .expect("schema must declare error.exit_code maximum");
    assert!(
        (minimum..=maximum).contains(&exit_code),
        "formatted exit_code {exit_code} outside schema bounds {minimum}..={maximum}"
    );

    // Enforce additionalProperties:false ourselves (the checks above do not):
    // every key the formatter emits must be declared in the schema, so a typo'd
    // or undeclared structured-detail key fails the test.
    for (key, value) in error {
        assert!(
            properties.contains_key(key),
            "error.{key} is not declared in schema"
        );
        let property = &properties[key];
        let valid = match property["type"].as_str().expect("schema type") {
            "string" => value.is_string(),
            "integer" => value.is_i64() || value.is_u64(),
            "boolean" => value.is_boolean(),
            "array" => value.is_array(),
            "object" => value.is_object(),
            _ => false,
        };
        assert!(valid, "error.{key} has wrong type: {value}");
        if let Some(values) = property.get("enum").and_then(serde_json::Value::as_array) {
            assert!(
                values.contains(value),
                "error.{key} has undocumented enum value {value}"
            );
        }
    }
}

#[tokio::test]
async fn format_dispatch_error_json_family_matches_published_schema() {
    let mut schema = schema_from_command("error").await;
    let evidence = schema
        .pointer_mut("/properties/error/properties/evidence")
        .expect("error schema must describe collision evidence");
    assert_eq!(
        *evidence,
        serde_json::json!({"$ref": "collision-evidence.json"})
    );
    *evidence = schema_from_command("collision-evidence").await;
    let errors = [
        BzrError::BugUpdate {
            id: 42,
            redirected: false,
            source: Box::new(BzrError::Api {
                code: 115,
                message: "denied".into(),
            }),
        },
        BzrError::HttpResponse {
            source: Box::new(BzrError::Api {
                code: 100_500,
                message: "fault".into(),
            }),
            status: 503,
            retry_after_secs: Some(70),
            kind: Some(bzr::error::HttpErrorKind::Timeout),
        },
        BzrError::XmlRpcFault {
            message: "fault".into(),
            code_status: bzr::error::FaultCodeStatus::Missing,
        },
        BzrError::XmlRpcFallback {
            message: "both failed".into(),
            source: Box::new(BzrError::HttpStatus {
                status: 503,
                body: "fault".into(),
            }),
        },
        BzrError::input("bad input".into()),
        BzrError::input_field("bad date".into(), "--deadline", Some("nope".into())),
        BzrError::NotFound {
            resource: "bug",
            id: "404".into(),
        },
        BzrError::UnsupportedServerCapability {
            capability: "RedHat".into(),
            status: bzr::error::CAPABILITY_ABSENT,
            operation: "saved search 'triage'".into(),
            detail: "server does not implement it".into(),
        },
        BzrError::ResponseTooLarge {
            operation: "response body".into(),
            limit_bytes: 67_108_864,
            status: Some(503),
        },
        BzrError::HttpStatus {
            status: 404,
            body: "Not Found".into(),
        },
        BzrError::Api {
            code: 101,
            message: "Invalid Bug ID".into(),
        },
        BzrError::BatchPartialFailure {
            succeeded: 2,
            failed: 1,
        },
        BzrError::PinMismatch {
            server: "bugzilla.example".into(),
            expected: "AAAA".into(),
            actual: "BBBB".into(),
        },
        BzrError::MidAirCollision {
            evidence: Box::new(bzr::error::collision::CollisionEvidence::unavailable(
                "fixture",
            )),
            id: 123,
            expected: "2026-06-22T01:02:03Z".into(),
            actual: "2026-06-22T01:02:04Z".into(),
        },
    ];

    for err in errors.map(DispatchError::from) {
        for format in [OutputFormat::Json, OutputFormat::Ndjson] {
            let out = format_dispatch_error(&err, format);
            let parsed: serde_json::Value =
                serde_json::from_str(&out).expect("output must be valid JSON");
            assert_error_matches_schema(&schema, &parsed);
        }
    }
}

#[test]
fn format_dispatch_error_renders_table() {
    let err = BzrError::Config("bad config".into());
    let err = DispatchError::from(err);
    let out = format_dispatch_error(&err, OutputFormat::Table);
    assert!(out.starts_with("error:"), "got {out:?}");
    assert!(out.contains("bad config"), "got {out:?}");
}

#[test]
fn format_dispatch_error_table_for_non_config_error() {
    let err = BzrError::Auth("kaboom".into());
    let err = DispatchError::from(err);
    let out = format_dispatch_error(&err, OutputFormat::Table);
    assert!(out.contains("kaboom"));
}

/// `--json` / `--output ndjson` render the error message through the same
/// `Display` impl as the table path, so redaction lands on every format from
/// the one seam. Asserting all three here is what makes that shared, rather
/// than a property of the human path alone.
#[test]
fn format_dispatch_error_redacts_echoed_api_key_on_every_format() {
    let errs = [
        BzrError::Api {
            code: 32000,
            message: "bad request: /rest/bug?Bugzilla_api_key=SUPERSECRET&id=1".into(),
        },
        BzrError::HttpStatus {
            status: 401,
            body: "unauthorized for /rest/bug?Bugzilla_api_key=SUPERSECRET".into(),
        },
    ];
    for err in errs.map(DispatchError::from) {
        for format in [
            OutputFormat::Json,
            OutputFormat::Ndjson,
            OutputFormat::Table,
        ] {
            let out = format_dispatch_error(&err, format);
            assert!(
                !out.contains("SUPERSECRET"),
                "{} leaked the key on {format:?}: {out}",
                err.error_type()
            );
            assert!(
                out.contains("Bugzilla_api_key=[REDACTED]"),
                "{} not redacted on {format:?}: {out}",
                err.error_type()
            );
        }
    }
}

#[test]
fn format_dispatch_error_table_escapes_server_controls() {
    let err = BzrError::Api {
        code: 400,
        message: "hostile\u{1b}\u{202e}".into(),
    };
    let err = DispatchError::from(err);
    let table = format_dispatch_error(&err, OutputFormat::Table);
    assert!(table.starts_with("error: "), "{table}");
    assert!(
        table.contains("\\u{1b}"),
        "ESC must be escaped in table mode: {table}"
    );
    assert!(
        table.contains("\\u{202e}"),
        "bidi must be escaped in table mode: {table}"
    );
    assert!(
        !table.contains('\u{1b}'),
        "no raw ESC in table mode: {table}"
    );
    assert!(
        !table.contains('\u{202e}'),
        "no raw bidi in table mode: {table}"
    );

    for format in [OutputFormat::Json, OutputFormat::Ndjson] {
        let json = format_dispatch_error(&err, format);
        assert!(json.contains("\\u001b"));
        assert!(json.contains("\\u202e"));
        assert!(!json.contains('\u{202e}'));
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
        assert_eq!(parsed["error"]["message"], err.to_string());
    }
}

#[test]
fn format_dispatch_error_table_keeps_bzr_authored_hint_lines() {
    // Several BzrError displays end in a bzr-authored, multi-line remediation hint:
    // `tls::error::TLS_HINT` (appended to BzrError::Http), the "TLS certificate not
    // trusted" body in commands::runtime::shared::connection::tls_trust, and the
    // ISO-8601 rejection in validation::datetime. Escaping the whole display turned
    // every one of those into a single line of literal `\n`, which is the actionable
    // remediation text for the most common first-run failure. Escaping is per line,
    // so the hint keeps its lines and its indentation.
    let err = BzrError::Config(
        "TLS certificate not trusted. To connect, use one of:\n  \
         bzr config set-server <NAME> --tls-insecure\n  \
         bzr config set-server <NAME> --tls-pin-sha256 <PIN>"
            .into(),
    );
    let err = DispatchError::from(err);
    let table = format_dispatch_error(&err, OutputFormat::Table);

    assert_eq!(
        table,
        "error: Config error: TLS certificate not trusted. To connect, use one of:\n  \
         bzr config set-server <NAME> --tls-insecure\n  \
         bzr config set-server <NAME> --tls-pin-sha256 <PIN>",
        "the hint must render as three indented lines, not one line of literal \\n"
    );
    assert!(
        !table.contains("\\n"),
        "no literal backslash-n may appear: {table:?}"
    );
}

#[test]
fn format_dispatch_error_table_escapes_controls_on_every_line() {
    // The per-line split is a layout concession, not an escaping hole: a server
    // message that embeds its own newline renders as an extra line (a free-form error
    // line has no row structure to forge — ADR 0070), but every Cc and bidi character
    // on each of those lines is still escaped.
    let err = BzrError::Api {
        code: 400,
        message: "first\u{1b}[2J\nsecond\u{202e}tail".into(),
    };
    let err = DispatchError::from(err);
    let table = format_dispatch_error(&err, OutputFormat::Table);

    assert_eq!(
        table.lines().count(),
        2,
        "the server newline splits: {table:?}"
    );
    assert!(
        table.contains("first\\u{1b}[2J"),
        "the ESC on line 1 must be escaped: {table:?}"
    );
    assert!(
        table.contains("second\\u{202e}tail"),
        "the bidi override on line 2 must be escaped: {table:?}"
    );
    assert!(
        !table.contains('\u{1b}') && !table.contains('\u{202e}'),
        "no raw control may survive on any line: {table:?}"
    );
}

#[cfg(feature = "test-helpers")]
#[tokio::test]
async fn format_dispatch_error_redacts_bare_configured_key_and_clears_context() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, ResponseTemplate};

    let (mock, _tmp, config_path) = bzr::test_helpers::setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42"))
        .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
            "error": true,
            "code": 32000,
            "message": "server rejected test-key"
        })))
        .mount(&mock)
        .await;

    for format in [
        OutputFormat::Json,
        OutputFormat::Ndjson,
        OutputFormat::Table,
    ] {
        let config = config_path.to_string_lossy();
        let cli = Cli::try_parse_from([
            "bzr",
            "--config",
            config.as_ref(),
            "--server",
            "test",
            "bug",
            "view",
            "42",
        ])
        .expect("CLI parses");
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let mut writers = bzr::output::writers::Writers::new(&mut stdout, &mut stderr);
        let err = bzr::dispatch(&cli, format, &mut writers)
            .await
            .expect_err("mocked Bugzilla error");

        let out = format_dispatch_error(&err, format);
        assert!(!out.contains("test-key"), "key leaked on {format:?}: {out}");
        assert!(out.contains("[REDACTED]"), "key not masked: {out}");

        let unrelated = BzrError::Api {
            code: 1,
            message: "unrelated test-key text".into(),
        };
        assert!(
            unrelated.to_string().contains("test-key"),
            "formatting did not clear the redaction context"
        );
    }
}

// `tracing_ansi_enabled` truth table. The helper takes its inputs as
// parameters, so these cases need no environment mutation and no `env_lock`.

#[test]
fn tracing_ansi_enabled_on_a_terminal_without_overrides() {
    assert!(tracing_ansi_enabled(false, None, true));
}

#[test]
fn tracing_ansi_enabled_treats_empty_no_color_as_unset() {
    assert!(tracing_ansi_enabled(false, Some(OsStr::new("")), true));
}

#[test]
fn tracing_ansi_disabled_off_a_terminal() {
    assert!(!tracing_ansi_enabled(false, None, false));
}

#[test]
fn tracing_ansi_disabled_by_the_no_color_flag() {
    assert!(!tracing_ansi_enabled(true, None, true));
}

#[test]
fn tracing_ansi_disabled_by_a_non_empty_no_color_env() {
    assert!(!tracing_ansi_enabled(false, Some(OsStr::new("1")), true));
}

#[test]
fn tracing_ansi_off_a_terminal_ignores_an_empty_no_color_env() {
    assert!(!tracing_ansi_enabled(false, Some(OsStr::new("")), false));
}

#[test]
fn format_dispatch_error_bidi_preserves_structured_values() {
    let controls = concat!(
        "\u{202a}\u{202b}\u{202c}\u{202d}\u{202e}",
        "\u{2066}\u{2067}\u{2068}\u{2069}\u{200e}\u{200f}\u{61c}",
    );
    for control in controls.chars() {
        let value = format!("\\u202e\\{control}é\u{200c}\u{200d}\n");
        let err = BzrError::input_field(value.clone(), &value, Some(value.clone()));
        let err = DispatchError::from(err);
        for format in [OutputFormat::Json, OutputFormat::Ndjson] {
            let out = format_dispatch_error(&err, format);
            assert!(!out.contains(control), "raw bidi in {format:?}");
            assert!(!out.contains('\n'));
            let parsed: serde_json::Value = serde_json::from_str(&out).expect("valid JSON");
            assert_eq!(parsed["error"]["field"], value);
            assert_eq!(parsed["error"]["value"], value);
            assert_eq!(parsed["error"]["message"], err.to_string());
            assert_eq!(parsed["error"]["exit_code"], err.exit_code());
            assert_eq!(
                parsed.get("schema_version").is_some(),
                format == OutputFormat::Json
            );
        }
    }
}

#[test]
fn global_server_selection_rejects_split_placements() {
    for command in [
        vec!["config", "show"],
        vec!["query", "run", "saved"],
        vec!["bug", "list"],
    ] {
        for inline_first in [true, false] {
            let (first, second) = if inline_first {
                (
                    ["--server-url", "https://example.com"],
                    ["--server", "named"],
                )
            } else {
                (
                    ["--server", "named"],
                    ["--server-url", "https://example.com"],
                )
            };
            let mut args = vec!["bzr"];
            args.extend(first);
            args.extend(&command);
            args.extend(second);
            let cli = Cli::try_parse_from(args).expect("raw clap permits split-level globals");
            let error = validate_global_server_selection(&cli).expect_err("conflicting selectors");
            assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
            assert_eq!(error.exit_code(), 2);
            assert!(error.to_string().contains("cannot be used with"));
        }
    }
}

#[test]
fn global_server_selection_accepts_single_or_no_selector() {
    for flags in [
        vec![],
        vec!["--server", "named"],
        vec!["--server-url", "https://example.com"],
    ] {
        let mut args = vec!["bzr", "config", "show"];
        args.extend(flags);
        let cli = Cli::try_parse_from(args).expect("valid CLI");
        assert!(validate_global_server_selection(&cli).is_ok());
    }
}

#[test]
fn startup_format_recovers_selectors_and_automatic_fallback() {
    use OutputFormat::{Json, Ndjson, Table};
    let cases: &[(&[&str], Option<&str>, bool, OutputFormat)] = &[
        (&[], None, true, Table),
        (&[], None, false, Json),
        (&[], Some("ndjson"), true, Ndjson),
        (&[], Some("invalid"), true, Table),
        (&[], Some("invalid"), false, Json),
        (&["--output", "table"], Some("json"), false, Table),
        (&["schema", "--output=ndjson"], Some("table"), true, Ndjson),
        (&["--json", "--output", "table"], Some("ndjson"), true, Json),
        (&["--output", "--json"], Some("table"), true, Json),
        (&["--output", "invalid"], Some("ndjson"), false, Json),
        (&["--output=invalid"], Some("json"), true, Table),
        (&["--output"], Some("ndjson"), true, Table),
        (&["--", "--json"], Some("table"), false, Table),
        (
            &["--output=ndjson", "--", "--output=table"],
            None,
            true,
            Ndjson,
        ),
        (&["--output=json", "--output=table"], None, false, Table),
        (&["--description=--json"], Some("table"), false, Table),
        (&["--json=false"], Some("table"), false, Table),
    ];
    for (args, env, terminal, expected) in cases {
        let args: Vec<_> = args.iter().map(std::ffi::OsString::from).collect();
        assert_eq!(
            startup_error_format(&args, *env, *terminal),
            *expected,
            "{args:?}"
        );
    }
}

#[cfg(any(unix, windows))]
#[test]
fn startup_format_non_unicode_arguments_fall_back_without_panicking() {
    #[cfg(unix)]
    let invalid = {
        use std::os::unix::ffi::OsStringExt;
        std::ffi::OsString::from_vec(vec![0xff])
    };
    #[cfg(windows)]
    let invalid = {
        use std::os::windows::ffi::OsStringExt;
        std::ffi::OsString::from_wide(&[0xd800])
    };
    let mut joined = std::ffi::OsString::from("--output=");
    joined.push(&invalid);
    assert_eq!(
        startup_error_format(std::slice::from_ref(&invalid), Some("ndjson"), true),
        OutputFormat::Ndjson
    );
    assert_eq!(
        startup_error_format(&["--output".into(), invalid], Some("ndjson"), false),
        OutputFormat::Json
    );
    for env in ["table", "ndjson"] {
        assert_eq!(
            startup_error_format(std::slice::from_ref(&joined), Some(env), false),
            OutputFormat::Json
        );
    }
}

#[tokio::test]
async fn startup_errors_match_published_schema() {
    let schema = schema_from_command("error").await;
    let usage = Cli::try_parse_from(["bzr", "--unknown"])
        .err()
        .expect("invalid CLI");
    for format in [OutputFormat::Json, OutputFormat::Ndjson] {
        let text = format_error(&usage, "usage", 2, serde_json::Map::new(), format);
        let value: serde_json::Value = serde_json::from_str(&text).expect("JSON usage envelope");
        assert_error_matches_schema(&schema, &value);
        assert_eq!(value["error"]["type"], "usage");
        assert_eq!(value["error"]["exit_code"], 2);
        let mut sink = Vec::new();
        let error = BzrError::input("invalid format".into());
        handle_format_error(&error, format, &mut sink);
        let value: serde_json::Value = serde_json::from_slice(&sink).expect("JSON input envelope");
        assert_error_matches_schema(&schema, &value);
        assert_eq!(value["error"]["type"], "input");
        assert_eq!(value["error"]["exit_code"], 7);
        assert_eq!(
            value.get("schema_version").is_some(),
            format == OutputFormat::Json
        );
    }
}

#[test]
fn recovery_startup_errors_have_false_guidance_in_both_formats() {
    for format in [OutputFormat::Json, OutputFormat::Ndjson] {
        let output = format_error(&"invalid usage", "usage", 2, serde_json::Map::new(), format);
        let value: serde_json::Value = serde_json::from_str(&output).expect("formatted JSON");
        assert_eq!(value["error"]["transient"], false);
        assert_eq!(value["error"]["retryable"], false);
    }
}

#[test]
fn recovery_startup_defaults_do_not_overwrite_proven_replay_in_either_format() {
    for format in [OutputFormat::Json, OutputFormat::Ndjson] {
        let detail = serde_json::json!({"transient": true, "retryable": true})
            .as_object()
            .expect("detail object")
            .clone();
        let output = format_error(&"temporary", "http", 5, detail, format);
        let value: serde_json::Value = serde_json::from_str(&output).expect("formatted JSON");
        assert_eq!(value["error"]["transient"], true);
        assert_eq!(value["error"]["retryable"], true);
    }
}
