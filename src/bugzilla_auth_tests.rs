#![expect(clippy::unwrap_used)]

use super::*;
use crate::types::AuthMethod;
use proptest::strategy::Strategy;

#[test]
fn dispatch_guard_clears_stale_credential_before_command_work() {
    let _isolation = active_api_key_test_guard(Some("fixture-stale-key"));
    let guard = DispatchRedactionGuard::new();
    assert_eq!(redact_api_key("fixture-stale-key"), "fixture-stale-key");
    drop(guard);
}

#[test]
fn apply_auth_to_request_adds_header_auth() {
    let client = reqwest::Client::new();
    let header = reqwest::header::HeaderValue::from_static("secret-key");
    let request = apply_auth_to_request(
        client.get("https://bugzilla.example/rest/bug/1"),
        Some(&header),
        None,
    )
    .build()
    .unwrap();

    assert_eq!(request.headers().get(AUTH_HEADER_NAME).unwrap(), &header);
    assert_eq!(request.url().query(), None);
}

#[test]
fn apply_auth_to_request_adds_query_param_auth() {
    let client = reqwest::Client::new();
    let request = apply_auth_to_request(
        client.get("https://bugzilla.example/rest/bug/1"),
        None,
        Some("secret-key"),
    )
    .build()
    .unwrap();

    assert_eq!(request.url().query(), Some("Bugzilla_api_key=secret-key"));
    assert!(request.headers().get(AUTH_HEADER_NAME).is_none());
}

#[test]
fn apply_token_to_request_uses_the_login_token_parameter() {
    let request = apply_token_to_request(
        reqwest::Client::new().get("https://bugzilla.example/rest/bug/1"),
        "login-token",
    )
    .build()
    .unwrap();
    assert_eq!(request.url().query(), Some("Bugzilla_token=login-token"));
    assert!(request.headers().get(AUTH_HEADER_NAME).is_none());
}

#[test]
fn redact_api_key_redacts_login_token_markers() {
    let redacted = redact_api_key("?Bugzilla_token=token-secret&id=1");
    assert_eq!(redacted, "?Bugzilla_token=[REDACTED]&id=1");
}

#[test]
fn apply_auth_to_request_without_auth_leaves_request_unchanged() {
    let client = reqwest::Client::new();
    let request = apply_auth_to_request(
        client.get("https://bugzilla.example/rest/bug/1"),
        None,
        None,
    )
    .build()
    .unwrap();

    assert_eq!(
        request.url().as_str(),
        "https://bugzilla.example/rest/bug/1"
    );
    assert!(request.headers().get(AUTH_HEADER_NAME).is_none());
}

#[test]
fn apply_auth_header_method_adds_header() {
    let client = reqwest::Client::new();
    let request = apply_auth(
        client.get("https://bugzilla.example/rest/bug/1"),
        "https://bugzilla.example",
        "header-key",
        AuthMethod::Header,
    )
    .unwrap()
    .build()
    .unwrap();

    assert_eq!(
        request.headers().get(AUTH_HEADER_NAME).unwrap(),
        "header-key"
    );
}

#[test]
fn apply_auth_query_param_method_adds_query() {
    let client = reqwest::Client::new();
    let request = apply_auth(
        client.get("https://bugzilla.example/rest/bug/1"),
        "https://bugzilla.example",
        "query-key",
        AuthMethod::QueryParam,
    )
    .unwrap()
    .build()
    .unwrap();

    assert_eq!(request.url().query(), Some("Bugzilla_api_key=query-key"));
}

#[test]
fn apply_auth_header_method_rejects_invalid_value() {
    let client = reqwest::Client::new();
    let err = apply_auth(
        client.get("https://bugzilla.example/rest/bug/1"),
        "https://bugzilla.example",
        "bad\nkey",
        AuthMethod::Header,
    )
    .unwrap_err();

    assert!(err.to_string().contains("invalid header characters"));
}

#[test]
fn red_hat_host_selection_is_exact() {
    assert!(uses_red_hat_bearer_auth(
        "https://bugzilla.redhat.com:8443/rest"
    ));
    assert!(uses_red_hat_bearer_auth("https://BUGZILLA.REDHAT.COM"));
    assert!(!uses_red_hat_bearer_auth(
        "https://bugzilla.redhat.com.example"
    ));
    assert!(!uses_red_hat_bearer_auth(
        "https://example.test/bugzilla.redhat.com"
    ));
}

#[test]
fn apply_auth_uses_bearer_for_red_hat_host() {
    let request = apply_auth(
        reqwest::Client::new().get("https://bugzilla.redhat.com/rest/version"),
        "https://bugzilla.redhat.com",
        "secret-key",
        AuthMethod::QueryParam,
    )
    .unwrap()
    .build()
    .unwrap();

    assert_eq!(
        request
            .headers()
            .get(reqwest::header::AUTHORIZATION)
            .unwrap(),
        "Bearer secret-key"
    );
    assert!(request.headers().get(AUTH_HEADER_NAME).is_none());
    assert!(request.url().query().is_none());
}

#[test]
fn redact_api_key_redacts_simple_query_param() {
    let input = "error sending request for url (http://localhost:8090/rest/extensions?Bugzilla_api_key=SecretKey123)";
    let result = redact_api_key(input);
    assert!(
        !result.contains("SecretKey123"),
        "API key should be redacted: {result}"
    );
    assert!(
        result.contains("Bugzilla_api_key=[REDACTED]"),
        "should contain redacted placeholder: {result}"
    );
    assert!(
        result.contains("rest/extensions"),
        "path should be preserved: {result}"
    );
}

#[test]
fn redact_api_key_preserves_message_without_key() {
    let input = "connection refused";
    assert_eq!(redact_api_key(input), "connection refused");
}

#[test]
fn redact_api_key_handles_marker_at_string_start() {
    let input = "Bugzilla_api_key=secret";
    assert_eq!(redact_api_key(input), "Bugzilla_api_key=[REDACTED]");
}

#[test]
fn redact_api_key_preserves_subsequent_query_params() {
    let input = "error for url (http://host/rest/bug?Bugzilla_api_key=secret&include_fields=id)";
    let result = redact_api_key(input);
    assert!(
        !result.contains("secret"),
        "API key should be redacted: {result}"
    );
    assert!(
        result.contains("&include_fields=id"),
        "other params should be preserved: {result}"
    );
}

// The cases below arrived with #505, which routed `HttpStatus { body }` — a
// complete, untruncated server response — through this helper. The earlier
// callers both guaranteed a single-line, single-URL string: reqwest's error
// chain is one line, and `format_body_preview` collapses whitespace before
// calling. A raw body carries neither guarantee.

#[test]
fn redact_api_key_redacts_every_occurrence() {
    // A proxy or CGI::Carp 5xx page echoes the request URI more than once —
    // in the <title> and again in the prose.
    let input = "<title>500 /rest/bug?Bugzilla_api_key=SECRET1</title>\
                 The URL /rest/bug?Bugzilla_api_key=SECRET2 failed";
    let result = redact_api_key(input);
    assert!(!result.contains("SECRET1"), "first key leaked: {result}");
    assert!(!result.contains("SECRET2"), "second key leaked: {result}");
    assert_eq!(
        result.matches("Bugzilla_api_key=[REDACTED]").count(),
        2,
        "{result}"
    );
}

/// Every terminator, each proved by exact equality so the text that follows the
/// value is shown to survive. Dropping any one of these from
/// `ends_api_key_value` must redden a case here — otherwise the set drifts to
/// whatever a later reader assumes it is. The space case matters most:
/// `format_body_preview` collapses `\n\r\t` to spaces *before* calling, so
/// space termination is what keeps every body preview from over-consuming.
#[test]
fn redact_api_key_ends_the_value_at_each_terminator() {
    let cases = [
        ("GET ?Bugzilla_api_key=secret HTTP/1.1", "space"),
        ("a\nBugzilla_api_key=secret\nnext line", "newline"),
        ("a\r\nBugzilla_api_key=secret\r\nnext line", "crlf"),
        ("col\tBugzilla_api_key=secret\tnext col", "tab"),
        ("?Bugzilla_api_key=secret&id=1", "ampersand"),
        ("url (?Bugzilla_api_key=secret) failed", "close paren"),
        ("href=\"?Bugzilla_api_key=secret\">link", "double quote"),
        ("href='?Bugzilla_api_key=secret'>link", "single quote"),
        ("<?Bugzilla_api_key=secret<tag>", "less than"),
        ("v=?Bugzilla_api_key=secret>rest", "greater than"),
        ("?Bugzilla_api_key=secret#fragment", "hash"),
    ];
    for (input, terminator) in cases {
        assert_eq!(
            redact_api_key(input),
            input.replace("secret", "[REDACTED]"),
            "value not terminated by {terminator}"
        );
    }
}

#[test]
fn redact_api_key_handles_empty_value_at_end_of_string() {
    assert_eq!(
        redact_api_key("no key supplied: Bugzilla_api_key="),
        "no key supplied: Bugzilla_api_key=[REDACTED]"
    );
}

#[test]
fn redact_api_key_handles_multibyte_text_around_the_marker() {
    // A raw body is arbitrary text; slicing on a non-char boundary would panic.
    let input = "naïve café ?Bugzilla_api_key=secret&é=1 … déjà vu";
    let result = redact_api_key(input);
    assert_eq!(
        result,
        "naïve café ?Bugzilla_api_key=[REDACTED]&é=1 … déjà vu"
    );
}

/// The shapes that matter are the ones where `[REDACTED]` is not followed by a
/// terminator — at end of string, and where the original value was empty — since
/// those are where a second pass could consume the placeholder itself.
#[test]
fn redact_api_key_is_idempotent() {
    for input in [
        "url?Bugzilla_api_key=secret&id=1",
        "Bugzilla_api_key=secret",
        "Bugzilla_api_key=",
        "a\nBugzilla_api_key=k\nb",
        "no marker at all",
    ] {
        let once = redact_api_key(input);
        assert_eq!(redact_api_key(&once), once, "not idempotent for {input:?}");
    }
}

#[test]
fn redact_api_key_masks_every_bare_active_key_occurrence() {
    let _guard = active_api_key_test_guard(Some("configured-secret"));
    assert_eq!(
        redact_api_key("invalid configured-secret; configured-secret rejected"),
        "invalid [REDACTED]; [REDACTED] rejected"
    );
}

#[test]
fn preview_boundary_preserves_short_and_fully_contained_keys() {
    let _guard = active_api_key_test_guard(Some("configured-secret"));
    let short = "denied configured-secret";
    assert_eq!(
        safe_api_key_preview_boundary(short, short.len()),
        short.len()
    );

    let body = format!("configured-secret{}", "x".repeat(600));
    assert_eq!(safe_api_key_preview_boundary(&body, 512), 512);
}

#[test]
fn preview_boundary_moves_before_intersected_bare_key() {
    let _guard = active_api_key_test_guard(Some("configured-secret"));
    let body = format!("{}configured-secret trailing", "a".repeat(508));
    assert_eq!(safe_api_key_preview_boundary(&body, 512), 508);
}

#[test]
fn preview_boundary_moves_before_intersected_marked_values() {
    for marker in [
        "Bugzilla_api_key=",
        "Bugzilla_api_key%3D",
        "Bugzilla_api_key%3d",
    ] {
        let body = format!("{}{marker}{}", "a".repeat(480), "s".repeat(100));
        assert_eq!(
            safe_api_key_preview_boundary(&body, 512),
            480,
            "marker: {marker}"
        );
    }
}

#[test]
fn preview_boundary_distinguishes_a_value_from_a_delimiter_at_the_cut() {
    let marker = "visible Bugzilla_token%3d";
    let cut = marker.len();
    let after = " ordinary text";

    let with_value = format!("{marker}🟢{after}");
    assert_eq!(
        safe_api_key_preview_boundary(&with_value, cut),
        "visible ".len()
    );

    let empty_value = format!("{marker}&{after}");
    assert_eq!(safe_api_key_preview_boundary(&empty_value, cut), cut);
}

#[test]
fn preview_boundary_keeps_utf8_lookahead_for_full_bare_matches() {
    let placeholder = "🟢sample-value";
    let _guard = active_api_key_test_guard(Some(placeholder));
    let leading = "visible ";
    let body = format!("{leading}{placeholder}🟢 ordinary text");

    let cut = leading.len() + '🟢'.len_utf8();
    assert_eq!(safe_api_key_preview_boundary(&body, cut), leading.len());

    let cut = leading.len() + placeholder.len();
    assert_eq!(safe_api_key_preview_boundary(&body, cut), cut);
}

#[test]
fn redact_api_key_applies_the_eight_byte_bare_key_floor() {
    {
        let _guard = active_api_key_test_guard(Some("seven77"));
        assert_eq!(redact_api_key("invalid seven77"), "invalid seven77");
    }
    {
        let _guard = active_api_key_test_guard(Some("eight888"));
        assert_eq!(redact_api_key("invalid eight888"), "invalid [REDACTED]");
    }
}

#[test]
fn redact_api_key_masks_encoded_markers_at_any_value_length() {
    let _guard = active_api_key_test_guard(None);
    for marker in [
        "Bugzilla_api_key=",
        "Bugzilla_api_key%3D",
        "Bugzilla_api_key%3d",
    ] {
        assert_eq!(
            redact_api_key(&format!("error: {marker}x&next=1")),
            format!("error: {marker}[REDACTED]&next=1")
        );
    }
}

#[test]
fn active_api_key_test_guard_restores_prior_thread_state() {
    {
        let _guard = active_api_key_test_guard(Some("former-secret"));
        assert_eq!(redact_api_key("former-secret"), "[REDACTED]");
    }
    let _guard = active_api_key_test_guard(None);
    assert_eq!(redact_api_key("former-secret"), "former-secret");
}

#[test]
fn api_key_preview_lookahead_covers_markers_without_an_active_key() {
    let _guard = active_api_key_test_guard(None);
    assert_eq!(api_key_preview_lookahead(), "Bugzilla_api_key%3D".len());
}

#[test]
fn marker_preview_lookahead_covers_every_credential_marker() {
    for marker in CREDENTIAL_MARKERS {
        assert!(marker.len() <= MARKER_PREVIEW_LOOKAHEAD);
    }
}

#[test]
fn api_key_preview_lookahead_grows_to_a_long_active_key() {
    let key = "k".repeat(4096);
    let _guard = active_api_key_test_guard(Some(&key));
    assert_eq!(api_key_preview_lookahead(), key.len());
}

#[test]
fn api_key_preview_lookahead_ignores_keys_below_the_bare_minimum() {
    let _guard = active_api_key_test_guard(Some("short"));
    assert_eq!(api_key_preview_lookahead(), "Bugzilla_api_key%3D".len());
}

#[test]
fn redact_api_key_allocates_only_its_result_on_clean_text() {
    let clean = "HTTP 500: internal server error while processing the request";
    // Warm the thread-locals first: on targets whose std keeps TLS destructors in a
    // Rust `Vec`, first-touch registration would otherwise be counted here.
    let _ = redact_api_key(clean);
    let (_, empty) = crate::test_alloc::allocations_during(|| redact_api_key(""));
    assert_eq!(empty, 0, "empty text");
    let (_, without_key) = crate::test_alloc::allocations_during(|| redact_api_key(clean));
    assert_eq!(without_key, 1, "clean text without an active key");
    let _guard = active_api_key_test_guard(Some("configured-secret"));
    let (_, with_key) = crate::test_alloc::allocations_during(|| redact_api_key(clean));
    assert_eq!(with_key, 1, "clean text with an active key");
}

#[test]
fn credential_declaration_redacts_each_field_and_preserves_ordinary_text() {
    let _guard = active_api_key_test_guard(None);
    for field in CREDENTIAL_FIELDS {
        for suffix in ["=", "%3D", "%3d"] {
            let marker = format!("{field}{suffix}");
            assert!(CREDENTIAL_MARKERS.contains(&marker.as_str()));
            let text = format!("ordinary {marker}synthetic-fixture-value after");
            assert_eq!(
                redact_api_key(&text),
                format!("ordinary {marker}[REDACTED] after")
            );
        }
    }
    assert_eq!(
        redact_api_key("ordinary text with no value"),
        "ordinary text with no value"
    );
}

#[test]
fn redact_credentials_borrows_text_without_credentials() {
    let _guard = active_api_key_test_guard(Some("configured-secret"));
    for clean in [
        "",
        "HTTP 500: internal error",
        "Bugzilla_api_key missing",
        "Bugzilla_token%3",
    ] {
        assert!(
            matches!(redact_credentials(clean), std::borrow::Cow::Borrowed(text) if text == clean),
            "clean text was copied: {clean:?}"
        );
    }
    assert!(matches!(
        redact_credentials("x Bugzilla_api_key=k"),
        std::borrow::Cow::Owned(_)
    ));
    assert!(matches!(
        redact_credentials("x configured-secret"),
        std::borrow::Cow::Owned(_)
    ));
}

/// The pre-#1034 allocation algorithm, extended with the approved password markers.
/// This independent implementation remains the allocation-refactor oracle.
fn pre_change_redact_api_key(msg: &str) -> String {
    fn marked(msg: &str, marker: &str) -> String {
        let mut out = String::with_capacity(msg.len());
        let mut rest = msg;
        while let Some(idx) = rest.find(marker) {
            out.push_str(&rest[..idx + marker.len()]);
            out.push_str("[REDACTED]");
            let value = &rest[idx + marker.len()..];
            let end = value.find(ends_api_key_value).unwrap_or(value.len());
            rest = &value[end..];
        }
        out.push_str(rest);
        out
    }
    let mut redacted = msg.to_string();
    for parameter in CREDENTIAL_FIELDS {
        for suffix in ["=", "%3D", "%3d"] {
            redacted = marked(&redacted, &format!("{parameter}{suffix}"));
        }
    }
    ACTIVE_API_KEY.with(|slot| match slot.borrow().as_deref() {
        Some(key) if key.len() >= MIN_BARE_KEY_LEN => redacted.replace(key, "[REDACTED]"),
        _ => redacted,
    })
}

fn redaction_fragment() -> impl Strategy<Value = String> {
    let mut fragments = CREDENTIAL_MARKERS.to_vec();
    fragments.extend([
        "Bugzilla_api_key",
        "Bugzilla_",
        "%3",
        "=",
        "secret-key",
        "secret-",
        "[REDACTED]",
        " ",
        "\n",
        "&",
        ")",
        "\"",
        "'",
        "<",
        ">",
        "#",
        "é",
        "😀",
    ]);
    proptest::prop_oneof![
        proptest::sample::select(fragments).prop_map(str::to_string),
        "[a-z0-9]{1,6}",
    ]
}

proptest::proptest! {
    #[test]
    fn redaction_matches_pre_change_implementation(
        fragments in proptest::collection::vec(redaction_fragment(), 0..40),
        // Keys overlapping a marker or the placeholder exercise the order of the
        // marker passes against the bare-key pass.
        key in proptest::option::of(proptest::sample::select(vec![
            "secret-key", "secret-", "short", "REDACTED]", "Bugzilla_api_key=", "key=secret",
        ])),
    ) {
        let _guard = active_api_key_test_guard(key);
        let text = fragments.concat();
        proptest::prop_assert_eq!(redact_api_key(&text), pre_change_redact_api_key(&text));
    }
}

#[test]
fn password_query_redaction_covers_short_and_encoded_values() {
    let _guard = active_api_key_test_guard(None);
    for marker in ["password=", "password%3D", "password%3d"] {
        for value in ["x", "p%20q%2B%C3%A9", "%26%29%22%27%3C%3E%23"] {
            let input = format!("request (?login=fixture&{marker}{value}&id=1) failed");
            assert_eq!(
                redact_api_key(&input),
                format!("request (?login=fixture&{marker}[REDACTED]&id=1) failed")
            );
        }
    }
}

#[test]
fn password_query_redaction_preserves_the_general_bare_value_rule() {
    for (value, bare) in [("short", "short"), ("fixture-long", "[REDACTED]")] {
        let _guard = active_api_key_test_guard(Some(value));
        assert_eq!(
            redact_api_key(&format!("bare {value}; ?password={value}&id=1")),
            format!("bare {bare}; ?password=[REDACTED]&id=1")
        );
    }
}

#[test]
fn password_query_preview_boundary_excludes_a_split_marker_or_value() {
    let _guard = active_api_key_test_guard(None);
    for marker in ["password=", "password%3D", "password%3d"] {
        let prefix = "before ?";
        let marked = format!("{marker}p%20q%2B%C3%A9");
        let body = format!("{prefix}{marked}&after=1");
        for cut in prefix.len() + 1..prefix.len() + marked.len() {
            assert_eq!(safe_api_key_preview_boundary(&body, cut), prefix.len());
        }
        let end = prefix.len() + marked.len();
        assert_eq!(safe_api_key_preview_boundary(&body, end), end);
    }
}
