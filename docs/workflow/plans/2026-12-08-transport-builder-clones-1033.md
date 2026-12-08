# Drop unused request copies (#1033) — implementation plan

Goal: the shared send path stops copying a request no attempt or replay will use, per
[the spec](../specs/2026-12-08-transport-builder-clones-1033-design.md), with retry and auth
behaviour unchanged.

Architecture: `crate::http::send_with_retry_budget` moves the builder into the final permitted
attempt; `BugzillaClient::send_with_retries` reads the method from one `build_split` instead of
building a throwaway clone. Alternate-auth (`send_raw`) is untouched.
Tech stack: Rust 1.89, reqwest 0.12.28, tokio, wiremock.

Expected implementation size: 120–170 changed lines (M) — about 25 lines of production code in
two files, 100–140 lines of unit tests in two sibling test files.

## Global Constraints

- MSRV 1.89.0 (`rust-toolchain.toml`); no new dependency; reqwest stays `=0.12.28`.
- Clippy pedantic `-D warnings`; `unwrap_used` denied outside `*_tests.rs`.
- Unit tests in sibling `*_tests.rs` files (`make check-test-layout`).
- Never bare `cargo test`; run every `make test*` with `< /dev/null`.
- Never run a test with `GIT_DIR` or `GIT_WORK_TREE` set.
- Do not edit `docs/adr/README.md`. Commit subjects: Conventional Commits, scope `client`.

## File map

| File | Today | After |
| --- | --- | --- |
| `src/http.rs` | clones before every attempt | final attempt takes `builder` |
| `src/http_tests.rs` | budget/attempt-count tests | + move and uncloneable tests |
| `src/client/transport.rs` | `try_clone` + `build` probe | `build_split` + `from_parts`; label redaction helper |
| `src/client/transport_tests.rs` | auth and retry tests | + auth-variant table, builder-error test |

No caller migration: `send_with_retry_budget`'s signature is unchanged, so
`src/xmlrpc/protocol/client.rs` needs no edit. No obsolete path remains.

## Task 1 — final attempt moves the builder

Files: modify `src/http.rs`; test `src/http_tests.rs`.
Interfaces: consumes and keeps `send_with_retry_budget(builder: reqwest::RequestBuilder,
safe: bool, retry_max: u32, attempt: F) -> crate::error::Result<reqwest::Response>` and the
existing test helpers `always_503()` and `count_attempts(builder, safe, retry_max)`.

Verification:
- `Mode: focused-test` — final-attempt move. Tests
  `retry_budget_zero_sends_the_callers_builder_not_a_copy` and
  `retry_budget_copies_only_attempts_that_may_be_replayed`. Red before step 3: assertion
  failure, left `[false]` / `[false, false, false]`. Green:
  `make test-one T=retry_budget_ < /dev/null`.
- `Mode: focused-test` — uncloneable request sent once. Test
  `retry_budget_sends_an_uncloneable_request_once`; preservation, green before and after.

Steps:
1. Append to `src/http_tests.rs`:

```rust
/// The builder's URL buffer address — kept by a move, fresh in a `try_clone` — and the
/// builder reassembled unchanged.
fn url_address(builder: reqwest::RequestBuilder) -> (*const u8, reqwest::RequestBuilder) {
    let (client, request) = builder.build_split();
    let request = request.unwrap();
    let address = request.url().as_str().as_ptr();
    (address, reqwest::RequestBuilder::from_parts(client, request))
}

/// For each attempt, whether it sent the caller's builder rather than a copy.
async fn attempts_sending_the_original(
    builder: reqwest::RequestBuilder,
    safe: bool,
    retry_max: u32,
) -> Vec<bool> {
    let (original, builder) = url_address(builder);
    let mut sent_original = Vec::new();
    let _ = send_with_retry_budget(builder, safe, retry_max, async |request| {
        let (address, request) = url_address(request);
        sent_original.push(std::ptr::eq(address, original));
        Ok(request.send().await?)
    })
    .await;
    sent_original
}

#[tokio::test]
async fn retry_budget_zero_sends_the_callers_builder_not_a_copy() {
    let server = always_503().await;
    for (verb, safe) in [(reqwest::Method::GET, true), (reqwest::Method::POST, false)] {
        let builder = reqwest::Client::new().request(verb, server.uri());
        assert_eq!(attempts_sending_the_original(builder, safe, 0).await, [true]);
    }
}

#[tokio::test]
async fn retry_budget_copies_only_attempts_that_may_be_replayed() {
    let server = always_503().await;
    let get = reqwest::Client::new().get(server.uri());
    assert_eq!(
        attempts_sending_the_original(get, true, 2).await,
        [false, false, true]
    );
    // A 503 never replays a write, but a connect error could, so its first attempt copies.
    let post = reqwest::Client::new().post(server.uri());
    assert_eq!(attempts_sending_the_original(post, false, 2).await, [false]);
}

#[tokio::test]
async fn retry_budget_sends_an_uncloneable_request_once() {
    let server = always_503().await;
    let body = reqwest::Body::wrap(reqwest::Body::from("fixture"));
    let builder = reqwest::Client::new().get(server.uri()).body(body);
    assert!(builder.try_clone().is_none());
    let (attempts, result) = count_attempts(builder, true, 2).await;
    assert_eq!(attempts, 1);
    assert_eq!(result.unwrap().status(), 503);
}
```

2. Run `make test-one T=retry_budget_ < /dev/null`. Expect the two move tests to fail as
   stated above and every other `retry_budget_` test to pass.
3. In `src/http.rs`, replace the loop body's head so the function reads:

```rust
    let mut retries: u32 = 0;
    loop {
        // Only an attempt another may follow needs a copy to replay; the last
        // permitted attempt, the only one when the budget is 0, takes the builder.
        if retries >= retry_max {
            return attempt(builder).await;
        }
        let Some(this) = builder.try_clone() else {
            return attempt(builder).await;
        };
        match attempt(this).await {
            Ok(resp) if should_retry_status(resp.status().as_u16(), safe) => {
                // unchanged Retry-After parsing and sleep_before_retry
            }
            Err(e) if is_transient(&e, safe) => {
                sleep_before_retry(retries, None, &e.to_string()).await;
            }
            result => return result,
        }
        retries += 1;
    }
```

   The `retries < retry_max` guards leave the match arms because the early return already
   holds them; keep the `Ok` arm's existing body verbatim.
4. Run `make test-one T=retry_budget_ < /dev/null`: all pass. Run
   `make test-one T=retry < /dev/null`: all pass.
5. Commit `perf(client): move the builder into the final retry attempt`.

## Task 2 — read the REST method without a throwaway copy

Files: modify `src/client/transport.rs`; test `src/client/transport_tests.rs`.
Interfaces: consumes `RequestBuilder::build_split(self) -> (Client, reqwest::Result<Request>)`
and `RequestBuilder::from_parts(Client, Request)` (reqwest 0.12.28,
`async_impl/request.rs:491,186`); adds private `fn split_method(builder: RequestBuilder,
label: Option<&'static str>) -> Result<(Method, RequestBuilder)>` and private
`fn without_private_url(error: reqwest::Error, label: Option<&'static str>) -> reqwest::Error`.

Verification:
- `Mode: focused-test` — retry and method rules per auth variant. Test
  `retry_and_method_rules_hold_for_every_auth_variant`; preservation, green before and after.
  Alternate-auth retry at budget 0 and 1 stays covered by the existing
  `auth_fallback_query_param_to_header_on_401` and
  `rest_alternate_once_survives_an_earlier_transient_retry`.
- `Mode: focused-test` — unbuildable builder fails without sending, with label redaction.
  Test `send_returns_a_builder_error_without_sending`; preservation. Red check: replacing
  `request.map_err(..)?` with `request?` in `split_method` must fail its labelled case.
- Existing `rest_alternate_eligibility_keeps_a_non_replayable_request_single_send` pins the
  uncloneable REST GET (alternate opt-in, budget 1, 401) at one request; it must stay green.
- `Mode: task-test-not-applicable` — removing the probe copy in `send_with_retries`: the copy
  is dropped unsent, so no executable observation distinguishes its presence.
- Green: `make test-one T=transport < /dev/null` and
  `make test-one T=rest_alternate < /dev/null`.

Steps:
1. Append to `src/client/transport_tests.rs` (add `test_client_anon` to the
   `crate::client::test_helpers` import):

```rust
fn auth_variant_clients(uri: &str) -> Vec<(&'static str, BugzillaClient)> {
    let mut bearer = test_client(uri);
    bearer.auth = Some(PreparedAuth::Bearer(HeaderValue::from_static("Bearer test-key")));
    let token = BugzillaClient::new(BugzillaClientConfig {
        base_url: uri,
        credential: None,
        token: Some("login-token"),
        auth_method: None,
        api_mode: ApiMode::Rest,
        email_hint: None,
        server_name: "test",
        tls_config: &crate::tls::TlsConfig::default(),
        request_timeout: crate::http::REQUEST_TIMEOUT,
        retry_max: 0,
    })
    .unwrap();
    vec![
        ("anonymous", test_client_anon(uri)),
        ("header", test_client(uri)),
        ("query", test_client_query_param(uri)),
        ("query with alternate", test_client_with_rest_alternate(uri)),
        ("bearer", bearer),
        ("token", token),
    ]
}

#[tokio::test]
async fn retry_and_method_rules_hold_for_every_auth_variant() {
    let mock = MockServer::start().await;
    for (verb, budget, sends, recovers) in [
        (Method::GET, 0, 1, false),
        (Method::GET, 1, 2, true),
        (Method::POST, 0, 1, false),
        (Method::POST, 1, 1, false),
    ] {
        for (name, mut client) in auth_variant_clients(&mock.uri()) {
            mock.reset().await;
            Mock::given(wiremock::matchers::any())
                .respond_with(ResponseTemplate::new(503).insert_header("Retry-After", "0"))
                .up_to_n_times(1)
                .with_priority(1)
                .mount(&mock)
                .await;
            Mock::given(wiremock::matchers::any())
                .respond_with(ResponseTemplate::new(200).set_body_json(bug_ok_body()))
                .with_priority(2)
                .mount(&mock)
                .await;
            client.set_retry_max(budget);
            let request = client.http.request(verb.clone(), client.url("bug/1"));
            let result = client.send_read(client.apply_auth(request)).await;
            let case = format!("{name} {verb} budget {budget}");
            assert_eq!(result.is_ok(), recovers, "{case}");
            assert_eq!(mock.received_requests().await.unwrap().len(), sends, "{case}");
        }
    }
}

#[tokio::test]
async fn send_returns_a_builder_error_without_sending() {
    let mock = MockServer::start().await;
    let client = test_client(&mock.uri());
    // A URL with no host fails to build, and reqwest attaches the URL to that error.
    for label in [None, Some("fixture label")] {
        let builder = client.http.get("unix:/private/bug/1");
        let error = client
            .send_with_diagnostic_label(builder, label)
            .await
            .unwrap_err();
        let BzrError::Http(inner) = &error else {
            panic!("expected a transport error, got {error:?}");
        };
        assert!(inner.is_builder(), "{error:?}");
        assert_eq!(inner.url().is_some(), label.is_none(), "{error:?}");
    }
    assert!(mock.received_requests().await.unwrap().is_empty());
}
```

2. Run `make test-one T=_auth_variant < /dev/null` and
   `make test-one T=send_returns_a_builder_error < /dev/null`: both pass on the unchanged
   code (preservation baseline).
3. In `src/client/transport.rs`, replace the probe in `send_with_retries` with
   `let (method, builder) = Self::split_method(builder, label)?;`, use
   `!matches!(method, Method::GET | Method::HEAD)` and `method.is_safe()`. Keep the replay
   comment but replace its last sentence ("An undeterminable method is treated as unsafe.")
   with "A builder that cannot build fails before the loop." Add:

```rust
    /// The request's method, read from the one built request instead of a throwaway copy
    /// (#1033). A builder that cannot build fails here with the error its send would return.
    fn split_method(
        builder: RequestBuilder,
        label: Option<&'static str>,
    ) -> Result<(Method, RequestBuilder)> {
        let (client, request) = builder.build_split();
        let request = request.map_err(|error| without_private_url(error, label))?;
        Ok((request.method().clone(), RequestBuilder::from_parts(client, request)))
    }
```

   and a free function beside `strip_auth_query_param`, used by `send_once`'s `map_err` too:

```rust
/// Drop the URL from a transport error whose path a diagnostic label replaces.
fn without_private_url(error: reqwest::Error, label: Option<&'static str>) -> reqwest::Error {
    if label.is_some() {
        error.without_url()
    } else {
        error
    }
}
```

4. Run the green commands above, then `make lint`.
5. Commit `perf(client): read the REST method without cloning the request`.

## After the tasks

`make lint`, `make test < /dev/null`, and `make functional-test-all` (Docker on PATH, podman
dropped) on the assembled branch.

No deferrals.
