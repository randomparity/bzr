use super::rejected;

#[test]
fn unfamiliar_key_at_indirect_producer_is_rejected() {
    assert!(rejected(
        "fn request() { let query = vec![(\"login\", value)]; http.query(query); }",
        "fn request() { let query = vec![(\"opaque_value\", value)]; http.query(query); }",
    ));
}

#[test]
fn serde_password_rename_is_rejected() {
    assert!(rejected(
        "#[derive(Serialize)] struct CreateUserParams { password: Option<String> }",
        "#[derive(Serialize)] struct CreateUserParams { #[serde(rename=\"opaque\")] password: Option<String> }",
    ));
}

#[test]
fn raw_rest_diagnostic_is_rejected() {
    assert!(rejected(
        "fn rest() {}",
        "fn rest() { tracing::debug!(body = body, \"reply\"); }"
    ));
}

#[test]
fn raw_xmlrpc_diagnostic_is_rejected() {
    assert!(rejected(
        "fn rpc() {}",
        "fn rpc() { tracing::trace!(\"{body}\"); }"
    ));
}

#[test]
fn safe_formatter_addition_passes() {
    assert!(!rejected("fn request() {}", "fn request() { tracing::debug!(body = crate::http::diagnostic_text(body).as_str(), \"reply\"); }"));
}

#[test]
fn formatting_and_comments_pass() {
    assert!(!rejected(
        "fn request(){http.query(&[(\"login\",value)]);}",
        "// harmless\nfn request() {\n http.query( &[(\"login\", value)] );\n}"
    ));
}

#[test]
fn dynamic_request_key_is_rejected() {
    assert!(rejected(
        "fn request() { http.query(&[(known_key, value)]); }",
        "fn request() { http.query(&[(unknown_key, value)]); }"
    ));
}

#[test]
fn copied_exception_needs_classification_at_new_site() {
    assert!(rejected(
        "fn first() { tracing::debug!(\"{raw}\"); }",
        "fn first() { tracing::debug!(\"{raw}\"); } fn second() { tracing::debug!(\"{raw}\"); }"
    ));
}

#[test]
fn routine_path_changes_do_not_need_exceptions() {
    assert!(!rejected(
        "fn request() { let path = format!(\"{base}/old\"); }",
        "fn request() { let path = format!(\"{base}/new\"); }"
    ));
}

#[test]
fn indirect_push_key_is_rejected() {
    assert!(rejected(
        "fn request(){ query.push((\"known\".into(), value)); }",
        "fn request(){ query.push((\"opaque_value\".into(), value)); }"
    ));
}

#[test]
fn safe_positional_formatting_is_routine() {
    assert!(!rejected(
        "fn request() {}",
        "fn request(){tracing::debug!(\"{}\", crate::http::diagnostic_text(raw));}"
    ));
}

#[test]
fn serde_container_and_new_fields_need_classification() {
    let before = "#[derive(Serialize)] struct CreateUserParams{password:Option<String>}";
    for after in [
        "#[derive(Serialize)] #[serde(rename_all=\"UPPERCASE\")] struct CreateUserParams{password:Option<String>}",
        "#[derive(Serialize)] struct CreateUserParams{password:Option<String>,opaque_value:Option<String>}",
    ] { assert!(rejected(before, after)); }
}

#[test]
fn http_status_display_boundary_is_preserved() {
    assert!(rejected("enum Error { #[error(\"{}\",crate::http::diagnostic_text(.body))] HttpStatus{body:String}}", "enum Error { #[error(\"{body}\")] HttpStatus{body:String}}"));
}

#[test]
fn key_location_identifies_original_vec_producer() {
    let facts = super::collect(
        "fixture.rs",
        "fn request(){\n let query=vec![\n (\"opaque_value\", value)];\n http.query(query);\n}",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let key = facts
        .iter()
        .find(|fact| fact.kind == "key")
        .unwrap_or_else(|| panic!("no producer key"));
    assert_eq!(key.line, 3);
    assert!(key.tokens.contains("opaque_value"));
}

#[test]
fn parse_errors_name_location_and_remedy() {
    let error = super::collect("fixture.rs", "fn broken( {")
        .err()
        .unwrap_or_default();
    assert!(error.contains("fixture.rs:1:"));
    assert!(error.contains("repair source"));
}

#[test]
fn nested_new_module_and_duplicate_occurrences_need_classification() {
    let before = "fn request(){tracing::debug!(\"{raw}\");}";
    assert!(rejected(
        before,
        "mod nested{fn request(){tracing::debug!(\"{raw}\");}}"
    ));
    assert!(rejected(
        before,
        "fn request(){tracing::debug!(\"{raw}\");tracing::debug!(\"{raw}\");}"
    ));
}

#[test]
fn unfamiliar_header_map_and_json_keys_need_classification() {
    for source in [
        "fn request(){http.header(\"opaque_value\",value);}",
        "fn request(){params.insert(\"opaque_value\".into(),value);}",
        "fn request(){let body=json!({\"opaque_value\":value});}",
    ] {
        assert!(rejected("fn request(){}", source));
    }
}

#[test]
fn mapped_tuple_key_needs_classification() {
    assert!(rejected(
        "fn request(){let q=ids.map(|id|(\"ids\",id)).collect();http.query(&q);}",
        "fn request(){let q=ids.map(|id|(\"opaque_value\",id)).collect();http.query(&q);}"
    ));
}

struct Fixture(std::path::PathBuf);

impl Fixture {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "http-diagnostic-fixture-{}-{id}",
            std::process::id()
        ));
        std::fs::create_dir(&root).unwrap_or_else(|error| panic!("{error}"));
        let fixture = Self(root);
        for path in [
            "src/client",
            "src/xmlrpc",
            "src/types",
            "tools/http-diagnostics",
        ] {
            std::fs::create_dir_all(fixture.0.join(path)).unwrap_or_else(|error| panic!("{error}"));
        }
        for path in [
            "src/bugzilla_auth.rs",
            "src/http.rs",
            "src/server_url.rs",
            "src/types/user.rs",
            "src/error.rs",
        ] {
            fixture.write(path, "");
        }
        fixture.write("tools/http-diagnostics/policy.tsv", "");
        fixture
    }

    fn write(&self, path: &str, text: &str) {
        std::fs::write(self.0.join(path), text).unwrap_or_else(|error| panic!("{error}"));
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap_or_else(|error| panic!("fixture cleanup: {error}"));
    }
}

#[test]
fn live_check_enforces_recursive_location_and_classification() {
    let fixture = Fixture::new();
    std::fs::create_dir(fixture.0.join("src/client/nested"))
        .unwrap_or_else(|error| panic!("{error}"));
    let path = "src/client/nested/request.rs";
    fixture.write(
        path,
        "fn request(){\n http.query(&[(\"opaque_value\", value)]);\n}",
    );
    let error = super::run(&fixture.0, false).err().unwrap_or_default();
    assert!(error.contains("src/client/nested/request.rs:2: unclassified key"));
    assert!(error.contains("shared credential constants/safe formatters"));
    let facts = super::collect(
        path,
        "fn request(){\n http.query(&[(\"opaque_value\", value)]);\n}",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let mut policy = "# fixture
# reviewed synthetic facts
"
    .to_string();
    for fact in &facts {
        policy.push_str("1\t");
        policy.push_str(&fact.key(path));
        policy.push_str("\tpublic: synthetic fixture key\n");
    }
    fixture.write("tools/http-diagnostics/policy.tsv", &policy);
    assert!(super::run(&fixture.0, false).is_ok());
    fixture.write(path, "fn request(){}\n");
    let stale = super::run(&fixture.0, false).err().unwrap_or_default();
    assert!(
        stale.contains("tools/http-diagnostics/policy.tsv:4: stale key classification"),
        "{stale}"
    );
    assert!(
        stale.contains("tools/http-diagnostics/policy.tsv:3: stale key-source classification"),
        "{stale}"
    );
}

#[test]
fn parser_and_inventory_errors_fail_closed() {
    let fixture = Fixture::new();
    for policy in [
        "invalid",
        "0\tkey\tfile\tsite\ttokens\tpublic: empty count",
        "1\tkey\tfile\tsite\ttokens\tREVIEW REQUIRED",
        "bad\tkey\tfile\tsite\ttokens\tpublic: bad count",
        "1\tkey\tfile\tsite\ttokens\tpublic: duplicate\n1\tkey\tfile\tsite\ttokens\tpublic: duplicate",
    ] {
        fixture.write("tools/http-diagnostics/policy.tsv", policy);
        assert!(super::run(&fixture.0, false).is_err());
    }
    fixture.write("tools/http-diagnostics/policy.tsv", "");
    fixture.write("src/http.rs", "broken rust {");
    assert!(super::run(&fixture.0, false)
        .err()
        .unwrap_or_default()
        .contains("cannot parse Rust"));
}

#[test]
fn fixture_tests_are_excluded_and_missing_sources_are_errors() {
    let fixture = Fixture::new();
    fixture.write("src/client/request_tests.rs", "not Rust");
    fixture.write("src/client/test_helpers.rs", "not Rust");
    assert!(super::run(&fixture.0, false).is_ok());
    std::fs::remove_file(fixture.0.join("src/http.rs")).unwrap_or_else(|error| panic!("{error}"));
    assert!(super::run(&fixture.0, false)
        .err()
        .unwrap_or_default()
        .contains("restore covered source"));
    std::fs::remove_dir(fixture.0.join("src/xmlrpc")).unwrap_or_else(|error| panic!("{error}"));
    assert!(super::run(&fixture.0, false)
        .err()
        .unwrap_or_default()
        .contains("restore covered directory"));
}

#[test]
fn canonical_guard_is_wired_to_local_lint_and_ci() {
    let makefile = include_str!("../../../Makefile");
    let lint = makefile
        .lines()
        .find(|line| line.starts_with("lint:"))
        .unwrap_or_default();
    assert!(lint
        .split_whitespace()
        .any(|word| word == "check-server-urls"));
    assert!(
        include_str!("../../../.github/workflows/ci.yml").contains("- run: make check-server-urls")
    );
}

#[test]
fn every_query_source_including_opaque_and_mixed_arrays_needs_review() {
    for source in [
        "fn request(pair:(&str,&str)){http.query(&[pair]);}",
        "fn request(pair:(&str,&str)){http.get_json_query(\"path\",&[pair]);}",
        "fn request(pair:(&str,&str)){http.query(&[(\"known\",value),pair]);}",
    ] {
        assert!(rejected("fn request(){}", source));
    }
}

#[test]
fn safe_nested_error_formatting_is_routine_but_raw_inputs_are_not() {
    for variant in ["Deserialize", "XmlRpc"] {
        let safe = format!("fn request(){{BzrError::{variant}(format!(\"reply: {{}}\",crate::http::diagnostic_text(body)));}}");
        assert!(!rejected("fn request(){}", &safe));
        for unsafe_argument in ["format!(\"reply: {}\",body)", "format!(\"{body}\")"] {
            let source = format!("fn request(){{BzrError::{variant}({unsafe_argument});}}");
            assert!(rejected("fn request(){}", &source));
        }
    }
}

#[test]
fn policy_paths_use_portable_component_separators() {
    let path = std::path::Path::new("src")
        .join("client")
        .join("nested")
        .join("request.rs");
    assert_eq!(super::policy_path(&path), "src/client/nested/request.rs");
}

#[test]
fn query_source_rule_is_independent_of_argument_form() {
    for argument in [
        "&[]",
        "&[(\"key\",value)]",
        "&[pair]",
        "query",
        "vec![pair]",
        "make_pairs()",
    ] {
        for method in ["query", "get_json_query"] {
            let arguments = if method == "query" {
                argument.to_string()
            } else {
                format!("\"path\",{argument}")
            };
            let source = format!("fn request(){{http.{method}({arguments});}}");
            let facts =
                super::collect("fixture.rs", &source).unwrap_or_else(|error| panic!("{error}"));
            assert_eq!(
                facts
                    .iter()
                    .filter(|fact| fact.kind == "key-source")
                    .count(),
                1
            );
        }
    }
}

#[test]
fn crlf_source_has_identical_facts_and_preserves_escaped_text() {
    let continued = r#"fn request() {
    tracing::debug!("continued \
        {raw}");
}
"#;
    let escaped = r#"fn request() {
    tracing::debug!("escaped \r\n {raw}");
}
"#;
    for source in [continued, escaped] {
        let crlf = source.replace('\n', "\r\n");
        assert!(crlf.contains("\r\n"));
        assert!(!rejected(source, &crlf));
        let lf_facts =
            super::collect("fixture.rs", source).unwrap_or_else(|error| panic!("{error}"));
        let crlf_facts =
            super::collect("fixture.rs", &crlf).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(
            lf_facts.iter().map(|fact| fact.line).collect::<Vec<_>>(),
            crlf_facts.iter().map(|fact| fact.line).collect::<Vec<_>>()
        );
    }
    let facts = super::collect("fixture.rs", escaped).unwrap_or_else(|error| panic!("{error}"));
    assert!(facts.iter().any(|fact| fact.tokens.contains(r"\\r\\n")));
}

#[test]
fn server_url_diagnostics_require_reviewed_classification() {
    let fixture = Fixture::new();
    let path = "src/server_url.rs";
    let source = "fn endpoint(){\n tracing::warn!(\"{synthetic_value}\");\n}\n";
    fixture.write(path, source);
    let error = super::run(&fixture.0, false).err().unwrap_or_default();
    assert!(
        error.contains("src/server_url.rs:2: unclassified diagnostic"),
        "{error}"
    );
    let facts = super::collect(path, source).unwrap_or_else(|error| panic!("{error}"));
    let mut policy = "# reviewed synthetic fixture\n".to_owned();
    for fact in facts {
        policy.push_str("1\t");
        policy.push_str(&fact.key(path));
        policy.push_str("\tintentional output: synthetic fixture\n");
    }
    fixture.write("tools/http-diagnostics/policy.tsv", &policy);
    assert!(super::run(&fixture.0, false).is_ok());
}

#[test]
fn rust_url_check_reports_earlier_duplicate_and_stale_type_owner() {
    let fixture = Fixture::new();
    let file = "src/client/request.rs";
    fixture.write(
        file,
        "impl First { fn f() {\nUrl::parse(base);\nUrl::parse(base);\n} }",
    );
    let policy =
        "1\turl\tsrc/client/request.rs\timpl[First]::f\tUrl :: parse (base)\treviewed fixture\n";
    fixture.write("tools/http-diagnostics/server-urls.tsv", policy);
    let error = super::server_urls::run(&fixture.0, false)
        .err()
        .unwrap_or_default();
    for expected in [
        "src/client/request.rs:2",
        "src/client/request.rs:3",
        "observed 2, approved 1",
    ] {
        assert!(error.contains(expected), "{error}");
    }
    fixture.write(file, "impl First { fn f() { Url::parse(base); } }");
    assert!(super::server_urls::run(&fixture.0, false).is_ok());
    fixture.write(file, "impl Second { fn f() { Url::parse(base); } }");
    let error = super::server_urls::run(&fixture.0, false)
        .err()
        .unwrap_or_default();
    for expected in [
        "impl[Second]::f",
        "server-urls.tsv:1: stale",
        "use crate::server_url",
    ] {
        assert!(error.contains(expected), "{error}");
    }
}
