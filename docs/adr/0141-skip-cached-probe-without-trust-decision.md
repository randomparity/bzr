# ADR 0141: Skip the cached TLS probe where it cannot change trust

## Status

Accepted (2026-12-07), for #1092 under q1092-22b3da19.

## Context

A fully cached named server sends `HEAD <base_url>` before the command runs, unless the profile
is `tls_insecure`. The probe exists so a first-use (TOFU) prompt, a pin-rotation prompt or an
issuer-change failure happens before the command's first request, which may be a mutation.
`classify_and_handle_tls_failure` acts only on two inputs: a certificate error under default
trust, or a `PIN_MISMATCH`/`ISSUER_CHANGED` error that only the leaf-pin verifier emits. A plain
HTTP endpoint never performs a handshake, and a custom-CA profile selects the CA verifier before
any pin. For those endpoints every probe result is discarded and the command repeats the same
connection. Issue #1032 measured the cost as one extra round trip per command.

## Decision

Probe a cached endpoint only when its result can reach a trust decision: an `https` URL whose
profile uses default trust or a leaf pin. Skip it for an `http` URL, a custom-CA profile and,
as before, an insecure profile. A URL that does not parse keeps the probe. The predicate lives
beside the probe in `tls_trust.rs`; the connection orchestration does not change. Cold-start
detection, login-token, inline-server and `--tls-pin-now` paths do not call this probe and stay
as they are. No command is replayed after a TLS failure.

## Consequences

Cached HTTP and custom-CA commands send one request fewer. A custom-CA handshake failure now
surfaces from the command's first request, with the same error the probe used to discard. Default
and pinned HTTPS endpoints keep their prompt ordering, redirect-free probe and endpoint-bound pin
writes (ADR 0087). Auth detection still rebuilds trust per probe; that remains outside this
decision.

## Considered & rejected

- **Delete the probe and classify the command's own TLS error.** judgment: a prompt would then
  follow a failed first request, and finishing the command would need the whole command replayed,
  which the existing policy forbids.
- **Probe only pinned endpoints.** judgment: a cached default-trust endpoint that starts
  presenting an untrusted certificate would lose its first-use prompt before the command.
- **Send the probe through the command's client.** judgment: it keeps the extra round trip and
  shares connection state across roles that the #1091 design kept separate.
- **Keep probing every verified endpoint.** verified: at a1fb039e,
  `sed -n '50,62p' src/tls/mod.rs` selects the CA verifier before the pin verifier, and
  `sed -n '17,23p;180,218p' src/commands/runtime/shared/connection/tls_trust.rs` returns
  `Ok(None)` for any other error, so the probe on HTTP and custom-CA endpoints changes nothing.
