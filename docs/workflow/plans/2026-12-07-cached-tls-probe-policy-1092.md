# Cached TLS probe policy (#1092) implementation plan

**Goal:** a cached named server skips the preliminary `HEAD <base_url>` probe when the probe
cannot reach a trust decision (plain `http` URL or custom CA), per
[the spec](../specs/2026-12-07-cached-tls-probe-policy-1092-design.md) and ADR 0141.

**Architecture:** one predicate beside the probe in
`src/commands/runtime/shared/connection/tls_trust.rs`; `probe_cached_connection` consults it.
Callers, classification and prompts are unchanged. HTTPS behavior is proven against the real
functional TLS proxy, which gains an optional request log.

**Tech stack:** Rust 1.89 (MSRV pinned by `rust-toolchain.toml`), tokio current-thread, reqwest
0.12, wiremock; bash functional phases; python3 stdlib proxy.

Expected implementation size: 120–170 changed lines (M) — predicate and wiring ~25, unit tests
~60, functional proxy, helper and phase ~70.

## Global Constraints

- No new dependency, flag, setting, output field or exit code.
- Unit tests live in sibling `*_tests.rs` (`make check-test-layout`). No new threads.
- Run every `make test*` with `< /dev/null`. Never run bare `cargo test`.
- Lint: `make lint` (fmt, clippy `-D warnings` with pedantic, layout, shell checks, functional
  test IDs).

## File map

| File | Change |
| --- | --- |
| `src/commands/runtime/shared/connection/tls_trust.rs` | add `cached_probe_can_decide_trust`; use it in `probe_cached_connection` |
| `src/commands/runtime/shared/connection/tls_trust_tests.rs` | predicate table; direct `probe_tls` no-redirect test |
| `src/commands/runtime/shared/connection/mod.rs` | update the cached-arm comment |
| `src/commands/runtime/shared/connection/mod_tests.rs` | http cached cases expect no probe |
| `src/client/auth/mod.rs` | update the cached-path row of the module doc table |
| `tests/functional/tls-proxy.py` | optional request-log argument |
| `tests/functional/lib.sh` | publish `TLS_REQUEST_LOG`, pass it to the proxy |
| `tests/functional/phases/02c-tls-inline.sh` | four cached-profile tests |

## Task 1: predicate, wiring and unit evidence

**Verification**

- Contract: predicate truth table. Mode: focused-test. `cached_probe_can_decide_trust_matches_trust_inputs`
  in `tls_trust_tests.rs`; red: compile error naming the missing function; green:
  `make test-one T=cached_probe_can_decide_trust < /dev/null`.
- Contract: cached `http` endpoints send no probe (default trust, saved pin, anonymous). Mode:
  focused-test. `cached_http_path_skips_probe_with_default_trust`,
  `cached_http_path_skips_probe_when_pinned`, `credentialless_cached_mode_builds_anonymous_client`
  in `mod_tests.rs`; red before wiring: one `HEAD` received; green:
  `make test-one T=cached_http_path < /dev/null` and
  `make test-one T=credentialless_cached_mode < /dev/null`.
- Contract: the probe does not follow redirects. Mode: focused-test.
  `probe_tls_does_not_follow_redirects` in `tls_trust_tests.rs`; red if the probe client
  followed redirects: secondary `HEAD` `expect(0)` fails on drop; green:
  `make test-one T=probe_tls_does_not_follow < /dev/null`.
- Contract: rustdoc in `mod.rs` and `client/auth/mod.rs`. Mode: task-test-not-applicable —
  prose with no executable consumer.

Steps:

1. In `tls_trust_tests.rs` add a table test over `(url, TlsConfig, expected)`:
   `https` + default → `true`; `https` + `pin_sha256` → `true`; `https` + `ca_cert_path` →
   `false`; `https` + `insecure` → `false`; `http` + default → `false`; `HTTP://` + pin →
   `false`; `"not a url"` + default → `true`. Assert with a message naming the url and config
   (`TlsConfig` derives `Debug`). Run the green command; expect the compile error.

2. In `tls_trust.rs`, above `probe_cached_connection`:

```rust
/// Whether a cached connection's probe can reach a trust decision.
///
/// [`classify_and_handle_tls_failure`] acts only on a certificate error under
/// default trust or a leaf-pin verifier failure. A plain-HTTP URL performs no
/// handshake, and a custom CA is selected ahead of any pin, so neither can
/// produce those errors (ADR 0141). A URL that does not parse keeps the probe.
pub(super) fn cached_probe_can_decide_trust(url: &str, tls_config: &TlsConfig) -> bool {
    if tls_config.insecure || tls_config.ca_cert_path.is_some() {
        return false;
    }
    url::Url::parse(url)
        .ok()
        .is_none_or(|parsed| parsed.scheme() != "http")
}
```

   Replace `if tls_config.insecure {` in `probe_cached_connection` with
   `if !cached_probe_can_decide_trust(&ctx.url, tls_config) {`. In the module doc, say the
   cached-connection probe runs where it can change trust.

3. In `mod_tests.rs`: rename `cached_path_probes_tls_when_default_trust` →
   `cached_http_path_skips_probe_with_default_trust` and `cached_path_probes_tls_when_pinned` →
   `cached_http_path_skips_probe_when_pinned`; set each `HEAD` mock to `.expect(0)` and reword
   the doc comments (a plain-HTTP cached endpoint is never probed). In
   `credentialless_cached_mode_builds_anonymous_client` drop the `HEAD` mock and the header
   checks and assert `server.received_requests().await.unwrap().is_empty()`. Change
   `cached_path_proceeds_when_probe_fails_on_non_tls_error`'s URL to `https://127.0.0.1:1` so
   the probe still runs and fails on a refused connection. Delete
   `cached_path_probe_does_not_follow_redirects` (an `http` cached connect no longer probes).

4. In `tls_trust_tests.rs` add `probe_tls_does_not_follow_redirects`: two `MockServer`s; the
   primary answers `HEAD` with `301` and `Location: <secondary uri>` (`expect(1)`), the
   secondary's `HEAD` mock is `expect(0)`; call
   `super::probe_tls(&primary.uri(), &TlsConfig::default(), crate::http::REQUEST_TIMEOUT)` and
   assert `Ok`. Signature: `probe_tls(url: &str, tls_config: &TlsConfig,
   request_timeout: Duration) -> Result<()>` (`tls_trust.rs`). Imports:
   `wiremock::matchers::method`, `wiremock::{Mock, MockServer, ResponseTemplate}`.

5. Replace the comment in the `(Some(method), Some(mode))` arm of `mod.rs` with:

```rust
            // Probe before the command so first-use and pin-rotation prompts
            // fire ahead of any request. Skipped where the probe cannot change
            // trust: insecure, custom-CA and plain-HTTP endpoints (ADR 0141).
```

   In `src/client/auth/mod.rs` set the first row's behavior cell to
   `No re-detection; HTTPS default-trust or pinned endpoints are TLS-probed (ADR 0141).`

6. Green: the focused commands, then `make test < /dev/null` (backgrounded; several minutes)
   because every cached `http` connect now sends one request fewer. Bite check: revert step 2's
   call and confirm the `cached_http_path_*` tests fail; restore. Commit
   `perf(connection): skip cached TLS probe where it cannot change trust`.

## Task 2: functional request sequence

**Verification**

- Contract: real-server request sequence for cached saved HTTPS profiles. Mode: focused-test.
  Phase `02c-tls-inline.sh` tests below; red on main: `saved-tls-ca-cert-skips-cached-probe`
  sees `HEAD /`; green: `make functional-test < /dev/null` with a PATH selecting Docker.

Steps:

1. `tls-proxy.py`: optional sixth argument `<request_log>` (usage and docstring updated).
   `_make_handler(backend_host, backend_port, request_log)`; `_forward` first appends
   `f"{method} {self.path}\n"` to `request_log` under a module `threading.Lock` when it is not
   `None`. `main` accepts `len(sys.argv) in (6, 7)`.

2. `lib.sh`: add `TLS_REQUEST_LOG=""` beside the other TLS globals and to their comment;
   `tls_fixture_start` sets `TLS_REQUEST_LOG="$TLS_FIXTURE_DIR/requests.log"` after preparing
   the directory and passes it to the proxy; `_tls_cleanup` resets it.

3. `02c-tls-inline.sh`, after `saved-tls-pin-preserves-warmed-config`, before the wrong-name
   fixture restart. Each test truncates `TLS_REQUEST_LOG` immediately before the measured run,
   runs with `</dev/null`, and uses `test_fail` only after every `assert_*` has passed:
   - `saved-tls-pin-probes-cached-endpoint`: warmed `pinned` profile, `server info` succeeds;
     first log line is `HEAD /` and a `GET ` line follows.
   - `saved-tls-ca-cert-skips-cached-probe`: `config set-server ca --url "$TLS_URL"
     --tls-ca-cert "$TLS_CA_CERT"` into its own config, one warming `server info`, then the
     measured run succeeds with no `HEAD ` line and at least one `GET ` line (positive control).
   - `saved-tls-rotated-pin-refused-before-command`: copy the pinned config with its
     `tls_pin_sha256` line replaced by `sha256//` plus 43 `A` and `=` (check the saved line
     format first), `chmod 600`; the run fails, stderr has `certificate rotation rejected`, and
     the log is empty (the pin verifier aborts the handshake before HTTP).
   - `saved-tls-default-trust-prompts-before-command`: a hand-written config with
     `default_server`, `url = "$TLS_URL"` and `api_mode = "rest"` (cached, credentialless,
     default trust); the run fails with `TLS certificate not trusted`, and the log is exactly
     `HEAD /` — the first-use certificate capture — with no `GET ` line.

4. `make lint`, `make test < /dev/null`, then `make functional-test-all < /dev/null` (fallback
   `make functional-test`). Commit `test(functional): assert cached TLS probe request sequence`.

## Deferrals

None.
