# Plan: allocation-free clean path for API-key redaction (#1034)

Goal: `redact_api_key` allocates only its returned `String` on text with no credential
marker and no active-key occurrence, with output identical to main `9def9fce`.

Architecture: one static marker list replaces the `format!`-built markers in
`src/bugzilla_auth.rs`; the marker passes thread a `Cow<str>` and allocate only when a marker
or the active key is present. Spec:
`docs/workflow/specs/2026-12-07-redact-clean-path-1034-design.md`.

Tech stack: Rust 1.89.0 (MSRV, pinned by `rust-toolchain.toml`), `proptest = "1"`
(existing dev-dependency).

Expected implementation size: 110–150 changed lines (M) — `src/bugzilla_auth.rs` ~35 changed,
`src/bugzilla_auth_tests.rs` ~95 added (three tests, a property test, and its reference copy).

## Global Constraints

- MSRV 1.89.0; no new dependency.
- Clippy pedantic with `-D warnings`; `unwrap_used` denied (test file already carries
  `#![expect(clippy::unwrap_used)]`).
- Tests live in `src/bugzilla_auth_tests.rs` (sibling layout; no inline `mod tests`).
- Never run bare `cargo test`; run `make test*` with `< /dev/null`.
- `redact_api_key` keeps the signature `pub(crate) fn redact_api_key(msg: &str) -> String`.

## File map

| File | Today | After |
| --- | --- | --- |
| `src/bugzilla_auth.rs` | params × suffixes consts, `format!` markers, copy-always redaction | `CREDENTIAL_MARKERS`, `Option`/`Cow` redaction |
| `src/bugzilla_auth_tests.rs` | redaction + lookahead tests iterating params × suffixes | lookahead test iterates `CREDENTIAL_MARKERS`; new tests below |

No caller migration: `src/error.rs`, `src/http.rs`, `src/client/auth/mod.rs`,
`src/client/response.rs`, and `src/xmlrpc/resources/server.rs` use `redact_api_key` /
`safe_api_key_preview_boundary` with unchanged signatures.

## Task 1 — static markers and borrowed clean path

Interfaces consumed: `ACTIVE_API_KEY`, `MIN_BARE_KEY_LEN`, `ends_api_key_value`,
`longest_len`, `AUTH_QUERY_PARAM`, `TOKEN_QUERY_PARAM`, `active_api_key_test_guard`
(all existing in `src/bugzilla_auth.rs`).
Interfaces provided: `const CREDENTIAL_MARKERS: [&str; 6]`,
`fn redact_marked_api_key(msg: &str, marker: &str) -> Option<String>`,
`fn redact_credentials(msg: &str) -> std::borrow::Cow<'_, str>`.

### Verification

- Mode: focused-test — clean text borrows. Test
  `redact_credentials_borrows_text_without_credentials`; red: compile error
  (`redact_credentials` not found); green: `make test-one T=bugzilla_auth < /dev/null`.
- Mode: focused-test — marker list pinned. Test
  `credential_markers_are_every_parameter_suffix_spelling`; red: `CREDENTIAL_MARKERS` not
  found; green: same command.
- Mode: focused-test — output equivalence. Proptest
  `redaction_matches_pre_change_implementation`; red is not expected (equivalence holds by
  construction); bite is proved by temporarily dropping the `contains` guard's key-length
  check or reordering markers and observing failure, then restoring.
- Mode: task-test-not-applicable — allocation counts; reason in the spec's Validation.

### Steps

1. Add to `src/bugzilla_auth_tests.rs`:

```rust
#[test]
fn credential_markers_are_every_parameter_suffix_spelling() {
    let expected: Vec<String> = [AUTH_QUERY_PARAM, TOKEN_QUERY_PARAM]
        .iter()
        .flat_map(|parameter| ["=", "%3D", "%3d"].map(|suffix| format!("{parameter}{suffix}")))
        .collect();
    assert_eq!(CREDENTIAL_MARKERS.to_vec(), expected);
}

#[test]
fn redact_credentials_borrows_text_without_credentials() {
    let _guard = active_api_key_test_guard(Some("configured-secret"));
    for clean in ["", "HTTP 500: internal error", "Bugzilla_api_key missing", "Bugzilla_token%3"] {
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
```

   Run `make test-one T=bugzilla_auth < /dev/null`; expect compile errors naming
   `CREDENTIAL_MARKERS` and `redact_credentials`.

2. In `src/bugzilla_auth.rs`, add `use std::borrow::Cow;` and replace the two consts and
   `MARKER_PREVIEW_LOOKAHEAD` with:

```rust
/// Every spelling of a credential query parameter joined to its echoed value:
/// each of `AUTH_QUERY_PARAM` and `TOKEN_QUERY_PARAM` followed by `=`, `%3D`, or `%3d`.
const CREDENTIAL_MARKERS: [&str; 6] = [
    "Bugzilla_api_key=",
    "Bugzilla_api_key%3D",
    "Bugzilla_api_key%3d",
    "Bugzilla_token=",
    "Bugzilla_token%3D",
    "Bugzilla_token%3d",
];

/// Bytes past a preview cut needed to finish a credential marker crossing it,
/// or to see whether a marker ending at the cut carries a value.
const MARKER_PREVIEW_LOOKAHEAD: usize = longest_len(&CREDENTIAL_MARKERS);
```

3. Replace `redact_marked_api_key` and `redact_api_key` with:

```rust
/// Redact the value after every `marker` occurrence, or `None` when `msg` has none.
///
/// Each value runs up to the next whitespace or `&`, `)`, `"`, `'`, `<`, `>`, `#`.
/// Every occurrence is redacted, not just the first: this runs over raw HTTP
/// error bodies (`BzrError::HttpStatus`), and an error page from a proxy or
/// `CGI::Carp` typically echoes the request URI more than once.
fn redact_marked_api_key(msg: &str, marker: &str) -> Option<String> {
    let first = msg.find(marker)?;
    let mut out = String::with_capacity(msg.len());
    let mut rest = msg;
    let mut next = Some(first);
    while let Some(idx) = next {
        out.push_str(&rest[..idx + marker.len()]);
        out.push_str("[REDACTED]");
        let value = &rest[idx + marker.len()..];
        let end = value.find(ends_api_key_value).unwrap_or(value.len());
        rest = &value[end..];
        next = rest.find(marker);
    }
    out.push_str(rest);
    Some(out)
}

/// Redact marked credential values and the active bare key, borrowing `msg`
/// unchanged when neither occurs.
fn redact_credentials(msg: &str) -> Cow<'_, str> {
    let mut redacted = Cow::Borrowed(msg);
    for marker in CREDENTIAL_MARKERS {
        if let Some(rewritten) = redact_marked_api_key(&redacted, marker) {
            redacted = Cow::Owned(rewritten);
        }
    }
    ACTIVE_API_KEY.with(|slot| match slot.borrow().as_deref() {
        Some(key) if key.len() >= MIN_BARE_KEY_LEN && redacted.contains(key) => {
            Cow::Owned(redacted.replace(key, "[REDACTED]"))
        }
        _ => redacted,
    })
}

/// Redact every Bugzilla API key and login token out of a string for safe display.
///
/// Values after each marker in [`CREDENTIAL_MARKERS`] become `[REDACTED]`, as does
/// every occurrence of the active bare key of at least `MIN_BARE_KEY_LEN` bytes.
/// A string with neither is returned byte-for-byte unchanged at the cost of the
/// returned `String` alone, and re-running the function over its own output is a no-op.
pub(crate) fn redact_api_key(msg: &str) -> String {
    redact_credentials(msg).into_owned()
}
```

4. In `safe_api_key_preview_boundary`, replace the nested `for parameter … for suffix … let
   marker = format!(…)` loops with `for marker in CREDENTIAL_MARKERS {` and change
   `.find(&marker)` to `.find(marker)`; the loop body is otherwise unchanged.

5. In `marker_preview_lookahead_covers_every_credential_marker`, iterate
   `for marker in CREDENTIAL_MARKERS { assert!(marker.len() <= MARKER_PREVIEW_LOOKAHEAD); }`.

6. Add the property test with a test-local copy of the main `9def9fce` algorithm:

```rust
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
    for parameter in ["Bugzilla_api_key", "Bugzilla_token"] {
        for suffix in ["=", "%3D", "%3d"] {
            redacted = marked(&redacted, &format!("{parameter}{suffix}"));
        }
    }
    ACTIVE_API_KEY.with(|slot| match slot.borrow().as_deref() {
        Some(key) if key.len() >= MIN_BARE_KEY_LEN => redacted.replace(key, "[REDACTED]"),
        _ => redacted,
    })
}

fn redaction_fragment() -> impl proptest::strategy::Strategy<Value = String> {
    proptest::prop_oneof![
        proptest::sample::select(vec![
            "Bugzilla_api_key=", "Bugzilla_api_key%3D", "Bugzilla_api_key%3d",
            "Bugzilla_token=", "Bugzilla_token%3D", "Bugzilla_token%3d",
            "Bugzilla_api_key", "Bugzilla_", "%3", "=", "secret-key", "secret-",
            "[REDACTED]", " ", "\n", "&", ")", "\"", "'", "<", ">", "#", "é", "😀",
        ])
        .prop_map(str::to_string),
        "[a-z0-9]{1,6}",
    ]
}

proptest::proptest! {
    #[test]
    fn redaction_matches_pre_change_implementation(
        fragments in proptest::collection::vec(redaction_fragment(), 0..40),
        key in proptest::option::of(proptest::sample::select(vec!["secret-key", "secret-", "short"])),
    ) {
        let _guard = active_api_key_test_guard(key);
        let text = fragments.concat();
        proptest::prop_assert_eq!(redact_api_key(&text), pre_change_redact_api_key(&text));
    }
}
```

   (`"secret-"` is 7 bytes and `"short"` 5, exercising the bare-key floor; `"secret-key"`
   is 10.) Use `proptest::strategy::Strategy` for `prop_map` and adjust imports so clippy
   is clean.

7. Run `make test-one T=bugzilla_auth < /dev/null`; expect all `bugzilla_auth` tests pass.
   Run `make test-one T=preview < /dev/null`; expect the #1094 preview tests pass.

8. Bite check: temporarily swap the first two entries of `CREDENTIAL_MARKERS`, observe
   `credential_markers_are_every_parameter_suffix_spelling` fail; temporarily remove
   `key.len() >= MIN_BARE_KEY_LEN &&` from `redact_credentials`, observe the property test
   fail (key `"secret-"`); restore both.

9. Re-run the out-of-tree allocation probe against the new code; expect 1 call on clean text
   with or without an active key.

10. `make lint`, then commit:
    `perf(auth): skip redaction copies when no credential is present`.

Acceptance: spec Success 1–3 hold; `make lint` clean; no `format!` left in
`redact_api_key`/`safe_api_key_preview_boundary`.

Rollback: revert the commit; no persisted state.

## Branch-level checks (after Task 1)

- `make lint`
- `make test < /dev/null` (also the pre-push hook)
- `make functional-test-all` (Docker on PATH; podman removed), fallback `make functional-test`.
