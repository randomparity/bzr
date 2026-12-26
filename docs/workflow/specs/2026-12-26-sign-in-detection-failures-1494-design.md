# Server failures during sign-in detection

Issue: [#1494](https://github.com/randomparity/bzr/issues/1494).
Decision: [ADR 0275](../../adr/0275-sign-in-detection-failures.md) (order of outcomes, exit codes).

## Problem

`probe_whoami` and `probe_valid_login` turn every unsuccessful status (except 404 from `whoami`)
into `AuthRejected`, so an outage or a wrong URL ends in `BzrError::Auth`, exit 9.

## Design

The changes are in `src/client/auth/`, with one check in `src/tls/error.rs`; `mod.rs` keeps
choosing the final error.

- One `ProbeOutcome` enum replaces the two equal enums `WhoamiOutcome` and `ValidLoginOutcome`.
  New variant: `ServerFailure` (probe name, status, `Retry-After`), for the statuses of
  `http::is_retryable_status` (429, 5xx). `valid_login` now also reports `NotFound`.
- `ProbeFailures` collects what the unsuccessful probes of one detection reported. Its `record`
  returns the method on success and a `ProbeStop` for the two outcomes that end the chain
  (ADR 0068 refusal, transport error). Its `into_error` applies the order of ADR 0275.
- The probe order and the requests do not change.
- `tls::refuses_certificate` decides, only after a server failure, whether a later connection error
  refused the certificate, pin or issuer. It takes the matches of the existing check and leaves
  out the typed errors that prove an early end of the handshake. Other callers keep the old check.

The error is `BzrError::HttpStatus`, so exit code, `status`, `kind`, `retry_after_secs`,
`transient` and `retryable` come from the existing code. Persisting needs no change: the
connection layer saves only after `Ok`.

The decision table in `mod.rs` and the Authentication section of `docs/bzr-cli.md` follow. That
section also names a wrong verification endpoint: the code uses `rest/user`, not
`rest/bug?limit=1`.

## Failure model

- **Actors and deployments:** a local user or a CI job runs bzr with an API key against a Bugzilla
  server, possibly behind a proxy that answers 429, 5xx or 404 itself.
- **Invariants:** a refused key exits 9. The API key, the login and the server URL's query stay out
  of the new messages. A failed detection saves no sign-in method, API mode or server version. (A
  certificate pin that the user accepts at the prompt is saved before detection.)
- **Accepted:** a server that always fails one probe reports a bad key as a server error (operator
  decision). A proxy that answers an outage with 403 or 200 is still read as a refusal or an
  unreadable reply: bzr cannot tell them apart. So is a Bugzilla internal error, which stock
  Bugzilla sends as 400. An oversized `rest/whoami` reply still ends detection with exit 16,
  whatever its status (ADR 0068).
- **Covered elsewhere:** retries, wrong key versus wrong email — issue non-goals. The bug adjacency
  credential check and a failed version probe that selects XML-RPC — operator.

Threat model: the existing boundary is the server's reply to a sign-in probe; none is added or
widened. The server is untrusted until TLS verification, and its status now selects between two
errors. Controls: fixed message text, numeric `Retry-After` only, and certificate errors, pin
refusals and issuer refusals before all others, so trust prompts work as before. Out of scope: a
hostile server can choose the error that bzr shows, as before.

## Success

1. The issue's four stub cases give: refused key exit 9; `whoami` 404 with 503 elsewhere exit 5,
   status 503; everything 404 with an email exit 5, status 404; everything 503 exit 5, status 503.
2. 401, 403 and 400 with code 306 from either endpoint, `result: false` and id 0 exit 9.
3. With a server failure on one probe, a later success still signs in; a refusal elsewhere gives
   the server failure, whichever came first. A `rest/whoami` 503
   whose body is cut off is reported as a 503 and ends detection.
4. 429 or 503 with `Retry-After: 12` gives `retry_after_secs` 12 and `transient` true.
5. After a failed detection without a trust prompt the config file has the same bytes, also with
   an older saved method.
6. After a 503, an unknown issuer, a wrong host name, an expired certificate, a wrong pin and a
   changed issuer give that error; a closed, reset or alerted handshake gives the 503. Both with
   and without `--no-input`.
7. On Bugzilla 5.0, 5.2 and 5.3: a bad key exits 9, an injected 503 exits 5, a wrong path exits 5.
