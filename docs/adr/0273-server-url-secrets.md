# ADR 0273: Send no server URL secrets before trust, and hide its query

## Status

Accepted (2026-12-25), under the approved #1493 scope. Extends
[ADR 0272](0272-server-url-logins.md).

## Context

ADR 0272 keeps logins in server URLs out of the config file and the output. Three gaps were left.
The request that reads an untrusted certificate sent the whole URL, so an unverified server got the
login. `https://https://user:password@host` parses with the host `https` and the login in its path,
so the login check missed it. The query and fragment were printed.

## Decision

- The request that only reads a certificate goes to the scheme, host and port of the URL. This
  happens in the shared function, so no caller can pass more.
- Two or more slashes directly after the host start a second host part, which is searched for a
  login too, unless a query or fragment follows. If the host is named `http` or `https`, one slash
  is enough. The rule does not depend on how the second scheme is spelled.
- Output shows a query as `?...` and a fragment as `#...`. An empty one stays as it is.
- bzr's own query in a request URL is treated as before: request errors show it, logs and response
  errors leave it out without a mark. A query counts as bzr's own only if the path contains
  `/rest/`, the query has no plain `/`, and there is no fragment. bzr adds no fragment and writes
  `/` as `%2F`. When a server URL has a query or fragment, the API path is added to the end of that
  text, so it has a plain `/` or a fragment.

`src/server_url.rs` owns these rules. `bug view --web` keeps the query, because its link needs it.

## Consequences

- A URL such as `https://host//a@b` counts as one with a login: saving it is refused and output
  hides `a@`.
- A login after a complete URL in a path (`https://host/https://user:password@other`) stays
  visible. Such paths can be legitimate.
- As ADR 0272 already has it for one scheme, a login with a plain `/`, `?` or `#` can parse as
  another host and port (`https://https://user:12/34@host`) and is then not found.
- Messages about a redirect to a page outside the API show `?...` for that page's query.
- If a URL does not parse and has `?` or `#` before its last `@`, output shows `?...` in place of
  that text and all that follows, because it can be part of the query.
- A new request that is sent before the certificate is trusted must also use the origin only.

## Considered & rejected

- **Match the text `https://https://`.** judgment: misses other spellings, and the client's
  serialized form, which has no second colon.
- **Refuse any `@` in a path.** judgment: breaks valid installation paths.
- **Remove the query without a mark.** judgment: the user could not see why requests fail.
- **Hide every query in errors.** judgment: errors for ordinary servers would lose the search
  terms that explain them.
- **Reuse `certificate_probe_origin`.** verified: it accepts only HTTPS and its error names
  `--tls-pin-now` (`src/server_url.rs` at `e0b2b4ad`).
