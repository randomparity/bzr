use super::*;
fn facts(source: &str) -> Vec<Fact> {
    collect("src/fixture.rs", source).unwrap_or_else(|error| panic!("{error}"))
}
#[test]
fn independent_mechanics_and_aliases_are_candidates() {
    for source in [
        "fn f(b: &str) { Url::parse(b); }",
        "use percent_encoding::utf8_percent_encode as encode; fn f() { encode(value, ALL); }",
        "use url::Url as Other; fn f(b: &str) { Other::parse(b); }",
        "fn f(b: &str) { Other::parse(b); } use url::Url as Other;",
        "type Other = url::Url; fn f(b: &str) { Other::parse(b); }",
        "fn f() { base.host_str(); base.origin(); base.join(path); }",
        "fn f() { base.trim_end_matches('/'); }",
        "fn f() { format!(\"{}/\", base.trim_end_matches('/')); }",
        "fn f() { base.path(); base.query(); base.fragment(); }",
        "fn f() { endpoint(base, \"xmlrpc.cgi\"); }",
        "fn f() { format!(\"{base}/rest/bug\"); }",
        "fn endpoint(base: &str) -> String { std::fmt::format(format_args!(\"{base}/rest/bug\")) }",
    ] {
        assert!(!facts(source).is_empty(), "{source}");
    }
}
#[test]
fn shared_calls_and_test_only_items_are_not_candidates() {
    assert!(facts("fn f() { crate::server_url::hostname(base); }").is_empty());
    assert!(facts("// Url::parse(base)\nfn f() {}").is_empty());
    assert!(facts("#[cfg(test)] fn f() { Url::parse(base); }").is_empty());
    assert!(!facts("#[cfg(not(test))] fn f() { Url::parse(base); }").is_empty());
}
#[test]
fn reviewed_count_is_exact_and_policy_errors_fail() {
    let source = "fn f() { Url::parse(base); }";
    let actual = super::super::counts("src/fixture.rs", &facts(source));
    let key = actual
        .keys()
        .next()
        .unwrap_or_else(|| panic!("missing candidate"));
    let policy = format!("1\t{key}\tspecialized fixture parser");
    let approved = super::super::parse_policy(&policy).unwrap_or_else(|e| panic!("{e}"));
    let locations = actual.keys().map(|key| (key.clone(), vec![1])).collect();
    let check = |actual: &BTreeMap<String, usize>| {
        super::super::check_classifications_for(
            actual,
            &locations,
            &approved,
            "fixture.tsv",
            "use shared owner",
        )
    };
    assert!(check(&actual).is_ok());
    assert!(check(&BTreeMap::new()).is_err());
    let mut duplicate = actual.clone();
    duplicate.insert(key.clone(), 2);
    assert!(check(&duplicate).is_err());
    for text in [
        "0\tx",
        "nonsense",
        &format!("{policy}\n{policy}"),
        &format!("1\t{key}\t   "),
        &format!("1\t{key}\t REVIEW REQUIRED "),
    ] {
        let error = parse_policy(text, "fixture-url.tsv")
            .err()
            .unwrap_or_else(|| panic!("invalid policy accepted"));
        assert!(error.contains("fixture-url.tsv:"));
    }
    assert!(collect("src/bad.rs", "fn {").is_err());
}

#[test]
fn ambiguous_operations_need_url_signals() {
    for source in [
        "fn f() { base.join(path); }",
        "fn f() { base.path(); }",
        "fn f(value: &url::Url) { value.join(path); }",
        "use url::Url as Other; fn f(value: &Other) { value.path(); }",
        "fn f() { let value = Url::parse(text)?; value.join(path); }",
        "fn f() { format!(\"{}/\", base.trim_end_matches('/')); }",
        "fn f() { vec![base.join(path); 2]; }",
    ] {
        assert!(!facts(source).is_empty(), "{source}");
    }
    for source in [
        "fn f() { destination.join(skill); }",
        "fn f() { bug.keywords.join(\", \"); }",
        "fn f() { entry.path(); }",
        "fn f() { vec![0; 8]; }",
        "fn f() { entry.set_password(secret); }",
        "fn f() { request.query(&pairs); }",
        "fn f() { tracing::info!(\"falling back to rest/valid_login\"); }",
        "fn f() { format!(\"request rest/valid_login failed\"); }",
    ] {
        assert!(facts(source).is_empty(), "{source}");
    }
}

#[test]
fn url_query_reads_and_nested_label_operations_remain_visible() {
    assert!(!facts("fn f() { base.query(); }").is_empty());
    assert!(!facts("fn f() { read_body_bounded(response, Url::parse(base)); }").is_empty());
    assert!(facts("fn f() { read_body_bounded(response, \"rest/valid_login\"); }").is_empty());
}

#[test]
fn test_only_impls_are_not_production_url_consumers() {
    assert!(facts("#[cfg(test)] impl Client { fn helper() { Url::parse(base); } }").is_empty());
    assert!(
        !facts("#[cfg(not(test))] impl Client { fn helper() { Url::parse(base); } }").is_empty()
    );
}

#[test]
fn agreed_endpoint_vocabulary_remains_visible() {
    let mut failures = Vec::new();
    for endpoint in [
        "rest/bug",
        "/rest",
        "xmlrpc.cgi",
        "show_bug.cgi",
        "buglist.cgi",
    ] {
        for expression in [
            format!("\"{endpoint}\""),
            format!("format!(\"{{base}}/{endpoint}\")"),
            format!("format_args!(\"{{base}}/{endpoint}\")"),
        ] {
            if facts(&format!("fn f() {{ {expression}; }}")).is_empty() {
                failures.push(expression);
            }
        }
        let source = format!("fn f() {{ format!(\"failed {endpoint} request\"); }}");
        assert!(facts(&source).is_empty(), "{source}");
    }
    assert!(failures.is_empty(), "missing endpoint forms: {failures:?}");
}

#[test]
fn agreed_local_and_parameter_bindings_classify_url_joins() {
    let mut failures = Vec::new();
    for receiver in ["target", "base", "url", "base_url"] {
        for (ty, expected) in [
            ("url::Url", true),
            ("&url::Url", true),
            ("Other", true),
            ("&Other", true),
            ("Renamed", true),
            ("Path", false),
            ("&std::path::Path", false),
            ("PathBuf", false),
            ("&std::path::PathBuf", false),
        ] {
            let source = format!(
                "use std::path::{{Path, PathBuf}}; type Other = url::Url; use url::Url as Renamed; \
                fn f({receiver}: {ty}) {{ {receiver}.join(\"next\"); }}"
            );
            let found = !facts(&source).is_empty();
            if found != expected {
                failures.push(format!("parameter {receiver}: {ty} expected {expected}"));
            }
        }
    }
    for (binding, receiver, expected) in [
        ("let target: url::Url = text.parse()?", "target", true),
        ("let target: Other = text.parse()?", "target", true),
        ("let target: Renamed = text.parse()?", "target", true),
        ("let mut target: Other = text.parse()?", "target", true),
        ("let target: &Other = borrowed", "target", true),
        ("let target: Other; target = text.parse()?", "target", true),
        ("let target = url::Url::parse(text)?", "target", true),
        ("let target: PathBuf = text.into()", "target", false),
        ("let base: PathBuf = text.into()", "base", false),
        ("let base: &Path = borrowed", "base", false),
    ] {
        let source = format!(
            "use std::path::{{Path, PathBuf}}; type Other = url::Url; use url::Url as Renamed; \
            fn f() {{ {binding}; {receiver}.join(\"next\"); }}"
        );
        let expression = format!("{receiver} . join");
        let found = facts(&source)
            .iter()
            .any(|fact| fact.tokens.starts_with(&expression));
        if found != expected {
            failures.push(format!("{binding} expected {expected}"));
        }
    }
    assert!(failures.is_empty(), "binding mismatches: {failures:?}");
}

#[test]
fn explicit_bindings_do_not_leak_across_blocks_or_other_receivers() {
    for source in [
        r#"fn f(base: &url::Url) {
            { let base: std::path::PathBuf = text.into(); base.join("file"); }
            base.join("url");
        }"#,
        r#"impl Client { fn f(&self, base: std::path::PathBuf) {
            base.join("file"); self.base.join("url");
        }}"#,
        r#"fn f(base: std::path::PathBuf) {
            base.join("file"); let base: url::Url = text.parse()?; base.join("url");
        }"#,
        r#"fn f(base: &url::Url) { base.join("url"); }
            fn g(base: std::path::PathBuf) { base.join("file"); }"#,
        r#"fn f(base: std::path::PathBuf) {
            (&base).join("file"); let target: url::Url = text.parse()?; target.join("url");
        }"#,
    ] {
        let found = facts(source);
        assert_eq!(found.len(), 1, "{source}: {found:?}");
        assert!(found[0].tokens.contains("url"), "{source}");
    }
}

#[test]
fn agreed_method_and_macro_vocabulary_is_classified() {
    for (method, arguments) in [
        ("host_str", ""),
        ("scheme", ""),
        ("origin", ""),
        ("fragment", ""),
        ("set_path", "value"),
        ("set_query", "value"),
        ("set_fragment", "value"),
        ("query_pairs", ""),
        ("query_pairs_mut", ""),
        ("port", ""),
        ("port_or_known_default", ""),
        ("query", ""),
        ("join", "value"),
        ("path", ""),
        ("username", ""),
        ("password", ""),
        ("set_username", "value"),
        ("set_password", "value"),
    ] {
        let source = format!("fn f(target: &url::Url) {{ target.{method}({arguments}); }}");
        assert_eq!(facts(&source).len(), 1, "{source}");
    }
    for method in ["trim_end_matches", "trim_start_matches", "trim_matches"] {
        let source = format!("fn f() {{ base.{method}('/'); }}");
        assert_eq!(facts(&source).len(), 1, "{source}");
    }
    for name in ["utf8_percent_encode", "percent_decode_str"] {
        let source = format!("use percent_encoding::{name} as encode; fn f() {{ encode(value); }}");
        assert_eq!(facts(&source).len(), 1, "{source}");
    }
    for expression in [
        r#"format!("{base}/rest/bug")"#,
        r#"format_args!("{base}/rest/bug")"#,
        r#"write!(sink, "{base}/rest/bug")"#,
        r#"writeln!(sink, "{base}/rest/bug")"#,
        "vec![base.join(path)]",
        "vec![base.join(path); 2]",
    ] {
        let source = format!("fn f() {{ {expression}; }}");
        assert_eq!(facts(&source).len(), 1, "{source}");
    }
}

#[test]
fn shadowing_initializers_use_the_previous_binding() {
    let mut mismatches = Vec::new();
    for (source, expected) in [
        (
            r#"fn next(target: &url::Url) {
            let target: std::path::PathBuf = target.join("next")?.path().into();
            target.join("file");
        }"#,
            2,
        ),
        (
            r#"fn next(target: std::path::PathBuf) {
            let target: url::Url = read_base(target.join("file"))?;
            target.join("next");
        }"#,
            1,
        ),
        (
            r#"fn next(target: &url::Url) {
            let target = std::path::PathBuf::from(target.join("next")?.path());
            target.join("file");
        }"#,
            2,
        ),
        (
            r#"fn next(target: std::path::PathBuf) {
            let target = url::Url::parse(&target.join("file").to_string_lossy())?;
            target.join("next");
        }"#,
            2,
        ),
    ] {
        let found = facts(source);
        if found.len() != expected
            || found.iter().any(|fact| {
                fact.tokens.starts_with("target . join") && fact.tokens.contains("file")
            })
        {
            mismatches.push(format!("{source}: expected {expected}, found {found:?}"));
        }
    }
    assert!(
        mismatches.is_empty(),
        "initializer mismatches: {mismatches:?}"
    );
}

#[test]
fn identical_methods_on_distinct_types_require_distinct_approvals() {
    let left = facts("impl First { fn endpoint() { Url::parse(base); } }");
    let right = facts("impl Second { fn endpoint() { Url::parse(base); } }");
    assert_eq!(left.len(), 1);
    assert_eq!(right.len(), 1);
    assert_eq!(left[0].tokens, right[0].tokens);
    assert_ne!(
        left[0].key("src/fixture.rs"),
        right[0].key("src/fixture.rs")
    );
    assert_eq!(left[0].site, "impl[First]::endpoint");
    assert_eq!(right[0].site, "impl[Second]::endpoint");
}

#[test]
fn test_only_aliases_do_not_classify_production_receivers() {
    for excluded in [
        "#[cfg(test)] mod test { use url::Url as Other; }",
        "#[cfg(test)] fn helper() { use url::Url as Other; }",
        "#[cfg(test)] impl Client { fn helper() { use url::Url as Other; } }",
        "impl Client { #[cfg(test)] fn helper() { use url::Url as Other; } }",
    ] {
        assert!(facts(&format!(
            "{excluded} fn production() {{ Other::parse(text); }}"
        ))
        .is_empty());
    }
}

#[test]
fn moved_approval_is_stale_and_duplicate_diagnostics_name_each_line() {
    let file = "src/fixture.rs";
    let before = facts("impl First { fn f() { Url::parse(base); } }");
    let after = facts("impl Second { fn f() {\nUrl::parse(base);\nUrl::parse(base);\n} }");
    let approved = parse_policy(
        &format!("1\t{}\treviewed fixture", before[0].key(file)),
        "urls.tsv",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let actual = super::super::counts(file, &after);
    let locations = [(after[0].key(file), vec![2, 3])].into_iter().collect();
    let error = super::super::check_classifications_for(
        &actual,
        &locations,
        &approved,
        "urls.tsv",
        "use shared URL owner",
    )
    .err()
    .unwrap_or_default();
    for expected in [
        "src/fixture.rs:2",
        "src/fixture.rs:3",
        "urls.tsv:1: stale",
        "observed 2, approved 0",
        "use shared URL owner",
    ] {
        assert!(error.contains(expected), "{error}");
    }
    let approved = parse_policy(
        &format!("1\t{}\treviewed fixture", after[0].key(file)),
        "urls.tsv",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let error = super::super::check_classifications_for(
        &actual,
        &locations,
        &approved,
        "urls.tsv",
        "use shared URL owner",
    )
    .err()
    .unwrap_or_default();
    assert!(error.contains("observed 2, approved 1"), "{error}");
    assert!(
        error.contains("src/fixture.rs:2, src/fixture.rs:3"),
        "{error}"
    );
}

#[test]
fn implemented_trait_is_part_of_method_identity() {
    let first = facts("impl One for Client { fn f() { Url::parse(base); } }");
    let second = facts("impl Two for Client { fn f() { Url::parse(base); } }");
    assert_eq!(first[0].site, "impl[One for Client]::f");
    assert_eq!(second[0].site, "impl[Two for Client]::f");
    assert_ne!(first[0].key("src/f.rs"), second[0].key("src/f.rs"));
}

#[test]
fn url_rationale_validation_preserves_http_approval_semantics() {
    for rationale in ["   ", " REVIEW REQUIRED "] {
        let row = format!("1\turl\tsrc/f.rs\tf\texpression\t{rationale}");
        assert!(super::super::parse_policy(&row).is_ok());
        assert!(parse_policy(&row, "urls.tsv").is_err());
    }
}

#[test]
fn reviewed_qualified_url_types_are_calls() {
    for source in [
        "fn f() { <url::Url>::parse(text); }",
        "use url::Url as Other; fn f() { <Other>::parse(text); }",
    ] {
        assert_eq!(facts(source).len(), 1, "{source}");
    }
    assert!(facts("fn f() { <Other>::parse(text); }").is_empty());
}

#[test]
fn reviewed_constructor_evidence_ignores_argument_words() {
    for segment in ["Path", "PathBuf"] {
        let source = format!(
            "fn f() {{ let target = url::Url::parse(\"https://example.org/{segment}\")?; target.join(\"next\"); }}"
        );
        let found = facts(&source);
        assert_eq!(found.len(), 2, "{source}: {found:?}");
        assert!(found
            .iter()
            .any(|fact| fact.tokens.starts_with("target . join")));
    }
}

#[test]
fn reviewed_filesystem_constructor_shadows_url_names() {
    for receiver in ["target", "base", "url", "base_url"] {
        let source = format!(
            "fn f({receiver}: &url::Url) {{ let {receiver} = std::path::PathBuf::from({receiver}.join(\"next\")?.path()); {receiver}.join(\"file\"); }}"
        );
        let found = facts(&source);
        assert_eq!(found.len(), 2, "{source}: {found:?}");
        assert!(!found.iter().any(|fact| fact.tokens.contains("file")));
    }
}

#[test]
fn direct_borrow_retains_known_filesystem_evidence() {
    assert!(
        facts("fn f(base: std::path::PathBuf) { let base = &base; base.join(\"file\"); }")
            .is_empty()
    );
}

#[test]
fn bound_receiver_evidence_survives_wrappers_and_shadowing() {
    let mut failures = Vec::new();
    for name in ["target", "base", "url", "base_url"] {
        for (ty, expected) in [("std::path::PathBuf", 0), ("&url::Url", 1)] {
            for wrapper in [
                name.to_owned(),
                format!("({name})"),
                format!("&{name}"),
                format!("(&({name}))"),
            ] {
                let source = format!(
                    "fn f({name}: {ty}) {{ let {name} = {wrapper}; {name}.join(\"next\"); }}"
                );
                let found = facts(&source);
                if found.len() != expected {
                    failures.push(format!("{source}: {found:?}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
