# Share origin and diagnostic display operations (#1428)

Goal: centralize matching origin/display mechanics while preserving redirect and diagnostic
contracts. server_url owns parsed mechanics; TLS and HTTP keep policy and typed output;
client and capability keep their existing fallback and label responsibilities.
Stack: Rust, url 2.5.9, reqwest, serde_json fixtures, wiremock, Bash functional harness.
Expected implementation size: 150–250 changed lines (M) — three mechanics, three caller migrations, shared fixture/tests and functional assertions.

## Global Constraints

Rust/MSRV/toolchain 1.89.0; current-thread Tokio runtime; existing url 2.5.9 and
percent-encoding 2.3.2 dependencies; no dependency, policy or declared-target changes.
CLI output uses Writers; test modules remain sibling files; functions at most 100 lines,
complexity at most 8 and lines at most 100 characters unless existing policy justifies otherwise.

## File map and ownership

- Modify src/server_url.rs: add parsed origin equality and origin/display mechanics.
- Modify src/tls/mod.rs: replace tuple-origin expression and origin serialization;
  retain initial history selection, upgrade predicate, errors and redirect cap.
- Modify src/http.rs: safe_url wraps the shared display string in SafeDiagnosticUrl.
- Modify src/commands/runtime/shared/capability.rs: replace duplicate display construction
  with http::safe_url and existing trailing-slash trim.
- Test src/client/mod.rs::safe_base_url through its sibling; retain current delegation
  and invalid URL fallback without a production edit unless implementation requires one.
- Extend src/server_url_tests.rs, src/tls/mod_tests.rs, src/http_tests.rs,
  src/client/mod_tests.rs and capability sibling tests as needed; shared JSON cases carry
  literal expected origin/display and origin-comparison results.
- Extend tests/functional/phases/02c-tls-inline.sh and 08f-bug-saved-search.sh with
  assertions for retained display contracts. Use existing synthetic fixtures for credentials.
- Update docs/development/url-consumers.md with completed ownership and exceptions.

The transition serves spec Success 1–3. Remove duplicated capability formatting and TLS
origin equality expression. Retain HTTP facade, TLS upgrade predicate and caller fallbacks
because those own protected policy/output contracts. No request URL caller migrates.

## Task 1: Shared mechanics and caller conformance (Cast, coupled)

### Interfaces

Add these crate-private functions to src/server_url.rs:

```rust
pub(crate) fn same_tuple_origin(left: &url::Url, right: &url::Url) -> bool {
    let origin = left.origin();
    origin.is_tuple() && origin == right.origin()
}
pub(crate) fn origin_display(url: &url::Url) -> String {
    url.origin().ascii_serialization()
}
pub(crate) fn diagnostic_display(url: &url::Url) -> String {
    format!("{}{}", origin_display(url), url.path())
}
```

TLS condition becomes:

```rust
if !previous.first().is_some_and(|initial| {
    crate::server_url::same_tuple_origin(initial, target)
}) {
```

Both TLS origin-only diagnostic bindings become:

```rust
let target = crate::server_url::origin_display(target);
```

HTTP safe_url body becomes:

```rust
SafeDiagnosticUrl(crate::server_url::diagnostic_display(url))
```

Capability parsed-url success arm becomes:

```rust
Ok(url) => format!("at {}", crate::http::safe_url(&url).as_str().trim_end_matches('/')),
```

### Verification inventory

- Mode: focused-test. Parsed tuple origin and display: shared fixture tests in
  src/server_url_tests.rs, including https/default ports, changed scheme/host/port,
  IPv6, userinfo/query/fragment, opaque input and malformed parse handling.
  Red: missing mechanics fail compilation; controlled equality/filtering violations
  must fail assertions. Green: `make test-one T=server_url`.
- Mode: focused-test. TLS policy delegation: shared origin cases consumed by
  src/tls/mod_tests.rs plus existing initial-origin, upgrade, redaction and limit tests.
  Red: controlled predicate violation fails expected allow/refuse result.
  Green: `make test-one T=redirect`.
- Mode: focused-test. HTTP facade, client fallback and capability label: shared display
  rows checked through http::safe_url; client sibling tests cover malformed fallback;
  capability sibling cases cover inline path slash trimming, credentials removed and
  named labels unchanged. Red: controlled unsanitized display fails literal assertions.
  Green: `make test-one T=safe_`; `make test-one T=capability`.
- Mode: focused-test. Functional caller paths: extend existing 02c/08f assertions for
  diagnostic/capability labels, then run assigned-image `make functional-test`.
  Red: temporarily wrong expected label fails the exact phase assertion; restore.
- Mode: task-test-not-applicable. Inventory/spec/ADR prose: no executable reader;
  inspect source-to-owner correspondence and links rather than snapshotting prose.

### Ordered execution and acceptance

1. Add literal fixture cases and mechanics tests; run focused command and observe red.
2. Implement the complete functions and caller replacements above; run focused green
   checks. Add client/capability fallback tests and required functional assertions.
3. Violate origin equality and display filtering separately, observe intended test
   failure and restore; rerun the focused green commands. Check functions remain small.
4. Update inventory explaining upgrade, opaque display and diagnostic/request distinction.
5. Run `make check-commit` and `make lint`; commit product refactor with an explicit
   product scope. Build committed release; run pinned-image default functional suite.
6. Archive this reviewed plan in private .agent/sdd, remove its tracked copy after Forge
   and before branch review, and inspect for dangling links. Spec and ADR remain durable.

Acceptance: spec Success 1–3 proven by tests, origin/display ownership migrated as mapped,
no request destination/policy change, guardrails green, functional paths exercised.
Rollback: restore only this task's uncommitted edits; never delete pre-existing files.
No real keychain access; use synthetic fixtures only. Review and publication follow quest.
