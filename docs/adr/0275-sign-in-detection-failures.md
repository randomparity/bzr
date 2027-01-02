# ADR 0275: Report a server failure during sign-in detection as one

## Status

> Query persistence after header failures qualified by [0312](0312-temporary-query-auth.md).

Accepted (2026-12-26), under the approved #1494 scope. Changes the exit code of failed sign-in
detection. ADR 0068 and ADR 0069 still apply.

## Context

Before the first command on a server, bzr finds out how to send the API key. It asks `rest/whoami`
and then `rest/valid_login`, each with the key in a header and then in the query. Every
unsuccessful status except 404 from `rest/whoami` counted as a refused key. During an outage a
user with a good key was told to check the key, and a script saw exit 9 with type `auth`.

## Decision

No failed probe stops the others, except as in ADR 0068, on a transport error, and as before when
`rest/whoami` returns 404 (its query probe is skipped). If no method succeeds, the first line that
applies gives the error:

1. A probe got 429 or 5xx: that status, exit 5, type `http`, with `Retry-After`. If several did,
   the first one counts (`whoami` before `valid_login`, header before query). If another probe
   refused the key, the message says that it did not confirm the key. Bugzilla 5.0 and 5.2 ignore
   the key header, so `result: false` from that probe is no proof of a bad key.
2. A probe refused the key: exit 9, type `auth`. A refusal is `result: false`, id 0, or any other
   unsuccessful status, 400 included: stock Bugzilla answers an invalid key with code 306 and
   HTTP 400.
3. `rest/valid_login` returned 404: exit 5, type `http`, status 404. The message points to the
   server URL.
4. Anything else, such as unreadable replies, or no email for `rest/valid_login`: exit 9 as before.

A transport error still selects header sign-in, unless a probe before it got 429 or 5xx. Then line
1 applies, so nothing is saved. A `rest/whoami` reply whose body cannot be read stays a transport
error and ends detection, so the key is not sent again in a URL; line 1 applies if its status is
429 or 5xx. An oversized body, of any `rest/whoami` reply or of a 2xx `rest/valid_login` reply,
still ends detection with exit 16 (ADR 0068).

A certificate error always fails detection with that error, so that the trust prompts work. After
a 429 or 5xx, so does a refused pin or issuer, and bzr decides by the type of the TLS error: if the
server closed the connection or sent an alert during the handshake, or shares no TLS version or
cipher with bzr, no certificate was refused and line 1 applies. In doubt, the certificate error
wins. Without a 429 or 5xx, nothing changes: a refused pin or issuer is met by the command's own
connection (by detection with `--no-input`), and the older check by error text can still take a
handshake that the server closed for a certificate error.

The messages of lines 1 and 3 are bzr's own text. They contain no server text and no URL.

## Consequences

- Scripts that take exit 9 for every failed detection must also handle exit 5.
- A server that always fails one probe reports a bad key as a server error. Accepted by the
  operator; the message says that another request did not
  confirm the key.
- If one probe fails with 5xx and a later one succeeds, detection succeeds and its result is
  saved, as before. So one failed header probe can save the query method, which puts the key in
  request URLs until `config set-server --auth-method header` changes it.
- A wrong server URL without an email still asks for an email, because on Bugzilla 5.0 and 5.2 a
  404 from `rest/whoami` is normal.

## Considered & rejected

- **A refusal outranks a server failure.** judgment: a failing server can refuse a good key, for
  example when its database is down, and exit 9 tells scripts not to try again.
- **Keep exit 9 for the 404, with a new message.** judgment: no probe checked the key, so type
  `auth` would be wrong.
- **Count only 401 and 403 as a refusal.** verified: `Bugzilla/WebService/Constants.pm` on
  the upstream branches `release-5.0-stable`, `5.2` and `master` has no HTTP status for error 306
  (invalid or revoked API key), and `_default => STATUS_BAD_REQUEST`. A bad key would stop being
  exit 9.
- **Print the server's response body, as API requests do.** judgment: an outage page adds little,
  and `rest/valid_login` sends the login and the key in its query, which such a page can repeat.
- **Retry the probes.** judgment: outside the approved scope.
