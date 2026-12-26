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
- If the host is one word (no dot and no IP address), two or more slashes after it start a second
  host part, which is searched for a login too. For `http` and `https`, one slash is enough. So the
  rule also finds a misspelled second scheme.
- Output shows a query as `?...` and a fragment as `#...`. An empty one stays as it is.
- A request URL alone does not tell which part came from the server URL: the parser can split a
  login into path segments, the client drops the fragment, and a redirect target can repeat any part
  in another form, on every path. So if output must hide a part of the path, query or fragment of
  the parsed server URL, the function that builds every API request URL remembers its display form.
  Errors and logs then show that form and `/...` in place of each request URL. The memory is
  thread-local, and dispatch clears it like the API key (ADR 0016, ADR 0180).
- An ordinary login (`https://user:password@host`) is sent as a header and is in no request URL. If
  nothing else is hidden, errors and logs show request URLs without a login, as before.

`src/server_url.rs` owns these rules. `bug view --web` keeps the query, because its link needs
it, and removes a login before it parses the URL.

## Consequences

- A URL such as `https://localhost//a@b` counts as one with a login: saving it is refused and
  output hides `a@`. With a dot in the host name it does not.
- A login after a complete URL in a path (`https://host/https://user:password@other`) stays
  visible. Such paths can be legitimate.
- As ADR 0272 already has it for one scheme, a login with a plain `/`, `\`, `?` or `#` can parse as
  another host and port (`https://https://user:12/34@host`) and is then not found.
- If a URL does not parse and has `?` or `#` before its last `@`, output shows `?...` in place of
  that text and all that follows, because it can be part of the query.
- If a URL does not parse, an encoded `@` is found only in its first host part. bzr sends nothing to
  such a URL, but `config show` can print the login.
- If the server URL has a query, a fragment or a login in its path, request errors and logs do not
  show the endpoint or bzr's own query, for example the search terms.
- Text that the server sends back is printed as before, in ordinary errors and in `-vvv` logs. If it
  repeats the request address, it can show a query or a login in the path of the server URL.
  Accepted by the operator: hiding this text would also hide real Bugzilla messages.
- A new request that is sent before the certificate is trusted must also use the origin only.

## Considered & rejected

- **Pass the server URL to every place that prints a request URL.** judgment: about a dozen send
  and log sites, and a new one can forget it.
- **Redact the login text in all output, like the API key.** judgment: after parsing, only pieces
  such as `user:pa` are left. Matching pieces that short would damage unrelated output.
- **Recognize the server URL's query by `/rest/` in a request URL.** verified: redirect errors lost
  the mark and printed the query.
- **Replace only the parts of a request URL that can repeat hidden text.** verified: a redirect
  target on or below the server URL's path repeated the login in its query and in its path.
- **Match the text `https://https://`.** judgment: misses other spellings, and the client's
  serialized form, which has no second colon.
- **Refuse any `@` in a path.** judgment: breaks valid installation paths.
- **Remove the query without a mark.** judgment: the user could not see why requests fail.
- **Hide every query in errors.** judgment: errors for ordinary servers would lose the search
  terms that explain them.
- **Reuse `certificate_probe_origin`.** verified: it accepts only HTTPS and its error names
  `--tls-pin-now` (`src/server_url.rs` at `e0b2b4ad`).
