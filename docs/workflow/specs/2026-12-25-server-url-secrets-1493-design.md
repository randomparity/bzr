# Server URL secrets: certificate request, doubled schemes, queries

Issue: [#1493](https://github.com/randomparity/bzr/issues/1493).
Decision: [ADR 0273](../../adr/0273-server-url-secrets.md).

## Problem

1. `probe_server_cert` sends the full server URL to a server whose certificate is not trusted yet.
2. `login_span` misses the login in `https://https://user:password@host`.
3. `config show`, `set-server` and request errors print the query and fragment of a server URL.

## Design

All rules stay in `src/server_url.rs`.

- `certificate_request(base)` returns the origin when the URL parses and has a scheme/host/port
  origin, else the text unchanged; the client rejects such text without sending anything.
- `login_span(base)` searches the host part. If that has no login and the URL has a host, it moves to
  the next host part (ADR 0273) and repeats. `without_login` removes spans until none is left.
- `sendable(base)` changes requests, so it removes only a login in the first host part, as now.
- `for_display(base)` is `without_login` plus `?...` and `#...`. It replaces `without_login` in
  every caller that prints a base URL, except `bug_web_url`.
- `base_diagnostic(base)` returns origin, path and the two marks of a server URL, without logins.
- `endpoint(base, suffix)`, which builds every API request URL, remembers `base_diagnostic(base)` and
  `/...` if output must hide a part of the parsed path, query or fragment of `base`. An ordinary
  login does not count, because the client sends it as a header.
- `request_display(url)` serves HTTP error text, and `diagnostic_display(url)` serves logs and
  response errors. Both return the remembered text if there is one, whatever `url` is, because a
  redirect target can repeat the hidden part anywhere. Otherwise the first returns the URL without
  a login, and the second its origin and path.
- `error_for(base, error)` puts the displayed base URL into an error of the two TLS probes. The
  text for the certificate request keeps the path that it has today.

| Caller | Change |
| --- | --- |
| `probe_server_cert` | `certificate_request`; error through `error_for` |
| `probe_tls` | request unchanged; error through `error_for` |
| `ConfigResult::configured`, `ServerDisplayInfo`, `set-server` text, `extract_hostname` fallback, "no certificate captured" | `for_display` |
| `format_http_error` | `request_display` |
| `safe_base_url` in `src/client/mod.rs`, `server_label` in `capability.rs` | `base_diagnostic` |

The charter's surface does not name six files that its criteria need. Criterion 3:
`connection/tls_trust.rs`, because `probe_tls` requests the bare server URL and its query would look
like bzr's own; `src/client/mod.rs` and `capability.rs`, because they print the server URL, and
`src/http.rs`, which owns the type that they print. `src/bugzilla_auth.rs` owns the dispatch guard
that clears the remembered base. Criterion
1: phase 02c, the only one with a TLS server. No schema changes: `url` stays a string without a
description. No ownership moves.

## Failure model

- **Actors and deployments:** a local user or a CI job runs bzr with a stored profile, an imported
  bugzillarc file or `--server-url`; an attacker can answer in place of the server with an
  untrusted certificate.
- **Invariants:** nothing from the URL except scheme, host and port reaches a server before its
  certificate is trusted, unless the profile sets `--tls-insecure`. The logins, queries and fragments that the rules above
  recognize reach no output of the callers above. API requests, URL matching and saved bytes do
  not change. Output for a URL without these parts does not change.
- **Accepted:** the limits in ADR 0273 Consequences. A plain `http://` server has no certificate
  to check. A secret in the installation path is printed. Text that a server sends back is printed
  in errors and `-vvv` logs, also when it repeats the request address with a hidden part. Hiding it
  would also hide Bugzilla messages (operator decision).
- **Covered elsewhere:** exclusions of #1493 (operator); API keys in bzr's own query
  (`redact_api_key`).

Threat model: this narrows two existing boundaries and adds none. To the network: an unverified
server gets only the origin (control: `certificate_request`). To terminals, CI logs and pasted
reports: `for_display` and its two variants; saving a login is refused by `refuse_login`. Out of
scope: someone who can read the config file or bzr's arguments.

## Success

1. A local TLS server with a self-signed certificate gets `HEAD /` without an `Authorization`
   header, path or query from `probe_server_cert`. The returned fingerprint is that server's. A
   client that pins this certificate then sends the login. The binary's untrusted-certificate path
   sends `HEAD /` to the functional TLS proxy.
2. `set-server`, `update-server` (also `--dry-run`) and `import-bugzillarc` refuse doubled schemes
   with a login: exit 7, no part of the login in the output, config unchanged. A stored one is
   never printed by `config show`, request errors, `bug view --web` or trace logs.
3. For `?token=value#part`, the same commands print `?...#...` and never the content, except the
   web link. Request errors and logs for such a URL, or one with a login in its path, print `/...`
   after it. With only an ordinary login, they keep the endpoint and the search terms. Saved bytes
   and request URLs are unchanged.
4. Every base in `tests/fixtures/server_urls.json` without a login, query or fragment is displayed
   as today. For an ordinary server, request errors keep bzr's own query, and logs and response
   errors show origin and path without a mark.
5. `stored_server_login_is_sent_but_never_printed` asserts the exit code of each command.
