# Drop unused request copies from the shared send path (#1033)

Plan: [2026-12-08-transport-builder-clones-1033](../plans/2026-12-08-transport-builder-clones-1033.md).
Governing decisions, unchanged: [ADR 0147](../../adr/0147-shared-http-transport-policy.md)
(one shared retry loop) and [ADR 0153](../../adr/0153-xmlrpc-replay-safety-by-method-name.md)
(the loop takes `safe: bool`). No new ADR: no decision here has a viable alternative that
changes behaviour.

## Problem

The issue cites `eec3c7d9`, which predates #1052 and #1027. Re-located at main `d6094350`:

1. **Method probe.** `send_with_retries` (`src/client/transport.rs:129-132`) runs
   `builder.try_clone()` and `build()` on the copy only to read the HTTP method, on every REST
   call, whatever the retry budget.
2. **Loop copy.** `send_with_retry_budget` (`src/http.rs:263`) clones the builder before every
   attempt, including the last permitted one, so a budget of 0 (the default) still copies once.
   REST and XML-RPC both use this loop.
3. **Alternate-auth copy.** `send_raw` (`src/client/transport.rs:155`) already clones only when
   an alternate key is present, which `send_read_with_diagnostic_label` sets only for
   `PreparedAuth::QueryParam` with the client opt-in and `send_with_retries` keeps only for
   GET/HEAD. The issue's third clone is gone; this change leaves it alone.

**What a copy costs (measured).** A throwaway test at `d6094350` cloned a 1 MiB `.body(Vec)`
POST and a `.json(..)` POST with `RequestBuilder::try_clone`, built both, and compared buffer
addresses: body bytes were shared in both cases (`body_shared=true json_body_shared=true`), the
URL string was not (`url_shared=false`). reqwest 0.12.28 stores a buffered body as `Bytes`
(`Inner::Reusable`, `async_impl/body.rs:153-155`), whose clone is a reference count. So the
issue's "body bytes cloned" claim is false: each copy costs a `Url` string, a `HeaderMap`, and
the builder's other fields, not the payload.

## Scope

Ownership: no transition. `src/http.rs` keeps the retry loop; `src/client/transport.rs` keeps
REST method classification and alternate-auth.

1. **Method read** [criterion 1]. `send_with_retries` splits the builder once with
   `RequestBuilder::build_split`, reads `Request::method`, and reassembles with
   `RequestBuilder::from_parts` (the pattern `apply_alternate_auth` already uses). A builder
   that cannot build returns its `reqwest::Error` as `BzrError::Http` immediately, with the
   same `without_url` redaction `send_once` applies under a diagnostic label. Today that error
   surfaces from the single send the loop makes for an uncloneable builder; nothing else runs.
   Classification shifts for one case: an uncloneable body (no bzr call site sends one) used to
   leave the method unknown, hence unsafe and alternate-ineligible; now its real method is read,
   so an uncloneable GET counts as safe and eligible. Outcomes do not change, because the loop
   and `send_raw` each still need a clone to replay and fall back to one send without it.
   The replay comment's "undeterminable method" sentence becomes "a builder that cannot build
   fails before the loop".
2. **Final attempt moves** [criterion 2]. In `send_with_retry_budget`, once `retries` reaches
   `retry_max` the loop passes `builder` itself to `attempt` and returns its result. Earlier
   attempts clone as today; an uncloneable builder still gets exactly one attempt.
3. **Alternate-auth** [criterion 3]. No change; tests pin the gate.
4. **Semantics** [criterion 6]. `safe`, alternate eligibility, retry classification,
   `Retry-After`, backoff, status checking and the XML-RPC caller are unchanged.

Effect: budget 0 makes no copy; budget N > 0 makes one copy per non-final attempt actually
made (at most N). A known-read QueryParam request with the opt-in adds at most one copy per
attempt for the 401 alternate (unchanged).

## Failure model

1. **Actors and deployments** — an operator running `bzr` against a Bugzilla server, any API
   mode, any auth variant, any `--retry` value.
2. **Invariants and assets** — the replay contract (ADR 0147, 0153): which requests retry and
   how often; the once-per-request alternate-auth fallback (ADR 0139); diagnostic-label URL
   redaction.
3. **Accepted failure classes** — a non-final attempt still clones: replay needs an unsent
   copy, and reqwest offers none cheaper. An unsafe request with budget > 0 still clones for
   its first attempt because a connect error may retry it. Both are bounded by the budget.
4. **Covered elsewhere** — retry policy (#1012), auth policy (#1016), transport architecture
   (#1002); all closed.

## Success

- With budget 0 the one attempt sends the caller's builder, not a copy; with budget N > 0 the
  (N+1)th attempt, when reached, sends the caller's builder.
- REST sends read the method without cloning the builder.
- For each auth variant (none, header, query parameter with and without the alternate opt-in,
  bearer, login token), budget 0 and 1, GET and POST: request counts and outcomes match today.
- An uncloneable body is sent once regardless of budget; a builder that cannot build fails
  without sending.

## Validation

- `focused-test`: final-attempt move, observed as the attempt's URL buffer address equalling
  the caller's (`src/http_tests.rs`). Red at `d6094350`: budget 0 sees a copy.
- `focused-test`: uncloneable body sends once with budget 2 (`src/http_tests.rs`).
- `focused-test`: auth-variant × budget × method request counts (`src/client/transport_tests.rs`);
  passes before and after (preservation).
- `focused-test`: unbuildable builder (a host-less URL, whose reqwest error carries the URL)
  returns `BzrError::Http` with no request sent, its URL kept without a label and dropped under
  one (`src/client/transport_tests.rs`; preservation).
- Existing `rest_alternate_eligibility_keeps_a_non_replayable_request_single_send` pins the
  uncloneable REST GET with the alternate opt-in and budget 1 at one request.
- `task-test-not-applicable`: removing the method-probe copy. The copy is dropped unsent, so
  no executable observation distinguishes its presence; the preserved behaviour is covered by
  the tests above and the existing alternate-eligibility tests.
- Guardrails: `make lint`, `make test`, `make functional-test-all`.
