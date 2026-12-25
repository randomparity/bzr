# ADR 0272: Refuse logins in saved server URLs and never print them

## Status

Accepted (2026-12-25), under the approved #1490 scope.

## Context

A server URL can hold a login (`https://user:password@host`). The HTTP client sends it as HTTP
Basic authentication, so a profile may depend on it. bzr saved such URLs and printed them in
`config show`, mutation results and `bug view --web`. It printed some in request errors.

## Decision

- Commands that save a server URL refuse one with a user name or password (exit 7). The error
  repeats neither.
- The check runs in those commands, not when the config is loaded. A profile that already has a
  login keeps loading, sending it and matching by its stored URL.
- `set-server --tls-pin-clear` ignores its URL, so it does not check it.
- `--server-url` still accepts a login, because it is never saved.
- Output shows a base URL without its login and otherwise as it was spelled. Nothing marks the
  removal.
- `bug view --web` opens the same URL that it prints. The browser never gets the login.
- When bzr cannot tell where a login ends (the URL does not parse, or has no host), all text
  before the last `@` counts as login. An encoded `@` (`%40`) in the host part also ends a login,
  because no HTTP host can contain it.
- A login that the HTTP client cannot send (the user name, or a password without a user name, is
  not UTF-8) is removed before the request, because the client leaves it in the URL that it logs.

`src/server_url.rs` owns the check and the display form. ADR 0232 keeps named web links and keyring
results as spelled; this record changes that for logins only.

## Consequences

- A Bugzilla behind an HTTP Basic proxy needs `--server-url`, or a login added to the config file
  by hand. With `--web`, the browser asks for that login itself.
- A URL that does not parse can lose more than its login in output, or be refused because of an
  `@` in its path. No request to such a URL can succeed.
- A new place that prints a server URL must use the shared display form.

## Considered & rejected

- **Refuse when the config is loaded.** judgment: this breaks working profiles, also for commands
  that would repair them.
- **Print `***@` in place of the login.** judgment: links could not be copied, and request logs
  already remove the login without a mark.
- **Give the browser the full URL.** judgment: other local users can read a process's arguments.
- **Print the parsed URL.** verified: `Url::parse` changes spellings that ADR 0230 keeps, for
  example it lowercases the host and drops port 443 (`tests/fixtures/server_urls.json`).
