# Server URLs without logins

Issue: [#1490](https://github.com/randomparity/bzr/issues/1490).
Decision: [ADR 0272](../../adr/0272-server-url-logins.md).

## Problem

bzr saves and prints server URLs that contain a login. Runs with made-up logins at `1487f608` showed:

- `config set-server`, the keyring commands' JSON results, `config show` and `bug view --web`
  print the stored URL.
- An HTTP error prints a login when the URL has no host (`user:pw@host`, `htps:///user:pw@host`),
  or when the client cannot decode it (`%FF:pw@`, `:%FF@`). The client does not send it then.
- `-vv` prints part of a login for a URL without a host. `RUST_LOG=trace` prints an undecodable one.
- Two TLS messages fall back to the raw URL.

## Design

`src/server_url.rs` gets the login rule and three functions that use it:

- `login_span(base)` finds the login in the text as spelled. The authority starts after the scheme
  and slashes and ends where the `url` crate ends it. The login ends at its last `@`. If the URL
  does not parse or has no host, the text up to the last `@` anywhere counts. A later
  `%40` in the authority ends the login instead (`https://user:pw%40host`), because no HTTP host
  can contain it. An empty login (`https://@host`, `https://:@host`) is not a login.
- `without_login(base)` returns the text without that span, or the same text.
- `refuse_login(url, what)` returns an input error (exit 7) that names `what`, without a value.
- `sendable(base)` removes a login only when the client would keep it in the URL: the user name is
  not UTF-8, or it is empty and the password is not UTF-8. The wire does not change.

| Caller | Change |
| --- | --- |
| `set-server` (after the `--tls-pin-clear` branch, which saves no URL) and `update-server`, before anything else | `refuse_login` |
| `import-bugzillarc`: section URLs (replaces its own check) and `DEFAULT` `url` | `refuse_login` |
| `ConfigResult::configured`, `ServerDisplayInfo` | `without_login` |
| `bug_web_url`: printed and opened | `without_login` |
| `extract_hostname` fallback, "no certificate captured" error | `without_login` |
| HTTP error text: the URL that the client attached | `without_login` |
| `diagnostic_display`: a URL without a host that has a login shows no path | `login_span` |
| `endpoint`; the TLS probes in `src/tls/tofu.rs` and `connection/tls_trust.rs` | `sendable` |

`update-server` results keep omitting `url`. No schema changes: `url` stays a string.

## Failure model

- **Actors and deployments:** a local user or a CI job runs bzr with a stored profile, an imported
  bugzillarc file or `--server-url`.
- **Invariants:** the login of a stored or inline server URL reaches no output of the callers
  above, and no log line. Requests, URL matching and saved bytes do not change. Output for a URL
  without a login does not change.
- **Accepted:** a password with a raw `/`, `?` or `#` can parse as a different URL without a login
  (`https://user:12/34@host` has host `user`); it is treated as that URL. More text than the login
  can be hidden when the URL does not parse. Text that a server sends, such as a redirect target,
  is not the user's login.
- **Covered elsewhere:** `bug search --from-url` removes logins itself (`url_parser.rs`). API keys
  in a query — `redact_api_key`.

Threat model: the boundary is stored or typed URLs going to terminals, CI logs, pasted reports and
the browser's argument list, whose readers are not trusted. No boundary is added. The controls are
the refusal and the display form. Out of scope: someone who can read the config file, the shell
history or bzr's own arguments.

## Success

1. The three commands refuse `user:pw@`, `user@`, `:pw@`, percent-encoded and unparsable logins with
   exit 7, also with `--dry-run` where supported. stdout, stderr and the config file do not
   contain them.
2. A hand-written profile with a login loads, sends the same `Authorization` header, and accepts
   `update-server --email`, `set-default` and `rename-server`; the stored URL keeps its bytes.
3. For the same login forms, `config show`, `bug view --web`, failed requests and `-vvv` logs do
   not contain the login, for stored and inline URLs, and `RUST_LOG=trace` does not show an undecodable one. The host stays
   visible.
4. Each base in `tests/fixtures/server_urls.json` without a login is displayed unchanged. The two
   `mailto:` bases have no host, so their part before `@` counts as a login.
