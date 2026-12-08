# Skip the cached TLS probe where it cannot change trust

## Problem

On a fully cached named server, `connect_and_configure` calls `probe_cached_connection` before
building the client. The probe sends `HEAD <base_url>` with no redirects and passes any error to
`classify_and_handle_tls_failure`, which acts only on a certificate error under default trust
(first-use prompt) or a `PIN_MISMATCH`/`ISSUER_CHANGED` error from the leaf-pin verifier
(rotation prompt or hard failure). For a plain-HTTP URL or a custom-CA profile the probe can
produce neither, so its request is pure overhead. Issue
[#1092](https://github.com/randomparity/bzr/issues/1092) (parent #1032) asks to reconcile the
probe with these decisions. Decision record: [ADR 0141](../../adr/0141-skip-cached-probe-without-trust-decision.md).

Current callers of `probe_cached_connection`, both in `connection/mod.rs`:

| Cached state | Caller arm |
| --- | --- |
| auth method and API mode cached | `(Some(method), Some(mode))` |
| anonymous, API mode cached, no API key | `(None, Some(mode))` |

No other path calls it. Cold-start detection, partial-cache re-detection, login tokens, inline
`--server-url` targets and `--server-tls-pin-now` use their own flows.

## Design

Add `fn cached_probe_can_decide_trust(url: &str, tls_config: &TlsConfig) -> bool` in
`tls_trust.rs`. It returns `false` when the profile is insecure, when `ca_cert_path` is set, or
when the URL parses with scheme `http`. Otherwise it returns `true`, including for a URL that
does not parse. `probe_cached_connection` returns `Ok(None)` without a request when the predicate
is `false`, replacing its current insecure-only check. The two caller arms, the probe request,
the classification and both prompts are unchanged.

The custom-CA rule matches the verifier selection order in `src/tls/mod.rs`: a CA path wins over
a pin, and saved profiles reject the pair at load. The `url` crate lowercases the scheme, so
`HTTP://` also skips.

## Success

1. A cached `http` endpoint — anonymous or credentialed, with default trust or a saved pin —
   connects with zero probe requests.
2. A cached `https` custom-CA endpoint connects with zero probe requests.
3. A cached `https` endpoint with default trust or a leaf pin sends one `HEAD /` before the
   command's first request, and the probe does not follow a redirect. An untrusted certificate
   reaches the first-use prompt and a rotated leaf reaches the rotation prompt before any
   command request. The issuer-change arm shares the pin-verifier branch with rotation and is
   not changed.
4. Insecure profiles still skip the probe; cold-start, partial-cache, token and inline paths
   send the same requests as before.

## Failure model

1. Actors and deployments
   - A local operator or CI job running `bzr` against a saved named server.
   - Saved servers reached over `http`, `https` with default trust, a leaf pin or a custom CA.
2. Invariants and assets at stake
   - A trust prompt or issuer-change failure happens before any command request on default and
     pinned HTTPS endpoints.
   - Pin writes stay bound to the captured endpoint (ADR 0087).
   - No command is replayed after a TLS failure.
3. Accepted failure classes
   - A custom-CA handshake failure surfaces from the command's first request rather than after a
     discarded probe; the probe never acted on it, so the error and exit code are unchanged.
   - An `http` URL that redirects to `https` was never probed over TLS; the command's client
     still enforces same-origin redirects.
4. Covered elsewhere
   - Per-call trust rebuild in auth detection: no live owner; returned to the campaign as a
     follow-up candidate (adjacent note from #1091).
   - Shared HTTP transport and request replay: #1052.

## Threat model

- Boundaries. No boundary is added or widened. The probe sent bzr-chosen bytes to the configured
  URL; skipping it removes one outbound request.
- Actors. Remote peers and on-path intermediaries are untrusted; operators choose the URL and
  trust anchors in their own config.
- Controls. The command's client keeps the same verifier selection (`Verification::prepare`),
  hostname checks and redirect policy. Default and pinned HTTPS keep the probe and its
  no-redirect client, so prompts still describe the configured endpoint.
- Out of scope. Plain HTTP offers no transport authenticity before or after this change.
- Test-only request log. The functional TLS proxy appends `METHOD PATH` per request to a file in
  its mode-700 fixture directory, removed on cleanup. It drops the query string, where a
  query-parameter API key could ride, and writes no headers.

## Validation

- `focused-test`: predicate table in `tls_trust_tests.rs` (http, `HTTP://`, https default, pin,
  CA, insecure, unparseable), and a direct `probe_tls` test that a `301` is not followed.
- `focused-test`: `mod_tests.rs` cached `http` cases (default trust, saved pin, anonymous) send
  no request.
- `focused-test`: functional phase `02c-tls-inline.sh` reads a request log from
  `tls-proxy.py`. Warmed saved profiles: custom CA sends no `HEAD`; a pin sends `HEAD /` before
  the command's `GET`; a rotated pin fails with the rotation refusal and no request reaches the
  proxy; a cached default-trust profile fails with the first-use refusal after only the
  certificate-capture `HEAD /`.
