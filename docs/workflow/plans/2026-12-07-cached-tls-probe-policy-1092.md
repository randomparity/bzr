# Cached TLS probe policy (#1092) implementation plan

**Goal:** a cached named server skips the preliminary `HEAD <base_url>` probe when the probe
cannot reach a trust decision (plain `http` URL or custom CA), per
[the spec](../specs/2026-12-07-cached-tls-probe-policy-1092-design.md) and ADR 0141.

**Architecture:** one predicate beside the probe in
`src/commands/runtime/shared/connection/tls_trust.rs`; `probe_cached_connection` consults it.
Callers, classification and prompts are unchanged. Unit tests gain a loopback HTTPS fixture;
the functional TLS proxy gains an optional request log.

**Tech stack:** Rust 1.89 (MSRV pinned by `rust-toolchain.toml`), tokio current-thread, reqwest
0.12, rustls 0.23.46, rcgen 0.14 (dev), wiremock; bash functional phases; python3 stdlib proxy.

Expected implementation size: 230–300 changed lines (M) — predicate and wiring ~25, unit tests
and fixture ~170, functional proxy, helper and phase ~70.

## Global Constraints

- No new dependency, flag, setting, output field or exit code.
- Unit tests live in sibling `*_tests.rs`; test-only helpers in `test_helpers.rs`
  (`make check-test-layout`). `std::thread::spawn` is allowed only in `*_tests.rs` and
  `test_helpers.rs` (`tools/check-no-spawn.sh`).
- No `ENV_LOCK`: fixtures bind numeric `127.0.0.1` and configs use explicit paths.
- Run every `make test*` with `< /dev/null`. Never run bare `cargo test`.
- Lint: `make lint` (fmt, clippy `-D warnings` with pedantic, layout, shell checks).
- Functional IDs must stay unique (`make check-functional-test-ids`).

## File map

| File | Change |
| --- | --- |
| `src/commands/runtime/shared/connection/tls_trust.rs` | add `cached_probe_can_decide_trust`; use it in `probe_cached_connection` |
| `src/commands/runtime/shared/connection/tls_trust_tests.rs` | predicate table test |
| `src/commands/runtime/shared/connection/mod.rs` | update the cached-arm comment |
| `src/client/auth/mod.rs` | update the cached-path row of the module doc table |
| `src/commands/runtime/shared/connection/test_helpers.rs` | add `HttpsFixture` |
| `src/commands/runtime/shared/connection/mod_tests.rs` | http cases expect no probe; HTTPS cached cases |
| `tests/functional/tls-proxy.py` | optional request-log argument |
| `tests/functional/lib.sh` | publish `TLS_REQUEST_LOG`, pass it to the proxy |
| `tests/functional/phases/02c-tls-inline.sh` | three cached-profile tests |

## Task 1: predicate and wiring

**Verification**

- Contract: predicate truth table. Mode: focused-test. Test
  `cached_probe_can_decide_trust_matches_trust_inputs` in `tls_trust_tests.rs`; red: does not
  compile (function missing); green: `make test-one T=cached_probe_can_decide_trust < /dev/null`.
- Contract: cached http endpoints send no probe. Mode: focused-test. Tests
  `cached_http_path_skips_probe_with_default_trust`, `cached_http_path_skips_probe_when_pinned`,
  `credentialless_cached_mode_builds_anonymous_client` in `mod_tests.rs` with `HEAD` `expect(0)`
  or zero received requests; red: one `HEAD` received before wiring; green:
  `make test-one T=cached_ < /dev/null` and `make test-one T=credentialless_cached < /dev/null`.
- Contract: doc comments in `mod.rs` and `client/auth/mod.rs`. Mode: task-test-not-applicable —
  rustdoc prose has no executable consumer.

Steps:

1. Add to `tls_trust_tests.rs`:

```rust
#[test]
fn cached_probe_can_decide_trust_matches_trust_inputs() {
    let default = TlsConfig::default();
    let pinned = TlsConfig {
        pin_sha256: Some("sha256//test".into()),
        ..Default::default()
    };
    let custom_ca = TlsConfig {
        ca_cert_path: Some("/path/ca.pem".into()),
        ..Default::default()
    };
    let insecure = TlsConfig {
        insecure: true,
        ..Default::default()
    };
    let cases = [
        ("https://bz.example", &default, true),
        ("https://bz.example", &pinned, true),
        ("https://bz.example", &custom_ca, false),
        ("https://bz.example", &insecure, false),
        ("http://bz.example", &default, false),
        ("HTTP://bz.example", &pinned, false),
        ("not a url", &default, true),
    ];
    for (url, tls, expected) in cases {
        assert_eq!(
            super::cached_probe_can_decide_trust(url, tls),
            expected,
            "{url} with {tls:?}"
        );
    }
}
```

   `TlsConfig` derives `Debug` (`src/tls/mod.rs`). Run the green command: expect a compile
   error naming `cached_probe_can_decide_trust`.

2. Add to `tls_trust.rs` above `probe_cached_connection`:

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

   and replace `if tls_config.insecure {` in `probe_cached_connection` with
   `if !cached_probe_can_decide_trust(&ctx.url, tls_config) {`. Update the module doc's
   "the cached-connection probe" phrase to "the cached-connection probe for endpoints where it
   can change trust".

3. In `mod_tests.rs`: rename `cached_path_probes_tls_when_default_trust` to
   `cached_http_path_skips_probe_with_default_trust` and `cached_path_probes_tls_when_pinned`
   to `cached_http_path_skips_probe_when_pinned`; change each `HEAD` mock to `.expect(0)` and
   rewrite the doc comments to say a plain-HTTP cached endpoint is never probed. In
   `credentialless_cached_mode_builds_anonymous_client` drop the `HEAD` mock and assert
   `server.received_requests().await.unwrap().is_empty()` in place of the header checks. Change
   `cached_path_proceeds_when_probe_fails_on_non_tls_error`'s URL to `https://127.0.0.1:1` so
   the probe still runs and fails with a refused connection. Move
   `cached_path_probe_does_not_follow_redirects` to Task 2 (it needs HTTPS); delete it here.

4. In `mod.rs` replace the comment in the `(Some(method), Some(mode))` arm with:

```rust
            // Probe before the command so first-use and pin-rotation prompts
            // fire ahead of any request. Skipped where the probe cannot change
            // trust: insecure, custom-CA and plain-HTTP endpoints (ADR 0141).
```

   In `src/client/auth/mod.rs` change the first table row's behavior cell to
   `No re-detection; HTTPS default-trust or pinned endpoints are TLS-probed (ADR 0141).`
   keeping the column padding.

5. Green: both focused commands pass. Commit
   `perf(connection): skip cached TLS probe where it cannot change trust`.

## Task 2: HTTPS cached-path evidence

**Verification**

- Contract: custom-CA cached HTTPS opens no connection. Mode: focused-test.
  `cached_https_custom_ca_skips_probe`; red (verified by reverting Task 1 step 2's call):
  `connections() == 1`; green: `make test-one T=cached_https < /dev/null`.
- Contract: pinned cached HTTPS sends exactly `HEAD /` and does not follow a redirect. Mode:
  focused-test. `cached_https_pinned_probes_without_following_redirects`; red if the
  predicate returned `false` for pins: `requests()` empty.
- Contract: rotated pin reaches the rotation refusal from the probe. Mode: focused-test.
  `cached_https_rotated_pin_reaches_rotation_prompt`; red if pins skipped: `Ok` client.
- Contract: default trust reaches the first-use refusal. Mode: focused-test.
  `cached_https_default_trust_reaches_first_use_prompt`; red if default trust skipped: `Ok`.

Steps:

1. Add to `test_helpers.rs` (imports: `std::io::{Read, Write}`, `std::net::TcpListener`,
   `std::sync::atomic::{AtomicBool, Ordering}`, `std::sync::{Arc, Mutex}`,
   `std::time::Duration`):

```rust
/// A loopback HTTPS endpoint with a self-signed `127.0.0.1` certificate. It
/// counts accepted connections, records `METHOD PATH` for each request it
/// reads, and answers every request with `response`. Dropping it stops the
/// accept loop. A numeric address keeps libc name resolution (and with it
/// `ENV_LOCK`) out of the test.
pub(super) struct HttpsFixture {
    pub(super) url: String,
    pub(super) pin_sha256: String,
    pub(super) ca_pem: String,
    log: Arc<Mutex<FixtureLog>>,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

#[derive(Default)]
struct FixtureLog {
    connections: usize,
    requests: Vec<String>,
}

impl HttpsFixture {
    pub(super) fn start(response: String) -> Self {
        let params = rcgen::CertificateParams::new(vec!["127.0.0.1".to_owned()]).unwrap();
        let key_pair = rcgen::KeyPair::generate().unwrap();
        let cert = params.self_signed(&key_pair).unwrap();
        let pin_sha256 = crate::tls::fingerprint::compute_fingerprint(cert.der());
        let ca_pem = cert.pem();
        let config = rustls::ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(
                vec![cert.der().clone()],
                rustls::pki_types::PrivateKeyDer::Pkcs8(
                    rustls::pki_types::PrivatePkcs8KeyDer::from(key_pair.serialize_der()),
                ),
            )
            .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("https://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let log = Arc::new(Mutex::new(FixtureLog::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let handle = {
            let (log, stop, config) = (Arc::clone(&log), Arc::clone(&stop), Arc::new(config));
            std::thread::spawn(move || accept_loop(&listener, &config, &response, &log, &stop))
        };
        Self { url, pin_sha256, ca_pem, log, stop, handle: Some(handle) }
    }

    pub(super) fn connections(&self) -> usize {
        self.log.lock().unwrap().connections
    }

    pub(super) fn requests(&self) -> Vec<String> {
        self.log.lock().unwrap().requests.clone()
    }
}

impl Drop for HttpsFixture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn accept_loop(
    listener: &TcpListener,
    config: &Arc<rustls::ServerConfig>,
    response: &str,
    log: &Mutex<FixtureLog>,
    stop: &AtomicBool,
) {
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((tcp, _)) => {
                log.lock().unwrap().connections += 1;
                serve_one(tcp, config, response, log);
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(_) => return,
        }
    }
}

/// Serve one request; a failed handshake or read just ends the connection.
fn serve_one(
    tcp: std::net::TcpStream,
    config: &Arc<rustls::ServerConfig>,
    response: &str,
    log: &Mutex<FixtureLog>,
) {
    if tcp.set_nonblocking(false).is_err()
        || tcp.set_read_timeout(Some(Duration::from_secs(5))).is_err()
    {
        return;
    }
    let Ok(connection) = rustls::ServerConnection::new(Arc::clone(config)) else {
        return;
    };
    let mut stream = rustls::StreamOwned::new(connection, tcp);
    let mut head = Vec::new();
    let mut byte = [0_u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        match stream.read(&mut byte) {
            Ok(1) => head.push(byte[0]),
            _ => return,
        }
    }
    let line = String::from_utf8_lossy(&head);
    let request: Vec<&str> = line.split_whitespace().take(2).collect();
    log.lock().unwrap().requests.push(request.join(" "));
    let _ = stream.write_all(response.as_bytes());
    stream.conn.send_close_notify();
    let _ = stream.flush();
}

/// The response the fixture sends when only the probe's arrival matters.
pub(super) const NOT_FOUND: &str =
    "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
```

   `compute_fingerprint` takes `&[u8]` (`src/tls/fingerprint.rs`), and `cert.der()` returns
   `&CertificateDer<'static>` (rcgen 0.14), which derefs to `&[u8]`.

2. Add to `mod_tests.rs` (import `HttpsFixture`, `NOT_FOUND` from `super::test_helpers`):

```rust
const WRONG_PIN: &str = "sha256//AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";

/// A custom CA is selected ahead of any pin, so its probe can never change
/// trust: the cached connect must not contact the server (ADR 0141).
#[tokio::test]
async fn cached_https_custom_ca_skips_probe() {
    let fixture = HttpsFixture::start(NOT_FOUND.to_owned());
    let tmp = tempfile::TempDir::new().unwrap();
    let ca_path = tmp.path().join("ca.pem");
    std::fs::write(&ca_path, &fixture.ca_pem).unwrap();
    let extra = format!("{CACHED_SERVER}\ntls_ca_cert = {:?}", ca_path.display().to_string());
    let config_path = write_config(&tmp, &fixture.url, &extra);

    let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;

    assert!(result.is_ok(), "cached custom-CA connect failed: {:?}", result.err());
    assert_eq!(fixture.connections(), 0, "custom-CA cached connect sent a probe");
}

/// A pinned HTTPS endpoint keeps the probe: one `HEAD /`, and a redirect is
/// not followed, so a prompt can only describe the configured endpoint.
#[tokio::test]
async fn cached_https_pinned_probes_without_following_redirects() {
    let target = HttpsFixture::start(NOT_FOUND.to_owned());
    let redirect = format!(
        "HTTP/1.1 301 Moved Permanently\r\nLocation: {}/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        target.url
    );
    let fixture = HttpsFixture::start(redirect);
    let tmp = tempfile::TempDir::new().unwrap();
    let extra = format!("{CACHED_SERVER}\ntls_pin_sha256 = \"{}\"", fixture.pin_sha256);
    let config_path = write_config(&tmp, &fixture.url, &extra);

    let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;

    assert!(result.is_ok(), "cached pinned connect failed: {:?}", result.err());
    assert_eq!(fixture.requests(), ["HEAD /"]);
    assert_eq!(target.connections(), 0, "probe followed the redirect");
}

/// A rotated leaf under a saved pin reaches the rotation prompt from the
/// probe; with no terminal the prompt declines.
#[tokio::test]
async fn cached_https_rotated_pin_reaches_rotation_prompt() {
    let fixture = HttpsFixture::start(NOT_FOUND.to_owned());
    let tmp = tempfile::TempDir::new().unwrap();
    let extra = format!("{CACHED_SERVER}\ntls_pin_sha256 = \"{WRONG_PIN}\"");
    let config_path = write_config(&tmp, &fixture.url, &extra);

    let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;

    assert!(
        matches!(&result, Err(BzrError::Config(msg)) if msg.contains("certificate rotation rejected")),
        "expected the rotation refusal, got {:?}",
        result.err()
    );
    assert!(fixture.requests().is_empty(), "a request passed the rotated pin");
}

/// An untrusted certificate under default trust reaches the first-use prompt
/// from the probe; with no terminal the prompt declines.
#[tokio::test]
async fn cached_https_default_trust_reaches_first_use_prompt() {
    let fixture = HttpsFixture::start(NOT_FOUND.to_owned());
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config(&tmp, &fixture.url, CACHED_SERVER);

    let result = super::connect_and_configure(&ctx_at(&config_path, None)).await;

    assert!(
        matches!(&result, Err(BzrError::Config(msg)) if msg.contains("TLS certificate not trusted")),
        "expected the first-use refusal, got {:?}",
        result.err()
    );
    assert!(fixture.requests().is_empty(), "a request passed an untrusted certificate");
}
```

   `BzrError::config(...)` builds `BzrError::Config(String)` (`src/error.rs`). Run
   `make test-one T=cached_https < /dev/null`: 4 passed.

3. Bite check: temporarily make `cached_probe_can_decide_trust` return `true` for custom CA;
   `cached_https_custom_ca_skips_probe` fails; then make it return `false` for pins; the pinned
   and rotated tests fail. Restore. Commit `test(connection): cover cached HTTPS probe policy`.

## Task 3: functional request sequence

**Verification**

- Contract: real-server request sequence for cached saved profiles. Mode: focused-test. Phase
  `02c-tls-inline.sh` tests `saved-tls-pin-probes-cached-endpoint`,
  `saved-tls-ca-cert-skips-cached-probe`, `saved-tls-rotated-pin-refused-before-command`;
  red on main: the custom-CA test sees `HEAD /`; green:
  `PATH=<docker-first> make functional-test < /dev/null`.

Steps:

1. `tls-proxy.py`: accept an optional sixth argument `<request_log>`; usage string and docstring
   name it. Add `import threading`, a module `_LOG_LOCK = threading.Lock()`, and

```python
def _record_request(log_path, method, path):
    with _LOG_LOCK, open(log_path, "a", encoding="utf-8") as log:
        log.write(f"{method} {path}\n")
```

   `_make_handler(backend_host, backend_port, request_log)` calls
   `_record_request(request_log, method, self.path)` first in `_forward` when `request_log` is
   not `None`. `main` accepts `len(sys.argv) in (6, 7)` and passes `sys.argv[6]` or `None`.

2. `lib.sh`: declare `TLS_REQUEST_LOG=""` with the other TLS globals; in `tls_fixture_start`
   set `TLS_REQUEST_LOG="$TLS_FIXTURE_DIR/requests.log"` after the directory is prepared and pass
   it as the proxy's sixth argument; `_tls_cleanup` resets it to `""`. Update the globals
   comment to list `TLS_REQUEST_LOG`.

3. `02c-tls-inline.sh`, after `saved-tls-pin-preserves-warmed-config` and before the
   wrong-DNS-name fixture restart, add:

```bash
# Cached probe policy (ADR 0141): the proxy logs each request it forwards.
test_begin "saved-tls-pin-probes-cached-endpoint" "cached pinned server probes before the command"
: >"$TLS_REQUEST_LOG"
run_bzr --config "$_tls_pin_config" --server pinned server info </dev/null
if assert_success && assert_json_exists '.version'; then
    if [[ $(head -n 1 "$TLS_REQUEST_LOG") == "HEAD /" ]] && grep -q '^GET ' "$TLS_REQUEST_LOG"; then
        test_pass
    else
        test_fail "expected HEAD / before the command's requests"
    fi
fi

_tls_ca_config="${TLS_FIXTURE_DIR}/saved-ca.toml"
test_begin "saved-tls-ca-cert-skips-cached-probe" "cached custom-CA server skips the probe"
run_bzr --config "$_tls_ca_config" config set-server ca --url "$TLS_URL" --tls-ca-cert "$TLS_CA_CERT"
if assert_success; then
    run_bzr --config "$_tls_ca_config" --server ca server info </dev/null
    if assert_success; then
        : >"$TLS_REQUEST_LOG"
        run_bzr --config "$_tls_ca_config" --server ca server info </dev/null
        if assert_success && assert_json_exists '.version'; then
            if grep -q '^HEAD ' "$TLS_REQUEST_LOG"; then
                test_fail "cached custom-CA server sent a HEAD probe"
            elif ! grep -q '^GET ' "$TLS_REQUEST_LOG"; then
                test_fail "request log recorded no command request"
            else
                test_pass
            fi
        fi
    fi
fi

test_begin "saved-tls-rotated-pin-refused-before-command" "rotated pin is refused before any request"
_tls_rotated_config="${TLS_FIXTURE_DIR}/saved-pin-rotated.toml"
sed 's|^tls_pin_sha256 = .*|tls_pin_sha256 = "sha256//AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="|' \
    "$_tls_pin_config" >"$_tls_rotated_config"
chmod 600 "$_tls_rotated_config"
: >"$TLS_REQUEST_LOG"
run_bzr --config "$_tls_rotated_config" --server pinned server info </dev/null
if assert_failure && assert_stderr_contains 'certificate rotation rejected'; then
    if [[ -s $TLS_REQUEST_LOG ]]; then
        test_fail "a request passed the rotated pin: $(tr '\n' ' ' <"$TLS_REQUEST_LOG")"
    else
        test_pass
    fi
fi
```

   Confirm the saved pin line format first with `grep '^tls_pin_sha256' "$_tls_pin_config"` in a
   scratch run; the `sed` must change it (the rotated test fails otherwise because the good pin
   succeeds).

4. `make lint` (includes `check-shell` and `check-functional-test-ids`), then
   `PATH=<docker-first> make functional-test-all < /dev/null`. Commit
   `test(functional): assert cached TLS probe request sequence`.

## Deferrals

None.
