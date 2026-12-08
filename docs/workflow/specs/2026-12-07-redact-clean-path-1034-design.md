# Allocation-free clean path for API-key redaction (#1034)

## Problem

`redact_api_key` in `src/bugzilla_auth.rs` runs on every error message, HTTP error body, and
diagnostic preview bzr displays. On main `9def9fce` it copies the message once
(`msg.to_string()`), builds each of the six credential markers with `format!`, and then
`redact_marked_api_key` copies the whole message into a fresh `String` for each marker even
when the marker is absent. With an active key registered, `str::replace` adds one more copy
whether or not the key occurs. A counting-allocator probe of that exact code measured, per
call:

| Input | Allocator calls |
| --- | ---: |
| clean text, no active key | 19 |
| clean text, active key registered | 20 |
| text with one `Bugzilla_api_key=` marker | 20 |

(19 = 13 distinct buffers + 6 reallocations, because `format!("{p}{s}")` starts at capacity
zero and grows on the second argument; the issue counted the 13 buffers.)
`safe_api_key_preview_boundary` builds the same six markers with `format!` on every call.

## Scope

- Replace `CREDENTIAL_QUERY_PARAMS` × `CREDENTIAL_MARKER_SUFFIXES` with one
  `const CREDENTIAL_MARKERS: [&str; 6]` holding the literal markers in today's iteration
  order (`Bugzilla_api_key` then `Bugzilla_token`; `=`, `%3D`, `%3d` within each).
  `MARKER_PREVIEW_LOOKAHEAD` becomes `longest_len(&CREDENTIAL_MARKERS)` (19, unchanged:
  16 + 3). A unit test pins the list to the product of `AUTH_QUERY_PARAM` and
  `TOKEN_QUERY_PARAM` with the three suffixes, in order, so the literal list cannot drift
  from the parameter constants requests are built with.
- `redact_marked_api_key(msg, marker) -> Option<String>` returns `None` without allocating
  when `msg` has no `marker`; otherwise the same rewritten text as today.
- New private `redact_credentials(msg: &str) -> Cow<'_, str>` threads a `Cow` through the six
  marker passes in the same order and applies the bare active-key pass only when the
  redacted text `contains` the key (length floor unchanged). `redact_api_key` keeps its
  signature `fn(&str) -> String` and returns `redact_credentials(msg).into_owned()`, so its
  production callers are untouched.
- `safe_api_key_preview_boundary` iterates `CREDENTIAL_MARKERS`; its logic is otherwise
  unchanged, and `api_key_preview_lookahead()` (#1094) keeps its value.
- A `#[cfg(test)]` counting `#[global_allocator]` (`src/test_alloc.rs`, declared from
  `src/lib.rs`) counts the current thread's allocator calls so a unit test can pin the
  clean-path count; it never compiles into a release or `test-helpers` build.
- No ownership transition, no new dependency, no CLI/output/schema/exit-code change.
  Returning `Cow` from `redact_api_key` itself would save the last allocation but edit every
  caller for an error-path saving; not done.

### Failure model

- Actors and deployments: a local operator or CI job running `bzr`; the input is server
  text (error bodies, echoed URLs) that bzr did not produce.
- Invariants and assets: the API key / login token must never reach stdout, stderr, or logs;
  #1019's redaction semantics (every occurrence, terminator set, idempotence, 8-byte bare-key
  floor, encoded markers) and #1094's preview boundary are preserved contracts.
- Accepted: a message that does contain a marker or key still allocates (one rewritten
  buffer per matching marker plus growth) — the redaction work itself.
- Covered elsewhere: redaction correctness rules — #1019 and the existing tests in
  `src/bugzilla_auth_tests.rs`; preview bounding — #1094 and `src/client/response_tests.rs`.

### Threat model

- Boundary: untrusted server text → `redact_api_key` → user-visible output. No boundary added
  or widened.
- Actor: a Bugzilla server or proxy whose error page echoes the request URL or key.
- Control: unchanged redaction rules; equivalence with the pre-change implementation is
  asserted by a property test over marker, near-miss, terminator, multibyte, and key
  fragments, with and without an active key.
- Out of scope: keys a server transforms before echoing (not redacted today either; #1019).

## Success

1. For text containing none of the six markers and not containing the active key (or with no
   active key), `redact_credentials` returns `Cow::Borrowed` and `redact_api_key` makes at
   most one allocator call (its returned `String`; zero for empty text).
2. Neither function in `src/bugzilla_auth.rs` calls `format!` to build a marker.
3. For every input in the property domain, `redact_api_key` equals the pre-change
   implementation byte for byte; all existing tests in `src/bugzilla_auth_tests.rs` and the
   preview tests in `src/client/response_tests.rs` stay green.

## Validation

- Mode: focused-test — `redact_credentials` borrows clean, near-miss (`Bugzilla_api_key`
  without `=`), and active-key-absent text; red before the change (function absent),
  green with `make test-one T=bugzilla_auth`.
- Mode: focused-test — `credential_markers_are_every_parameter_suffix_spelling` pins the
  literal list; green with the same command.
- Mode: focused-test — proptest `redaction_matches_pre_change_implementation` against a
  test-local copy of the main `9def9fce` algorithm; green with the same command.
- Mode: focused-test — `redact_api_key_allocates_only_its_result_on_clean_text` counts
  allocator calls through `crate::test_alloc::allocations_during`: 1 for non-empty clean
  text with and without an active key; red on main (19 and 20), green with the same command.
