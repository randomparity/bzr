# Full-origin redirects (#1011)
Goal: constrain ordinary API redirects to the initial tuple origin.
Architecture: TLS remains the redirect-policy owner. Existing ordinary clients
consume the fixed policy; strict/probe clients retain their current factory.
Stack: Rust/reqwest/url; existing Python TLS fixture and sourced Bash phase.
Expected implementation size: 90–145 changed lines (S) — policy/helper, sibling table assertions, TLS fixture and phase.

## Global Constraints
Rust 1.89.0; current-thread Tokio; no new dependencies or toolchain changes.
Use sibling unit tests and existing functional phase; no credential interception.

## File map
- `src/tls/mod.rs`: existing factory/policy; replace hostname policy with origin policy (C1–C3).
- `src/tls/mod_tests.rs`: existing sibling tests; add isolated predicate cases (C1–C3).
- `tests/functional/tls-proxy.py`: existing reverse proxy; reserved anonymous redirect fixtures (C4).
- `tests/functional/phases/02c-tls-inline.sh`: existing TLS phase; CLI cases (C4).
No caller migration or compatibility path is introduced. Existing same-host tests
continue covering the ordinary factory; the private policy name changes fully.

## Task 1 — origin policy and its proof
Interfaces: private `validate_redirect(previous: &[reqwest::Url], target: &reqwest::Url) -> Result<(), String>`;
private `same_origin_redirect_policy() -> reqwest::redirect::Policy` consumed by `build_tls_client`.
Verification inventory:
- Mode: focused-test; C1/C2/C3 origin contract in `redirect_origin_policy` cases below;
  red: host-only predicate admits downgrade/port/opaque pairs; empty history stays green; green: `make test-one T=redirect_origin_policy`.
- Mode: focused-test; C3 redaction through the production rejection reason and
  synthetic marked target; red: unredacted marker; green: same focused command.
- Mode: focused-test; C2/C3 retained ordinary/strict behavior: `make test-one T=redirect`;
  existing tests stay green; this unchanged surface needs no fabricated red.
- Mode: focused-test; C4 same-origin success and port/scheme refusal in TLS phase;
  red: isolated policy assertions expose scheme/port acceptance; fixed-binary green:
  `PATH=<Docker-only PATH> make functional-test`, success summary and three new passes.
Steps:
1. Run baseline guards. Add predicate with old host comparison and isolated tests;
   run focused cases, recording only assertion outcomes, without network or credentials.
2. Replace predicate and callback with the code below; rename factory references/docs;
   retain `MAX_REDIRECTS` and strict/probe construction. Focused cases must pass.
```rust
fn validate_redirect(previous: &[reqwest::Url], target: &reqwest::Url) -> Result<(), String> {
    let origin = previous.first().map(reqwest::Url::origin);
    if !origin.as_ref().is_some_and(url::Origin::is_tuple) || origin != Some(target.origin()) {
        let target = crate::bugzilla_auth::redact_api_key(target.as_str());
        return Err(format!(
            "refusing to follow cross-origin redirect to {target} (would leak credentials)"
        ));
    }
    if previous.len() >= MAX_REDIRECTS {
        return Err(format!("exceeded {MAX_REDIRECTS} redirects"));
    }
    Ok(())
}

fn same_origin_redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        match validate_redirect(attempt.previous(), attempt.url()) {
            Ok(()) => attempt.follow(),
            Err(error) => attempt.error(error),
        }
    })
}
```
3. Add these sibling cases (origin and target are synthetic, no network):
```rust
#[test]
fn redirect_origin_policy() {
    let mut failures = Vec::new();
    for (initial, target, allowed) in [
        ("https://example.com:8443/start", "http://example.com:8443/next", false),
        ("http://example.com:8000/", "http://example.com:8001/", false),
        ("https://example.com/", "https://other.example/", false),
        ("http://example.com/", "https://example.com/", false),
        ("https://example.com/", "https://example.com:443/next", true),
        ("http://example.com/", "http://example.com:80/next", true),
        ("https://EXAMPLE.com/", "https://example.com/next?q=x", true),
        ("data:text/plain,a", "data:text/plain,b", false),
    ] {
        let previous = [reqwest::Url::parse(initial).unwrap()];
        let target = reqwest::Url::parse(target).unwrap();
        if validate_redirect(&previous, &target).is_ok() != allowed {
            failures.push((initial, target, allowed));
        }
    }
    let target = reqwest::Url::parse("https://example.com/").unwrap();
    assert!(validate_redirect(&[], &target).is_err());
    let previous = [reqwest::Url::parse("http://example.com/").unwrap(), target.clone()];
    assert!(validate_redirect(&previous, &target).is_err());
    assert!(failures.is_empty(), "{failures:?}");
}
#[test]
fn redirect_origin_policy_limit() {
    let target = reqwest::Url::parse("https://example.com/").unwrap();
    let previous = vec![target.clone(); MAX_REDIRECTS - 1];
    assert!(validate_redirect(&previous, &target).is_ok());
    let previous = vec![target.clone(); MAX_REDIRECTS];
    assert_eq!(validate_redirect(&previous, &target).unwrap_err(), "exceeded 10 redirects");
}
```
```rust
#[test]
fn redirect_origin_policy_redacts_rejection() {
    let previous = [reqwest::Url::parse("https://example.com/").unwrap()];
    let target = reqwest::Url::parse(
        "http://other.example/?Bugzilla_api_key=synthetic-key&Bugzilla_token=synthetic-token",
    ).unwrap();
    let error = validate_redirect(&previous, &target).unwrap_err();
    assert!(!error.contains("synthetic-key"));
    assert!(!error.contains("synthetic-token"));
    assert!(error.contains("cross-origin redirect"));
    assert!(error.contains("[REDACTED]"));
}
```
4. Before `_forward` reads a body in the existing Python fixture, insert:
```python
            redirects = {
                "/redirect-same": f"https://127.0.0.1:{self.server.server_port}",
                "/redirect-scheme": f"http://127.0.0.1:{self.server.server_port}",
                "/redirect-port": f"https://127.0.0.1:{backend_port}",
            }
            for prefix, target in redirects.items():
                if self.path.startswith(prefix):
                    self.send_response(302)
                    self.send_header("Location", target + self.path[len(prefix):])
                    self.send_header("Content-Length", "0")
                    self.end_headers()
                    return
```
5. Extend TLS phase before config snapshot assertions:
```bash
for _redirect in same scheme port; do
    case "$_redirect" in
        same)
            test_begin "tls-redirect-same-origin" "TLS redirect stays within origin"
            ;;
        scheme)
            test_begin "tls-redirect-rejects-scheme-change" "TLS redirect rejects scheme change"
            ;;
        port)
            test_begin "tls-redirect-rejects-port-change" "TLS redirect rejects port change"
            ;;
    esac
    run_bzr_raw --json --api rest --server-url "${TLS_URL}/redirect-${_redirect}" \
        --server-tls-ca-cert "$TLS_CA_CERT" server info </dev/null
    if [[ "$_redirect" == same ]]; then
        if assert_success && assert_json_exists '.version'; then test_pass; fi
    elif assert_failure && assert_stderr_contains 'cross-origin redirect'; then
        test_pass
    fi
done
```
6. Match the fixture override to `def log_message(self, format: str, *args: object) -> None:`;
   baseline ty diagnostic identifies the missing keyword-compatible parameter.
   Run `ruff check tests/functional/tls-proxy.py` and `ty check tests/functional/tls-proxy.py`.
   Run focused tests and lint; run full suite and real-container functional suite.
   Verify new tests bite by restoring host-only predicate for isolated assertions,
   then restore fixed bytes. Mutate the limit comparison to `>` and observe the
   isolated boundary case fail, then restore. Functional proof uses only corrected
   code and must record three named PASS results. Do not send cross-origin credentials.
7. Review diff and commit logical fix after green checks. Rollback is revert;
   fixture uses existing TLS cleanup and adds no process or persistent state.
