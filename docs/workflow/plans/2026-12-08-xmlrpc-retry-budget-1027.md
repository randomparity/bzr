# XML-RPC retry budget (#1027) — implementation plan

Goal: `--retry` reaches XML-RPC calls through the shared loop, replaying only read methods,
per [the spec](../specs/2026-12-08-xmlrpc-retry-budget-1027-design.md) and
[ADR 0153](../../adr/0153-xmlrpc-replay-safety-by-method-name.md).

Architecture: `crate::http::send_with_retry_budget` takes `safe: bool`; REST derives it from
`Method::is_safe`, `XmlRpcClient::send_call` from a closed read-method allow-list, and a strict
call keeps its direct single send outside the loop (ADR 0147). `BugzillaClient::new` hands its `retry_max` to the XML-RPC client.
Tech stack: Rust 1.89, reqwest, tokio, wiremock; bash + python3 for the functional phase.

Expected implementation size: 200–260 changed lines (M) — about 40 lines of production code
across three files, 120–150 of unit tests, 50–60 of functional phase and proxy, 10 of docs.

## Global Constraints

- MSRV 1.89.0 (`rust-toolchain.toml`); no new dependency.
- Clippy pedantic `-D warnings`; `unwrap_used` denied outside `*_tests.rs`.
- Unit tests in sibling `*_tests.rs` files (`make check-test-layout`).
- Never bare `cargo test`; run every `make test*` with `< /dev/null`.
- Do not touch `src/xmlrpc/resources/bug.rs` (parallel owner) or `docs/adr/README.md`.
- Commit subjects: Conventional Commits, scope `client` for product changes.

## File map

| File | Today | After |
| --- | --- | --- |
| `src/http.rs` | loop takes `method: Option<&Method>` | loop takes `safe: bool` |
| `src/http_tests.rs` | `count_attempts(builder, method, n)` | `count_attempts(builder, safe, n)` |
| `src/client/transport.rs` | passes `method.as_ref()` | passes `method.as_ref().is_some_and(Method::is_safe)` |
| `src/xmlrpc/protocol/client.rs` | one `send()` | `retry_max`, `set_retry_max`, `READ_ONLY_METHODS`, loop |
| `src/xmlrpc/protocol/client_tests.rs` | — | read/write/strict/zero-budget tests |
| `src/client/mod.rs` | xmlrpc built without budget | `xmlrpc.set_retry_max(retry_max)`; test setter forwards |
| `src/client/resources/group_tests.rs` | — | wiring test through `BugzillaClientConfig` |
| `docs/bzr-cli.md` | "XML-RPC calls bypass that loop" | XML-RPC replay rules |
| `tests/functional/retry-status-proxy.py` | matches HTTP method + path | optional XML-RPC `methodName` + read/write |
| `tests/functional/phases/17c-safe-status-retries.sh` | REST cases | + XML-RPC read and write cases |

No caller migration beyond `send_with_retries` (the loop's only caller).

## Task 1 — XML-RPC calls run under the shared loop

**Verification**

- Read replay. Mode: focused-test. `xmlrpc_read_methods_retry_a_transient_status` in
  `client_tests.rs`; red today: 1 request, `HttpStatus 503`; green:
  `make test-one T=xmlrpc_read_methods_retry < /dev/null`.
- Write no-replay. Mode: focused-test. `xmlrpc_write_methods_are_not_replayed_after_a_status`;
  passes today and must stay green (guards criterion 2); bite check: temporarily make `safe`
  `true` and observe 2 requests. Green: `make test-one T=xmlrpc_write_methods < /dev/null`.
- Strict single attempt. Mode: focused-test. `xmlrpc_strict_call_ignores_the_retry_budget`;
  bite check: route the strict branch through the loop with `self.retry_max` and observe 2
  requests.
- Zero budget. Mode: focused-test. `xmlrpc_read_without_budget_sends_once`.
- Client wiring. Mode: focused-test. `xmlrpc_get_group_honors_configured_retry_budget` in
  `group_tests.rs`; red today: `HttpStatus 503`; green:
  `make test-one T=xmlrpc_get_group_honors < /dev/null`.
- Loop input. Mode: focused-test. Existing `retry_budget_*` tests in `http_tests.rs`, migrated
  to `safe: bool`: `make test-one T=retry_budget < /dev/null`.
- REST unchanged. Mode: focused-test. `make test-one T=transport < /dev/null` stays green.
- Docs. Mode: task-test-not-applicable — `docs/bzr-cli.md` prose has no executable consumer
  beyond flag-drift, which this change does not affect (no flag added).

Steps:

1. Write the tests. In `client_tests.rs` add:

```rust
const READ_METHODS: [&str; 6] = ["Bug.attachments", "Bug.comments", "Bug.get", "Bug.search",
    "Bugzilla.extensions", "Group.get"];
const WRITE_METHODS: [&str; 6] = ["Bug.update_tags", "Component.update",
    "ExternalBugs.add_external_bug", "User.create", "User.login", "User.logout"];

async fn transient_then_ok(failures: u64) -> MockServer {
    let mock = MockServer::start().await;
    Mock::given(method("POST")).and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(503).insert_header("Retry-After", "0"))
        .up_to_n_times(failures).mount(&mock).await;
    Mock::given(method("POST")).and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(200)
            .set_body_string(crate::test_helpers::xmlrpc_bug_response(42, "retried")))
        .mount(&mock).await;
    mock
}

fn budgeted_client(uri: &str, retry_max: u32) -> XmlRpcClient {
    let mut client = XmlRpcClient::new(test_http_client(), uri, None);
    client.set_retry_max(retry_max);
    client
}
```

   Tests: for each read method, `transient_then_ok(1)` + budget 1 → `call` is `Ok`, 2
   requests. For each write method, `transient_then_ok(1)` + budget 1 → `Err(HttpStatus
   { status: 503, .. })`, 1 request. `call_strict("Bug.get")` with budget 1 → `HttpStatus 503`,
   1 request. `call("Bug.get")` with budget 0 → `HttpStatus 503`, 1 request. In
   `group_tests.rs`, build `BugzillaClient::new(BugzillaClientConfig { api_mode:
   ApiMode::XmlRpc, retry_max: 1, .. })` (copy the existing XmlRpc config literal at
   `group_tests.rs:408`), mount a one-shot 503 then `xmlrpc_group_response(1, "admin",
   "Administrators")`, assert `get_group("admin")` is `Ok` and 2 POSTs.
2. Run the focused commands; confirm reds (`set_retry_max` unresolved first — compile error;
   after adding a stub setter, read/wiring tests fail with 1 request).
3. `src/http.rs`: replace the `method` parameter with `safe: bool`, delete the
   `let safe = method.is_some_and(...)` line, and rewrite the doc: a 429/5xx or read timeout
   is retried only when the caller says replay is `safe`; REST derives it from
   `Method::is_safe`, XML-RPC from its method name (ADR 0153).
4. `src/client/transport.rs` `send_with_retries`: pass
   `method.as_ref().is_some_and(Method::is_safe)`; keep the existing comment.
5. `src/xmlrpc/protocol/client.rs`: add `retry_max: u32` (0 in `new`), `pub(crate) fn
   set_retry_max(&mut self, retry_max: u32)`, the `READ_ONLY_METHODS` constant, and in
   `send_call` replace the single send with:

```rust
let request = self.http.post(&url).header("Content-Type", "text/xml").body(body);
// Strict callers stay outside the loop (ADR 0147); only a read is replayed (ADR 0153).
let resp = if require_success {
    send_logged(request).await?
} else {
    let safe = READ_ONLY_METHODS.contains(&method);
    crate::http::send_with_retry_budget(request, safe, self.retry_max, send_logged).await?
};
```

   with a private free function

```rust
async fn send_logged(request: reqwest::RequestBuilder) -> Result<reqwest::Response> {
    let resp = request.send().await?;
    tracing::debug!(url = crate::http::safe_url(resp.url()), status = %resp.status(),
        "XML-RPC response");
    Ok(resp)
}
```

   (if the 1.89 compiler rejects the fn item as `AsyncFnMut`, pass
   `async |request| send_logged(request).await`).

6. `src/client/mod.rs`: `let mut xmlrpc = XmlRpcClient::new(..); xmlrpc.set_retry_max(retry_max);`
   and `self.xmlrpc.set_retry_max(n);` in the test-only `set_retry_max`.
7. `src/http_tests.rs`: `count_attempts(builder, safe: bool, retry_max)`; GET cases pass `true`;
   the unsafe-503 test sends one POST with `false`; the connect-error test passes `false`.
8. `docs/bzr-cli.md`: `--retry` row and the paragraph after the flag table state that, in any
   API mode, XML-RPC read methods (`Bug.get`, `Bug.search`, `Bug.comments`, `Bug.attachments`,
   `Group.get`, `Bugzilla.extensions`) retry like REST GET; other XML-RPC methods retry only
   connect failures; strict lookups never retry; the Hybrid search fallback's retries stay
   inside its 8-second cap, after which the empty REST result is returned with a warning.
9. Green: the focused commands above, then `make lint`; commit
   `fix(client): honor --retry for XML-RPC read calls`.

## Task 2 — functional XML-RPC replay cases

**Verification**

- XML-RPC read recovers. Mode: focused-test. phase test
  `credentialless-xmlrpc-get-recovers-after-429`: exit 0, proxy counts two 2xx `Bug.get`.
  Red on Task-1-less code: exit 5. Green: `make functional-test` (default version).
- XML-RPC write not replayed. Mode: focused-test. `xmlrpc-tag-429-does-not-replay`: exit 5,
  counts one 2xx `Bug.update_tags`, tag present afterwards, then removed.
- Proxy. Mode: focused-test — exercised only by those two cases and the three REST cases
  staying green.

Steps:

1. `retry-status-proxy.py`: optional `sys.argv[6]` XML-RPC method name and `sys.argv[7]`
   `read|write`. A request matches when method and path match and, if a name is given, the body
   contains `<methodName>NAME</methodName>`. Success for XML-RPC is a 2xx without `<fault>`;
   JSON keeps the `error` check. Inject first-only for `GET` or `read`, always otherwise.
2. `17c-safe-status-retries.sh`: add `XMLRPC_GET` (anonymous `--api xmlrpc --retry 1 bug view
   "$BUG1"`, expect exit 0 and 2 counts) and `XMLRPC_TAG` (keyed `bug tag "$BUG1" --add
   "$marker"`, expect exit 5 with a 429 error on stderr, 1 count, the tag visible through
   `run_bzr --api xmlrpc bug view "$BUG1" --fields tags`, then removed).
3. `make check-shell`, `make check-functional-test-ids`, `make functional-test-all`; commit
   `test(functional): cover XML-RPC retry replay rules`.
