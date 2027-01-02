# bzr CLI Reference

Complete command reference for bzr, a CLI for Bugzilla servers.
For installation and quick start, see [README.md](../README.md).

## Contents

- [Global Options](#global-options)
- [Environment Variables](#environment-variables)
- [Exit Codes](#exit-codes)
- [bug](#bzr-bug----bug-operations)
- [comment](#bzr-comment----comment-operations)
- [attachment](#bzr-attachment----attachment-operations)
- [product](#bzr-product----product-operations)
- [field](#bzr-field----field-name-and-value-lookup)
- [user](#bzr-user----user-operations)
- [group](#bzr-group----group-management)
- [whoami](#bzr-whoami)
- [server](#bzr-server----server-diagnostics)
- [classification](#bzr-classification----classification-operations)
- [component](#bzr-component----component-operations)
- [config](#bzr-config----configuration-management)
- [Credential storage](#credential-storage)
- [template](#bzr-template----bug-template-management)
- [query](#bzr-query----saved-query-management)
- [skills](#bzr-skills----bundled-agent-skills)
- [completion](#bzr-completion----shell-completion)
- [schema](#bzr-schema----published-json-schemas)
- [Flag Syntax](#flag-syntax)
- [JSON Output](#json-output)
- [Configuration File Format](#configuration-file-format)
- [Authentication](#authentication)
- [API Transport](#api-transport)

## Global Options

| Option | Description |
|--------|-------------|
| `--server <NAME>` | Select a named server explicitly, ahead of inference, `BZR_SERVER` and the configured default. Mutually exclusive with `--server-url`. |
| `--server-url <URL>` | Connect to an ad-hoc server by URL, without using config. Defines an ephemeral server for this one invocation: nothing is read from or written to the config file. `--server-api-key-env` is optional for read-only commands and required for writes and identity-derived commands; conflicts with `--server`. Pairs with `--config` for sandboxed throwaway runs. The URL may contain a [login](#logins-in-server-urls); bzr never prints it. |
| `--server-api-key-env <ENV>` | Environment variable holding the API key for `--server-url`. The key is read from this variable, never passed as a literal flag, so the secret stays out of the process argument list. Only meaningful with `--server-url`. |
| `--server-email <EMAIL>` | Login email for `--server-url`, for the Bugzilla 5.0/5.2 whoami fallback. Bugzilla 5.3+/BMO-derived servers use native `whoami`. Optional; only meaningful with `--server-url`. |
| `--server-tls-insecure` | Accept invalid TLS certificates for one `--server-url` invocation. Mutually exclusive with the other `--server-tls-*` trust options and never persisted. |
| `--server-tls-ca-cert <PATH>` | Add a PEM CA certificate file to trust for one `--server-url` invocation. Mutually exclusive with the other `--server-tls-*` trust options and never persisted. |
| `--server-tls-pin-sha256 <PIN>` | Pin the server certificate fingerprint for one `--server-url` invocation. Uses the same `sha256//<base64>` format as named server config and never persists. |
| `--server-tls-pin-now` | Capture the current server certificate and pin it for the rest of this `--server-url` process only. The first contact is trusted for this invocation and no config is written. |
| `--output <FORMAT>` | Output format: `table`, `json`, or `ndjson`. Defaults to table at a TTY; auto-selects json when stdout is not a TTY. `ndjson` emits newline-delimited JSON — one compact value per line for list results (a single object or result envelope prints as one compact line) — for streaming into agents and `jq -c`. |
| `--json` | Shorthand for `--output json` |
| `--config <PATH>` | Use an alternate `config.toml` for reads and writes. Takes precedence over `BZR_CONFIG`; both override the default config directory. |
| `--no-color` | Disable colored output on stdout and on the stderr diagnostic stream. Color is also suppressed automatically per stream, each following its own TTY status. |
| `--quiet` | Suppress command stdout, editor stdout and tracing logs. Errors still use stderr. |
| `--api <MODE>` | Override preferred API transport: `rest`, `xmlrpc`, or `hybrid`. Some operations use transport-specific exceptions when one Bugzilla API cannot provide equivalent behavior. Auto-detected from server version if not set. |
| `--timeout <SECS>` | Per-request timeout in seconds (default 30). Takes precedence over `BZR_TIMEOUT`. The 10s connect timeout is unaffected. |
| `--retry <N>` | For cloneable requests in the shared REST and XML-RPC retry loop, retry transient failures up to N times with exponential backoff honoring `Retry-After`. HTTP 429/5xx responses and read timeouts are retried only for safe reads — REST GET/HEAD and the XML-RPC read methods `Bug.get`, `Bug.search`, `Bug.possible_duplicates`, `Bug.comments`, `Bug.attachments`, `Group.get`, and `Bugzilla.extensions` — because a write may already have been applied. Connect failures may retry any request; a later redirect/auth hop failure does not prove the original write was never received. Default 0 (disabled); max 10. The final response keeps its usual error type and details. |
| `--progress <FORMAT>` | Emit structured progress events on stderr for long operations. `ndjson` streams newline-delimited JSON (`page`/`batch`/`done`, and `error` on failure) during `bug list`/`search --paginate`, `query run --paginate`, and `bug create`/`update --from-json` array form. stdout is unaffected; Without the flag no progress events are emitted; truncated NDJSON results still emit their automatic result notice. Only `ndjson` is supported. `bzr schema progress-event` prints the schema of one event. Intended for non-verbose runs, since `-v` log lines interleave on the same stream. |
| `--dry-run` | Preview a supported mutation without writing. Resolves and validates the request without calling the write API. Most previews include `"action":"dry-run"` and command-specific details. `bug undo` runs online preflight and returns `"dry_run":true` with per-bug rows. A valid preview cannot guarantee that the server will accept the write. `skills install` also reports what it would refuse, and then exits 10, or 6 for an I/O error. See `bzr --help` for the complete list of supported commands, including the `bug external-bug` subcommands. On any other command it exits 7. `bug clone` still reads the source bug to build the preview. |
| `--no-input` | Disable prompts, editor launches and ambient stdin reads. Missing input exits 7 with explicit source flags; intentional `-` selectors and secret stdin flags still read stdin. Command-backed credentials are refused; use an environment-backed key. No implicit TLS trust or pin updates; `config set-server --tls-pin-now` exits 7. Pin/issuer refusals exit 13, other verification errors remain original. |
| `-y, --yes` | Skip the confirmation prompt for a large batch mutation. A `bug update`/`resolve`/`close`/`reopen`, `bug undo` or `attachment upload` targeting more than 10 bugs prompts for confirmation at an interactive terminal; `--yes` bypasses it. With `--no-input`, more than 10 targets require `--yes` regardless of terminal status, including JSON batch create; supported dry runs need no acknowledgement. Without `--no-input`, piped batch runs retain their automatic bypass. `config migrate-to-keyring` always requires `--yes` or `-y`, in any global-flag placement. |
| `-v, --verbose` | Increase log verbosity (`-v`=info, `-vv`=debug, `-vvv`=trace; `RUST_LOG` overrides) |
| `-h, --help` | Print help |
| `-V, --version` | Print version |

`--server` and `--server-url` conflict across commands even when supplied at different
subcommand levels. The CLI reports a usage error (exit 2); direct library dispatch
rejects a constructed conflicting invocation as input validation (exit 7).

`--retry` controls the shared transient-retry loop for REST and XML-RPC calls
in every API mode, including XML-RPC-only operations such as `bug tag` under
`--api rest`. Every XML-RPC call is an HTTP POST, so replay safety follows the
XML-RPC method name: the read methods listed above retry like REST GET, every
other XML-RPC method retries only connect failures, and the strict lookups
behind `bug adjacency`, `bug blockers` and `bug requests` never retry. Resource-level Hybrid
fallbacks are decided independently of the retry budget, and a Hybrid read that
falls back spends a budget on each protocol. The Hybrid structured-search
fallback to XML-RPC stays inside its 8-second cap: retries that outrun it end
with the cap's warning and the empty REST result. Hybrid `user create` selects XML-RPC before dispatch when a separate
login is supplied through `--login` or the JSON `login` field in `--from-json`;
otherwise it uses REST and returns that helper’s result unchanged.
A REST creation error, including plaintext HTTP 429, does not trigger XML-RPC
creation. Select `--api xmlrpc` explicitly when REST user creation is unavailable.

Agent note: at an interactive TTY, `bzr` defaults to table output. For agent workflows, prefer `--json` on read operations so downstream parsing is deterministic.

## Environment Variables

| Variable | Description |
|----------|-------------|
| `BZR_SERVER` | Named server fallback after explicit `--server`/`--server-url` and saved-query or URL-inferred selection, before the configured default. Empty is absent. Selected non-Unicode input exits 7; higher-priority choices and commands that select no server ignore it. Unknown names retain the config error. |
| `BZR_OUTPUT` | Default output format (`table`, `json`, or `ndjson`). Overridden by `--output` or `--json`. |
| `BZR_TABLE_WIDTH` | Explicit table width in display cells (decimal 1 through 65,535). Overrides detected stdout width, including when stdout is redirected. Applies only to table output; json and ndjson ignore it. Invalid values warn and fall back to stdout width detection. Tables may exceed the requested width to preserve their structural minimum. |
| `BZR_CONFIG` | Full path to an alternate `config.toml`. Overrides the default config directory; overridden by `--config`. |
| `BZR_NO_INPUT` | Disable interaction with case-insensitive `1`, `true`, `yes`, or `on`; `0`, `false`, `no`, `off`, empty or unset disables this policy. Invalid or non-Unicode values exit 7. Explicit `--no-input` wins. |
| `BZR_TIMEOUT` | Per-request timeout in seconds. Overridden by `--timeout`; invalid values are ignored with a warning. |
| `NO_COLOR` | Disables stdout color when present at any value (`colored` crate behavior), unless `CLICOLOR_FORCE=1` is also set, which outranks it. Suppresses stderr tracing color only when non-empty, so `NO_COLOR=` leaves it on, per the no-color.org convention `tracing-subscriber` follows. |
| `CLICOLOR` | Set to `0` to disable stdout color (standard convention respected by the `colored` crate). Does not affect the stderr diagnostic stream. |
| `CLICOLOR_FORCE` | Set to `1` to force stdout color, outranking both `CLICOLOR=0` and `NO_COLOR`. It has no effect once stdout is redirected, because bzr disables color for a non-TTY stdout first, and it does not affect the stderr diagnostic stream. |
| `EDITOR` | Editor for `comment add` and `bug create` at a terminal. Only an unset `EDITOR` falls back to `vi`. If the value is not valid UTF-8, bzr exits 7 without printing it or launching an editor. bzr splits the value into a program and arguments itself, without a shell and without expanding `$VAR`, `%VAR%`, `~` or globs. On Unix it uses POSIX quoting (`'...'`, `"..."`, backslash); on Windows it uses the C runtime rules (`"..."`, backslashes before a quote). Quote a program path that contains spaces: `'/opt/My Editor/edit' --wait` on Unix, `"C:\Program Files\Ed\ed.exe" -n` on Windows; an unquoted spaced path runs only its first word, so it usually fails to launch (exit 6) with a quoting hint, or runs a different program if that first word names one. On Windows a bare program name is looked up only as `<name>.exe`, so name `.cmd`/`.bat` editors with their extension (`code.cmd --wait`). The draft path is appended as the last argument. An unterminated quote, a trailing unescaped backslash (Unix), or an empty program exits 7. |
| `RUST_LOG` | Override log verbosity (e.g. `bzr=debug`). |

## Exit Codes

| Code | Meaning |
|------|---------|
| 0 | Success |
| 1 | General/unknown error |
| 2 | Resource not found (`not_found`), or invalid CLI arguments (`usage`)* |
| 3 | Config or TOML parse error |
| 4 | Bugzilla API or XML-RPC error |
| 5 | HTTP/network error |
| 6 | IO error (a filesystem failure, including acquiring the config lock or syncing the config directory; after a failed directory sync the new config may already be in place, so check it before retrying) |
| 7 | Input validation error (e.g. invalid flag syntax, empty comment) |
| 8 | Response deserialization error |
| 9 | Authentication error |
| 10 | Data integrity error (e.g. missing attachment data) |
| 11 | Batch partial failure (some operations succeeded, some failed) |
| 12 | Keyring error (OS keychain access failed, e.g. locked keyring or missing daemon) |
| 13 | TLS error (certificate pin mismatch or issuer changed; use `--tls-pin-now` to re-pin, `--tls-pin-clear` to remove a named-server pin, or `--server-tls-pin-now` for session-only ad-hoc trust) |
| 14 | Mid-air collision (`bug update`/convenience verb `--expect-unchanged-since`: the bug changed since the given time; read it again and decide again before a retry) |
| 15 | Unsupported server capability (required extension absent or undetermined before dispatch, or required XML-RPC endpoint or method unavailable during duplicate lookup) |
| 16 | Response too large (the server's response body exceeds bzr's 64 MiB response-body limit; the read stops at the limit and the response is discarded unparsed). One seam differs: `server info` extension probing in Hybrid mode reports exit 4 when both the REST and XML-RPC legs are oversized. |

*Exit code 2 distinguishes argument errors (`error.type: "usage"`) from missing
resources (`error.type: "not_found"`) in JSON/NDJSON output. Usage errors include
unknown flags, invalid flag values, missing arguments and global server conflicts.
They use the same error envelope as dispatch failures; help/version still exit 0
with clap's normal output. Table mode keeps clap's usage diagnostics.

On a parse failure, error format follows `--json` > `--output` > `BZR_OUTPUT` >
stdout terminal detection. Both `--output FORMAT` and `--output=FORMAT` are
recognized before a standalone `--`; an invalid selected format falls back to
automatic selection (JSON when piped, table at a terminal). Invalid `--output`
remains a usage error at exit 2. Invalid `BZR_OUTPUT` during ordinary format
resolution is an input error at exit 7 with that same automatic fallback.

For resource reads, `not_found` reports exit 2 only when the server returned an empty result with no
error attached. When the server explains why it withheld a resource — for
example `102 You are not authorized to access bug #N` for a group-restricted
bug you cannot see — that answer is relayed as an API error (exit 4, with
`api_code` on the `--json` error object), not rewritten as not-found. Scripts
that branched on exit 2 to mean "absent or restricted" should branch on 2 or 4.
See ADR-0015.

When `bug adjacency` checks a credential after Bugzilla denies access (code 102),
HTTP 429 or 500–599 from `rest/valid_login` stops the command with exit 5
(`http`). The error includes the status and, for 429 or 503, supported numeric
`Retry-After` seconds. A refused credential still yields exit 9 (`auth`).
The check uses the current method once without redirects or retries (ADR 0311).
`bug blockers` keeps the denial undetermined. A successful `query compare`
with `--explain-left` reports this server failure as an `undetermined`
departure with `error` set to `http`.

### REST resource identifiers

When building REST requests, `product update`, `group update`, `user update`,
`group add-user`, `group remove-user` and `classification view` reject an
empty target, `.` or `..` with exit code 7. The check applies to the user argument of the
membership commands, before any connection and also under `--dry-run`. For a product, group or classification whose name is
`.` or `..`, use its numeric ID. Supply the account login for `user update`.

## Field Projection (`--fields` / `--exclude-fields`)

Most read verbs, including `whoami`, accept `--fields <a,b,c>` and `--exclude-fields <a,b,c>` to select
which JSON keys are emitted, so agents can fetch only what they need. These flags
affect `--json` and `--output ndjson` only: the output object (or each element of
an output array) is trimmed to the selected keys. With table output they are a
no-op and print a one-line warning on stderr (table columns are fixed per verb).

Semantics:

- `--fields` keeps exactly the named keys; `--exclude-fields` drops the named keys.
  When both are given, the include set is resolved first, then the exclude set is
  removed from it.
- Field names are each verb's documented `--json` keys (top-level only — a nested
  object or array such as a product's `components` is kept or dropped whole).
- `template list` and `query list` print one object keyed by entry name. There the flags select
  keys inside each entry. Every entry name stays, an entry without the selected keys prints `{}`,
  and `name` is not a field name.
- An unknown field name in either flag, or a selection that leaves no keys, exits
  with code 7. Selecting a key a given record does not carry yields a sparse
  object (e.g. `--fields data` on `attachment list`, where bodies are not loaded).
- `bzr schema` describes unselected output. A selection can omit keys that a schema
  lists as required.

Valid field names per verb:

| Verb | Field names |
|------|-------------|
| `comment list` | `id`, `bug_id`, `text`, `creator`, `creation_time`, `count`, `is_private`, `attachment_id`, `tags` |
| `attachment list` | `id`, `bug_id`, `file_name`, `summary`, `content_type`, `creator`, `creation_time`, `last_change_time`, `size`, `is_obsolete`, `is_private`, `is_patch`, `flags`, `data` |
| `attachment view` | The `attachment list` names; `data` is accepted but never present |
| `bug history` | `bug_id`, `when`, `who`, `field`, `old_value`, `new_value`, `comment_id` |
| `bug links` | `id`, `relation`, `direction`, `depth`, `summary`, `status` |
| `product list` / `product view` | `id`, `name`, `description`, `is_active`, `components`, `versions`, `milestones` |
| `component list` / `component view` | `id`, `name`, `description`, `is_active`, `default_assignee` |
| `user search` | `id`, `name`, `real_name`, `email`, `groups`, `can_login` |
| `group list-users` | `id`, `name`, `real_name`, `email`, `groups`, `can_login` |
| `group view` | `id`, `name`, `description`, `is_active`, `membership` |
| `classification list` / `classification view` | `id`, `name`, `description`, `sort_key`, `products` |
| `field list <name>` | `name`, `sort_key`, `is_active`, `can_change_to` |
| `field list` (no argument) | `name`, `source` |
| `field aliases` | `alias`, `api_name` |
| `whoami` | `id`, `name`, `real_name`, `login`, `server_name`, `auth_mode` |
| `server info` | `version`, `extensions` |
| `server capabilities` | `version`, `api_modes`, `auth_modes`, `max_attachment_size`, `status_transitions`, `flag_types`, `custom_fields`, `supports_comments`, `supports_attachments`, `supports_history`, `supports_flag_requests` |
| `config show` | `config_file`, `default_server`, `servers` |
| `template list` | `product`, `component`, `version`, `priority`, `severity`, `assignee`, `op_sys`, `rep_platform`, `description`, `url`, `whiteboard`, `target_milestone`, `deadline`, `cc`, `keywords`, `groups`, `flags` |
| `template show` | `name` and the `template list` names |
| `query list` | `kind`, `product`, `component`, `status`, `assignee`, `creator`, `priority`, `severity`, `quicksearch`, `limit`, `fields`, `exclude_fields`, `source_url`, `server`, `raw_params`, `creation_time`, `last_change_time`, `whiteboard`, `target_milestone`, `version`, `op_sys`, `platform`, `resolution`, `qa_contact`, `url`, `tags`, `order` |
| `query show` | `name` and the `query list` names |

`bzr bug list`/`view`/`search`/`my` and `query run` also accept these flags with
alias-aware field names; see their sections.

## Command Tree

```
bzr [--server <NAME>] [--server-url <URL>] [--server-api-key-env <ENV>] [--server-email <EMAIL>] [--server-tls-insecure | --server-tls-ca-cert <PATH> | --server-tls-pin-sha256 <PIN> | --server-tls-pin-now] [--output table|json|ndjson] [--json] [--config <PATH>] [--no-color] [--quiet] [--api rest|xmlrpc|hybrid] [--timeout <SECS>] [--retry <N>] [--progress ndjson] [--dry-run] [--yes] [--no-input] [-v...]
├── bug
│   ├── list [--product <P>...] [--component <C>...] [--status <S>...] [--assignee <A>...]
│   │        [--creator <C>...] [--priority <P>...] [--severity <S>...] [--id <ID>...]
│   │        [--alias <A>] [--summary <S>] [--resolution <R>...] [--version <V>...] [--op-sys <OS>...]
│   │        [--platform <P>...] [--whiteboard <W>] [--target-milestone <M>...] [--qa-contact <Q>...] [--url <U>] [--tag <TAG>...]
│   │        [--status-whiteboard-type <TYPE>] [--url-type <TYPE>] [--email-type <TYPE>]
│   │        [--limit <N>] [--offset <N>] [--paginate] [--count] [--fields <F>] [--exclude-fields <F>]
│   │        [--created-since <D>] [--changed-since <D>] [--sort <FIELD>] [--order asc|desc]
│   ├── view <ID> [--fields <F>] [--exclude-fields <F>] [--permissive] [--web]
│   ├── tag <ID> --add <TAG>... [--remove <TAG>...]
│   ├── search [<QUERY>] [--from-url <URL>] [--save-as [NAME]] [--limit <N>] [--offset <N>] [--paginate] [--count] [--fields <F>] [--exclude-fields <F>]
│   │          [--saved-search <NAME>] [--sharer <ID>] [--sort <FIELD>] [--order asc|desc]
│   ├── history <ID>... [--since <DATE>] [--field <NAME>...] [--permissive] [--fields <F>] [--exclude-fields <F>]
│   ├── requests [--user <LOGIN>] [--direction incoming|outgoing|both]
│   ├── possible-duplicates (--summary <TEXT> | --id <ID>) [--product <NAME>]
│   ├── links <ID> [--recursive] [--depth <N>] [--relation <TYPE>] [--fields <F>] [--exclude-fields <F>]
│   ├── adjacency <ID_OR_ALIAS>...
│   ├── blockers <ID> [--depth <N>] [--max-bugs <N>]
│   ├── my [--created] [--cc] [--all] [--status <S>...] [--product <P>...] [--component <C>...]
│   │       [--priority <P>...] [--severity <S>...] [--resolution <R>...] [--version <V>...]
│   │       [--op-sys <OS>...] [--platform <P>...] [--whiteboard <W>...] [--target-milestone <M>...]
│   │       [--qa-contact <Q>...] [--url <U>...] [--tag <TAG>...] [--created-since <D>] [--changed-since <D>]
│   │       [--status-whiteboard-type <TYPE>] [--url-type <TYPE>] [--email-type <TYPE>]
│   │       [--limit <N>] [--offset <N>] [--paginate] [--count] [--fields <F>] [--exclude-fields <F>]
│   │       [--sort <FIELD>] [--order asc|desc]
│   ├── create [--from-json <PATH>] [--template <T>] [--product <P>] [--component <C>] --summary <S>
│   │          [--version <V>] [--description <D>] [--description-file <PATH>] [--priority <P>] [--severity <S>]
│   │          [--assignee <A>] [--op-sys <OS>] [--platform <PLAT>]
│   │          [--blocks <IDs>] [--depends-on <IDs>] [--alias <A>] [--url <U>]
│   │          [--whiteboard <W>] [--target-milestone <T>] [--deadline <DATE>]
│   │          [--cc <C>...] [--keywords <K>...] [--groups <G>...] [--flag <F>...]
│   │          [--comment-tag <TAG>...]
│   │          [--field <KEY=VALUE>...] [--field-json <PATH>]
│   │          [--with-comment <TEXT> | --with-comment-file <PATH>] [--with-comment-private]
│   │          [--with-attachment <PATH>...] [--attachment-description <TEXT>...]
│   ├── clone <ID> [--summary <S>] [--product <P>] [--component <C>] [--version <V>]
│   │              [--description <D> | --description-file <PATH>] [--priority <P>] [--severity <S>] [--assignee <A>]
│   │              [--op-sys <OS>] [--platform <PLAT>]
│   │              [--url <U>] [--whiteboard <W>] [--target-milestone <T>] [--deadline <DATE>]
│   │              [--cc <C>...] [--keywords <K>...] [--groups <G>...] [--flag <F>...]
│   │              [--no-comment] [--add-depends-on] [--add-blocks] [--no-cc] [--no-keywords]
│   ├── undo <PATH>
│   ├── update [<ID...>] [--from-json <PATH>] [--status <S>] [--resolution <R>] [--dupe-of <ID>]
│   │                   [--assignee <A>] [--platform <PLAT>] [--priority <P>] [--severity <S>] [--summary <S>]
│   │                   [--alias <A>] [--deadline <DATE>] [--estimated-time <HOURS>]
│   │                   [--remaining-time <HOURS>] [--work-time <HOURS>]
│   │                   [--whiteboard <W>] [--url <U>] [--target-milestone <M>]
│   │                   [--reset-assigned-to] [--reset-qa-contact]
│   │                   [--flag <F>...] [--blocks-add <IDs>]
│   │                   [--blocks-remove <IDs>] [--depends-on-add <IDs>]
│   │                   [--depends-on-remove <IDs>] [--keywords-add <K>] [--keywords-remove <K>]
│   │                   [--cc-add <C>] [--cc-remove <C>] [--groups-add <G>] [--groups-remove <G>]
│   │                   [--see-also-add <URL>] [--see-also-remove <URL>]
│   │                   [--comment <BODY>] [--comment-file <PATH>] [--comment-private]
│   │                   [--comment-tag <TAG>...] [--minor-update]
│   │                   [--field <KEY=VALUE>...] [--field-json <PATH>]
│   │                   [--expect-unchanged-since <TIMESTAMP>] [--receipt-file <PATH>]
│   ├── resolve <ID...> [--status <STATUS>] [--as <RESOLUTION>] [--comment <BODY>] [--comment-file <PATH>]
│   │                   [--comment-private] [--expect-unchanged-since <TIMESTAMP>] [--receipt-file <PATH>]
│   ├── close <ID...> [--status <STATUS>] [--as <RESOLUTION>] [--comment <BODY>]
│   │                 [--comment-file <PATH>] [--comment-private]
│   │                 [--expect-unchanged-since <TIMESTAMP>] [--receipt-file <PATH>]
│   ├── reopen <ID...> [--status <STATUS>] [--comment <BODY>] [--comment-file <PATH>]
│   │                  [--comment-private] [--expect-unchanged-since <TIMESTAMP>] [--receipt-file <PATH>]
│   └── dup <ID> <TARGET> [--comment <BODY>] [--comment-file <PATH>] [--comment-private]
│                       [--expect-unchanged-since <TIMESTAMP>] [--receipt-file <PATH>]
├── comment
│   ├── list <BUG_ID>... [--permissive] [--since <DATE>] [--fields <F>] [--exclude-fields <F>]
│   ├── add <BUG_ID> [--body <TEXT>] [--body-file <PATH>] [--private]
│   ├── tag <COMMENT_ID> [--add <TAG>...] [--remove <TAG>...]
│   └── search-tags <QUERY>
├── attachment
│   ├── list <BUG_ID>... [--permissive] [--fields <F>] [--exclude-fields <F>]
│   ├── view <ATTACHMENT_ID> [--fields <F>] [--exclude-fields <F>]
│   ├── download <ATTACHMENT_ID> [--bug <ID>] [--ignore-obsolete] [-o|--out <FILE>] [--out-dir <DIR>]
│   ├── upload <BUG_ID>... <FILE> [--summary <S>] [--content-type <MIME>] [--comment <BODY>]
│   │                          [--comment-file <PATH>] [--comment-private]
│   │                          [--private|--no-private] [--patch|--no-patch] [--flag <F>...]
│   └── update [<ATTACHMENT_ID>] [--from-json <PATH>]
│                               [--summary <S>] [--file-name <N>] [--content-type <MIME>]
│                               [--obsolete|--no-obsolete] [--patch|--no-patch]
│                               [--private|--no-private] [--flag <F>...]
├── product
│   ├── list [--type <TYPE>] [--fields <F>] [--exclude-fields <F>]
│   ├── view <NAME> [--fields <F>] [--exclude-fields <F>]
│   ├── create [--from-json <PATH>] [--name <N>] [--description <D>] [--version <V>] [--is-open <BOOL>]
│   └── update [<NAME>] [--from-json <PATH>] [--description <D>] [--default-milestone <M>] [--is-open <BOOL>]
├── field
│   ├── aliases [--fields <F>] [--exclude-fields <F>]
│   └── list [<FIELD_NAME>] [--fields <F>] [--exclude-fields <F>]
├── user
│   ├── search <QUERY> [--details] [--fields <F>] [--exclude-fields <F>]
│   ├── create [--from-json <PATH>] [--email <E>] [--full-name <N>] [--password <P>] [--login <L>]
│   └── update [<USER>] [--from-json <PATH>] [--real-name <N>] [--email <E>] [--disable-login <BOOL>]
│                      [--login-denied-text <T>]
├── group
│   ├── add-user --group <G> --user <U>
│   ├── remove-user --group <G> --user <U>
│   ├── list-users --group <G> [--details] [--fields <F>] [--exclude-fields <F>]
│   ├── view <GROUP> [--fields <F>] [--exclude-fields <F>]
│   ├── create [--from-json <PATH>] [--name <N>] [--description <D>] [--is-active <BOOL>]
│   └── update [<GROUP>] [--from-json <PATH>] [--description <D>] [--is-active <BOOL>]
├── whoami [--fields <F>] [--exclude-fields <F>]
├── auth
│   ├── login --email <EMAIL> [--password <PASSWORD> | --password-env <ENV> | --password-stdin] [--restrict-login]
│   └── logout
├── server
│   ├── info [--fields <F>] [--exclude-fields <F>]
│   └── capabilities [--fields <F>] [--exclude-fields <F>]
├── classification
│   ├── list [--fields <F>] [--exclude-fields <F>]
│   └── view <NAME> [--fields <F>] [--exclude-fields <F>]
├── component
│   ├── list --product <P> [--fields <F>] [--exclude-fields <F>]
│   ├── view <PRODUCT> <COMPONENT> [--fields <F>] [--exclude-fields <F>]
│   ├── create [--from-json <PATH>] [--product <P>] [--name <N>] [--description <D>] [--default-assignee <E>]
│   └── update [--from-json <PATH>] [--product <P>] [--component <C>]
│              [--description <D>] [--default-assignee <E>] [--is-active <BOOL>]
├── config
│   ├── import-bugzillarc [--path <FILE>]
│   ├── update-server <NAME> [--url <URL>] [--email <EMAIL>] [--auth-method <METHOD>]
│   │                 [--api-key <KEY> | --api-key-env <ENV_VAR> | --api-key-command <JSON_ARGV>]
│   │                 [--tls-insecure | --tls-ca-cert <PATH> | --tls-pin-sha256 <PIN> | --tls-pin-now]
│   │                 [--tls-insecure-acknowledged] [--clear <FIELD>]
│   ├── set-server <NAME> --url <URL> [--api-key <KEY> | --api-key-env <ENV_VAR> | --api-key-command <JSON_ARGV>] [--email <EMAIL>] [--auth-method <METHOD>]
│   │                     [--tls-insecure [--tls-insecure-acknowledged]] [--tls-ca-cert <PATH>] [--tls-pin-sha256 <PIN>] [--tls-pin-now] [--tls-pin-clear]
│   ├── set-keyring <NAME> [--service <S>] [--account <A>] [--api-key-env <ENV> | --api-key-stdin]
│   ├── unset-keyring <NAME>
│   ├── migrate-to-keyring <NAME> [--service <S>] [--account <A>] --yes
│   ├── set-default <NAME>
│   ├── remove-server <NAME>
│   ├── rename-server <OLD> <NEW>
│   └── show [--fields <F>] [--exclude-fields <F>]
├── template
│   ├── save <NAME> [--product <P>] [--component <C>] [--version <V>] [--priority <P>]
│   │               [--severity <S>] [--assignee <A>] [--op-sys <OS>] [--rep-platform <PLAT>]
│   │               [--description <D>] [--url <U>] [--whiteboard <W>]
│   │               [--target-milestone <M>]
│   │               [--deadline <DATE>] [--cc <C>...] [--keywords <K>...]
│   │               [--groups <G>...] [--flag <F>...]
│   ├── list [--fields <F>] [--exclude-fields <F>]
│   ├── show <NAME> [--fields <F>] [--exclude-fields <F>]
│   ├── update <NAME> [--product <P>] [--component <C>] [--version <V>] [--priority <P>]
│   │                 [--severity <S>] [--assignee <A>] [--op-sys <OS>] [--rep-platform <PLAT>]
│   │                 [--description <D>] [--url <U>] [--whiteboard <W>]
│   │                 [--target-milestone <M>]
│   │                 [--deadline <DATE>] [--cc <C>...] [--keywords <K>...]
│   │                 [--groups <G>...] [--flag <F>...] [--clear <FIELD>]
│   └── delete <NAME>
├── query
│   ├── save <NAME> (--from-url <URL> | --search <Q> |
│   │               [--product <P>...] [--component <C>...] [--status <S>...]
│   │               [--assignee <A>...] [--creator <C>...] [--priority <P>...] [--severity <S>...]
│   │               [--resolution <R>...] [--version <V>...] [--op-sys <OS>...] [--platform <P>...]
│   │               [--whiteboard <W>] [--target-milestone <M>...] [--qa-contact <Q>...]
│   │               [--url <U>] [--tag <TAG>...])
│   │               [--limit <N>] [--fields <F>] [--exclude-fields <F>]
│   │               [--created-since <D>] [--changed-since <D>] [--sort <FIELD>] [--order asc|desc]
│   ├── list [--fields <F>] [--exclude-fields <F>]
│   ├── show <NAME> [--fields <F>] [--exclude-fields <F>]
│   ├── update <NAME> (--from-url <URL> |
│   │                 (--search <Q> | [--product <P>...] [--component <C>...]
│   │                 [--status <S>...] [--assignee <A>...] [--creator <C>...] [--priority <P>...]
│   │                 [--severity <S>...] [--resolution <R>...] [--version <V>...] [--op-sys <OS>...]
│   │                 [--platform <P>...] [--whiteboard <W>...] [--target-milestone <M>...]
│   │                 [--qa-contact <Q>...] [--url <U>...] [--tag <TAG>...]) [--clear <FIELD>])
│   │                 [--limit <N>] [--fields <F>] [--exclude-fields <F>] [--created-since <D>]
│   │                 [--changed-since <D>] [--sort <FIELD>] [--order asc|desc]
│   ├── delete <NAME>
│   ├── snapshot <NAME> <FILE>
│   ├── compare <NAME> <FILE> [--explain-left]
│   └── run <NAME> [--limit <N>] [--offset <N>] [--paginate] [--count]
│                  [--fields <F>] [--exclude-fields <F>] [--server <NAME>]
│                  [--product <P>...] [--component <C>...] [--status <S>...]
│                  [--priority <P>...] [--severity <S>...] [--assignee <A>...] [--creator <C>...]
│                  [--resolution <R>...] [--version <V>...] [--op-sys <OS>...] [--platform <P>...]
│                  [--whiteboard <W>...] [--target-milestone <M>...] [--qa-contact <Q>...]
│                  [--url <U>...] [--tag <TAG>...]
│                  [--created-since <D>] [--changed-since <D>] [--sort <FIELD>] [--order asc|desc]
├── skills
│   ├── list [--agent <standard|bob|codex|claude|all>
│   │         (--global | --project <PATH>)]
│   └── install --agent <standard|bob|codex|claude|all>
│               (--global | --project <PATH>)
├── completion <bash|zsh|fish|powershell>
└── schema [NAME | --commands | --for <COMMAND>]
```

---

## `bzr bug` -- Bug Operations

### `bzr bug list`

List bugs matching filter criteria.

```bash
bzr bug list --product Fedora --status ASSIGNED --limit 20
bzr bug list --assignee user@example.com
bzr bug list --product Fedora --fields id,summary,status
bzr bug list --tag triage --fields id,summary,tags
bzr bug list --product Fedora --fields id,summary,cf_release
# Select table columns
bzr bug list --product Fedora --fields id,priority,severity,status,summary
bzr bug list --id 100 --id 200 --id 300
bzr bug list --status NEW --status ASSIGNED          # OR: match either status
bzr bug list --status '!CLOSED'                      # NOT: exclude CLOSED
bzr bug list --status NEW --status '!VERIFIED'       # mixed positive and negated
bzr bug list --summary "kernel panic" --product Kernel  # substring on summary
bzr bug list --product Firefox --changed-since 2026-04-01  # filter by date range
```

In JSON and NDJSON bug objects, present `component` and `version` values are
always arrays of strings. Stock Bugzilla scalar responses normalize to
one-element arrays; Red Hat-style empty, single, and multi-value arrays are
preserved in server order. Missing values remain `null`. Table and detail
output joins multiple values with `, `.

Filter flags (`--product`, `--component`, `--status`, `--assignee`, `--creator`, `--priority`, `--severity`) are repeatable for OR semantics and support a `!` prefix for negation (NOT). Assignee and creator values match login substrings; negation excludes every matching substring, and a bare `!` is rejected.

`--status-whiteboard-type`, `--url-type`, and `--email-type` select a Bugzilla boolean-chart operator (`substring`, `notsubstring`, `regexp`, `notregexp`, `anywords`, `allwords`, `nowords`, `equals`, or `notequals`) for their corresponding filters. An explicit type cannot be combined with a `!`-prefixed value; select a negating operator instead.

`--summary` is the structured counterpart to [`bzr bug search`](#bzr-bug-search): it does a substring match against the bug's Summary field across all states (open and closed), whereas `bzr bug search` uses Bugzilla's quicksearch and defaults to open bugs only.

| Option | Required | Default | Description |
|--------|----------|---------|-------------|
| `--product <P>` | No | | Filter by product name (repeatable; `!` prefix to exclude) |
| `--component <C>` | No | | Filter by component name (repeatable; `!` prefix to exclude) |
| `--status <S>` | No | | Filter by status (repeatable; `!` prefix to exclude) |
| `--assignee <A>` | No | | Filter by assignee login substring (repeatable; `!` prefix excludes substring matches; bare `!` is invalid) |
| `--creator <C>` | No | | Filter by creator login substring (repeatable; `!` prefix excludes substring matches; bare `!` is invalid) |
| `--priority <P>` | No | | Filter by priority (repeatable; `!` prefix to exclude) |
| `--severity <S>` | No | | Filter by severity (repeatable; `!` prefix to exclude) |
| `--id <ID>` | No | | Filter by bug IDs (comma-separated or repeatable; `!` negation not supported) |
| `--alias <A>` | No | | Filter by bug alias |
| `--summary <S>` | No | | Substring match on the Summary field (matches all bug states) |
| `--status-whiteboard-type <TYPE>` | No | | Boolean-chart operator for `--whiteboard`; cannot be combined with a `!`-prefixed value. |
| `--url-type <TYPE>` | No | | Boolean-chart operator for `--url`; cannot be combined with a `!`-prefixed value. |
| `--email-type <TYPE>` | No | | Boolean-chart operator for `--assignee`, `--creator`, and `--qa-contact`; cannot be combined with a `!`-prefixed value. |
| `--limit <N>` | No | 50 | Max results |
| `--offset <N>` | No | | Skip the first N matches (manual paging past `--limit`). Mutually exclusive with `--paginate`; cannot be combined with `--count` or with `--limit 0` when N is nonzero. |
| `--paginate` | No | | Fetch successive pages when the effective limit is positive. Cannot be combined with `--count`. |
| `--count` | No | | Print only the count of matching bugs — an integer (table) or `{"count": N}` (JSON). Fetches ids only and lifts the row limit, so the count reflects all matches (bounded by the server's max-results setting). Ignores `--fields`, `--limit`, and `--sort`. |
| `--fields <F>` | No | | Comma-separated built-in fields or Bugzilla custom fields named `cf_*` requested from the server; in table output, selects which columns to show (in order). Under `--json`, the object contains only the selected fields (gh-style; `id` is included only when requested). A selection that resolves to no known fields is rejected with exit code 7 rather than emitting an empty object. |
| `--exclude-fields <F>` | No | | Comma-separated fields dropped from the server request; in table output, removes those columns. Under `--json`, the object omits the dropped fields (including custom `cf_*` fields and `id`, when excluded). Excluding every field is rejected with exit code 7 rather than emitting `{}`. |
| `--created-since <DATE>` | No | | Filter to bugs whose `creation_time` is `>= DATE`. See [Date format](#date-format) below. |
| `--changed-since <DATE>` | No | | Filter to bugs whose `last_change_time` is `>= DATE`. See [Date format](#date-format) below. |
| `--sort <FIELD>` | No | | Sort results by `FIELD` (e.g. `last_change_time`, `priority`, `bug_id`). Field-name aliases (`id`, `severity`, `status`, ...) are accepted. See [Result ordering](#result-ordering) below. |
| `--order asc\|desc` | No | `asc` | Sort direction; explicitly supplying it requires `--sort`. |

#### Result ordering

`--sort`/`--order` map to Bugzilla's `order` parameter and apply to `bug list`,
`bug search`, `bug my`, and `query run`. A `bug_id` tiebreaker is always
appended so ties resolve deterministically. **Absent `--sort`, results default
to a stable `bug_id` order** so identical runs return rows in the same order —
this means `bug search` no longer relies on Bugzilla's relevance ranking by
default; pass `--sort` to choose a different order. For `bug search --from-url`
and `query run`, an explicit `--sort` overrides any ordering carried by the URL
or saved query; otherwise the saved/URL order is preserved. `query save --sort`
persists an order into the saved query.

#### Pagination and truncation

`--limit` caps a single result window. `--offset <N>` and `--paginate` apply to
`bug list`, `bug search`, `bug my`, and `query run` and let you go past it:

`--limit 0` means an unbounded search. Combining it with a nonzero `--offset`
is rejected with exit code 7 instead of sending an ambiguous window to Bugzilla.

- **`--offset <N>`** skips the first `N` matches, so a window beyond the first
  `--limit` is retrievable. In a single search, advance the offset by the
  number of matches shown. An empty page means there are no more matches.
  For `bug my`, the offset applies separately to each selected category.
- **`--paginate`** uses a positive effective limit as the requested page
  size. To account for server-side page size caps, it advances by the number
  of rows the server returns. It emits the full result set after an empty
  page. A zero or unset effective limit uses a single unbounded request per search.
  (For `bug my`, each of the assigned/created/CC categories is paged
  independently and the union is de-duplicated.)

The two are mutually exclusive, and neither may be combined with `--count`
(which already reports the full total) — doing so exits 7.

**Truncation signal.** Bugzilla's search API returns no total-match count, so
bzr detects additional matches by requesting one row past a positive `--limit`.
`truncated: false` means no truncation was observed. A server cap can hide the
extra probe row, even for a bounded request. `--paginate` with a positive limit
exhausts matches from the effective initial offset, advancing through server-clamped
pages until an empty page. For all matches, use a saved query or URL without a
retained nonzero offset and check `meta.offset`. Unbounded requests can also be
silently capped by the server.

- **JSON** results include top-level `meta` alongside unchanged `data`:
  `{"truncated":true,"limit":50,"offset":0,"next_offset":50}`. The flag is
  present as true or false. Limit is included when set (including zero); offset
  is the effective initial request offset, default zero. `next_offset` appears
  only when another page was observed, including imported/saved query windows.
  A completed `--paginate` result reports false and its initial window.
- **NDJSON** keeps stdout as bare bug records. Truncation emits one compact stderr
  object such as `{"event":"truncated","truncated":true,"limit":50,"offset":0,"next_offset":50}`.
  It replaces prose and is automatic, without `--progress`. A complete result
  emits no truncation event. Explicit progress remains a separate opt-in channel.
  The `progress-event` schema covers this object and the progress events.
- **Table** output appends the existing footer with `--paginate` and the next
  `--offset`. JSON retains the same human-readable stderr guidance.

For combined `bug my --all` or `bug my --created --cc`, metadata is
`{"truncated":true,"categories":{"created":{"truncated":false,"limit":2,"offset":0},"cc":{"truncated":true,"limit":2,"offset":0,"next_offset":2}}}`.
Only queried categories appear; each has its own flag and applicable cursor.
There is no aggregate offset/limit/next_offset for the deduplicated union, and
human guidance recommends `--paginate`. A single-category invocation uses the
ordinary search shape. Count results retain their existing shape without metadata.

`bug links` JSON includes `meta: {"truncated":false,"limit":1000}` even for an
empty traversal. The flag becomes true when the cap prevents visiting another
distinct related bug; no traversal offset or next_offset exists. Truncated NDJSON
links emits the same automatic `truncated` stderr event with these fields, leaving stdout records bare.

#### Date format

`--created-since` and `--changed-since` accept ISO 8601 datetimes (`YYYY-MM-DDTHH:MM:SS`, `YYYY-MM-DDTHH:MM:SSZ`, or `YYYY-MM-DDTHH:MM:SS±HH:MM`) or a bare `YYYY-MM-DD`. Bare dates are treated as `00:00:00 UTC`. Fractional seconds, week dates, and ordinal dates are rejected with exit code 7. The same validator is used by `bzr bug history --since` and `bzr comment list --since`.

#### Field selection and custom fields

`--fields` accepts built-in bug fields and Bugzilla custom fields whose names
start with `cf_`. It also accepts the readable RHBZ extension fields
`target_release` and `sub_components`. None are fetched by default; request
them explicitly, for example `--fields id,summary,target_release`. If a stock
or RHBZ server omits a requested dynamic field, it is omitted from JSON output
and rendered as an empty table cell. Unknown names other than these extensions
and `cf_*` fields warn or fail as described above.

#### Additional field filters (issue #158)

Eight additional field filters are accepted, each repeatable for OR
within a field, AND across fields, with `!`-prefix to invert:

| Flag | Match style | Negation operator |
| --- | --- | --- |
| `--whiteboard` | substring | `notsubstring` |
| `--target-milestone` | exact | `notequals` |
| `--version` | exact | `notequals` |
| `--op-sys` | exact | `notequals` |
| `--platform` | exact | `notequals` |
| `--resolution` | exact (empty matches open) | `notequals` |
| `--qa-contact` | login substring | `nowordssubstr` |
| `--url` | substring | `notsubstring` |

Use `--status-whiteboard-type`, `--url-type`, or `--email-type` to send one
of Bugzilla's explicit boolean-chart operators for the corresponding values.

Examples:

```sh
bzr bug list --whiteboard 'needs-review'
bzr bug list --whiteboard '!wip' --resolution '!FIXED'
bzr bug list --version 9.4 --version 9.5 --op-sys Linux
```

`platform` is the canonical Bugzilla hardware-field name for search, bug
objects, create, update, and clone. Schema 3.0.8 publishes and accepts only the
canonical `platform` spelling.

### `bzr bug view`

Display detailed information about one or more bugs.

Structured output includes `groups` for the bug's current group restrictions.
It also includes numeric `estimated_time` and `remaining_time` values when the
authenticated caller may view Bugzilla time-tracking fields; when the server
withholds those fields, bzr omits their keys instead of emitting `null` or
failing the read. All three are selectable with `--fields`, for example
`--fields groups,estimated_time,remaining_time`.

Bug reads retain `alias` and `see_also` as arrays of strings in JSON/NDJSON,
including empty arrays when unset or not returned. Both support `--fields` and
`--exclude-fields` in bug view and list/search output (for example,
`bug search "memory leak" --fields id,alias,see_also`). Selected table columns
join their values with commas; detail rows appear when populated. Default list
table columns are unchanged.

The detail view includes the bug's `target_milestone` and `flags` when set.
Each flag renders as `name` + status token, with the requestee in parentheses
when present (e.g. `review+`, `needinfo?(qa@example.com)`) — the same syntax
`--flag` accepts. The Target Milestone row is omitted when the milestone is
unset (Bugzilla's `---` sentinel) and the Flags row is omitted when there are
no flags; under `--json` both are always present (the raw `target_milestone`
string and the full flag objects, including `setter`). Both are selectable via
`--fields` (e.g. `--fields id,flags`).

Under `--json` the returned object is trimmed to the selected fields
(gh-style) on every transport, since trimming happens client-side after
the fetch. On XML-RPC servers, single-bug `bzr bug view` fetches the full
bug regardless of `--fields`/`--exclude-fields`, so there the selection
only controls which detail rows (table) or object keys (JSON) appear, not
what is sent over the wire.

```bash
bzr bug view 12345
bzr bug view 12345 12346 12347
bzr bug view 12345 my-alias 12347 --permissive
bzr bug view 12345 --web
bzr --json bug view 12345
bzr --json bug view 12345 12346 | jq '.data.bugs[].summary'
bzr bug view my-alias --fields id,summary,assigned_to
```

| Option | Required | Description |
|--------|----------|-------------|
| `<IDS>...` | Yes | One or more bug IDs or aliases. Aliases and numeric IDs may be mixed. |
| `--web` | No | In table mode, open each bug's web page (`show_bug.cgi?id=<ID>`) on the active server in the default browser instead of printing its record. Uses an explicit inline URL first, otherwise the selected named/default profile — no network call or authentication, so it works before credentials are set. The inline path reads no profile. When stdout is not a terminal or no display is available (headless / SSH without X), the URL is printed to stdout and the command exits 0 instead of opening a browser. With `--quiet`, the URL is resolved silently and the browser stays closed. `--fields` and `--permissive` are ignored with `--web`. |
| `--permissive` | No | Multi-ID only. Continue past per-bug failures, surfacing them as `Bug #N — UNAVAILABLE` placeholder rows (table) or entries in `failed` (JSON). Exit 0 even if some bugs fail. Has no effect on session-wide failures (transport, auth, security) — those still bail. Setting `--permissive` with a single ID returns input-validation error (exit 7). |
| `--fields <F>` | No | Comma-separated built-in fields or Bugzilla custom fields named `cf_*` requested from the server; in table output, selects which detail rows to show. Under `--json`, the object contains only the selected fields (gh-style; `id` is included only when requested). |
| `--exclude-fields <F>` | No | Comma-separated fields dropped from the server request; in table output, removes those detail rows. Under `--json`, the object omits the dropped fields (including custom `cf_*` fields and `id`, when excluded). |

For local inline `--web` links, `--server-url` must be an absolute HTTP(S) base URL
with a host and no query or fragment; invalid values exit 7. Ports and installation
subpaths are retained. Local inline links use the parsed URL: ASCII edge whitespace
and tab/newline characters are normalized, host names are normalized, and default
ports may be omitted.

If the server URL contains a [login](#logins-in-server-urls), the link does not, whether it is
printed or opened. A server that needs HTTP Basic authentication asks for it in the browser.

With `--web --json`, `data` is an array of `{"id": "12345", "url": "…"}` records,
including for one ID. `--output ndjson` emits one record per line. IDs stay as the original
strings or aliases in input order. These formats return URLs without launching a browser,
including at a terminal. `--quiet` suppresses these records and browser launching.
The `bug-web-url` schema describes each record.
Scripts spanning builds that report schema version `4.0.2` should check whether
`bzr schema bug-web-url` succeeds before expecting these structured web records.

**Output shapes:**

- **Single-ID, table:** detail block (status, priority, assignee, etc.).
- **Single-ID, `--json`:** `data` is the `Bug` object, trimmed to `--fields`/`--exclude-fields` when given (the full object otherwise). Read it as `.data` (e.g. `jq .data.status`).
- **Multi-ID, table:** one detail block per bug in argument order, separated by a `─` divider line. Inaccessible bugs (under `--permissive`) appear as `Bug #N — UNAVAILABLE` blocks.
- **Multi-ID, `--json`:** `data` is the object `{"bugs": [...], "failed": [...]}`. The `failed` array is always present (empty when there are no failures) so `jq` consumers can rely on `.data.bugs[]` regardless of whether `--permissive` was passed.

**Current field-selection behavior:** On a successful single-ID JSON fetch,
`bug view` accepts an all-unknown `--fields` list, warns on stderr, and exits 0:

```sh
bzr --json bug view 12345 --fields definitely_not_a_bug_field
echo $?
# 0
```

The JSON envelope's `data` is `{}`; the entire stdout document is still the
JSON envelope. The one-line stderr warning is:

```text
warning: ignoring unknown field(s): definitely_not_a_bug_field
```

A zero exit therefore does not prove the include names were valid; check stderr.
When projecting bug records, the list-style commands (`bzr bug list`, `bzr bug my`,
`bzr bug search`, and `bzr query run`) instead exit 7 for an all-unknown include list.

Dynamic Bugzilla `cf_*` fields are recognized selections. For example,
`bzr --json bug view 12345 --fields cf_example` selects that custom field when
the server returns it. If the server omits it, `data` can still be `{}` with
exit 0 and no unknown-field warning; an absent custom value is not an unknown name.

An empty projection from exclusions is also lenient: on a successful fetch,
`bzr --json bug view 12345 --fields id --exclude-fields id` emits `data: {}`
and exits 0 without an unknown-field warning. That warning checks include names,
not whether exclusions remove the selected keys.

**Next major release (scheduled):**
[ADR 0243](adr/0243-bug-view-empty-projection-next-major.md) records the decision
to return input-validation exit 7 for all-unknown `--fields` when projecting bug
records, under [ADR 0010](adr/0010-uniform-fields-projection.md). This change is
not implemented yet. Valid dynamic fields remain valid; the decision does not
change exclusion-driven empty projections or the `--web` path.

### `bzr bug search`

Search bugs using Bugzilla's quicksearch syntax, or execute a search from a Bugzilla buglist.cgi URL.

```bash
bzr bug search "kernel panic"
bzr bug search "ALL kernel panic"                      # include closed/resolved bugs
bzr bug search "component:NetworkManager priority:high" --limit 10
bzr bug search "memory leak" --fields id,summary
bzr bug search "memory leak" --fields id,qa_contact
bzr bug search "memory leak" --fields id,summary,cf_release
bzr bug search --from-url "https://bugzilla.example.com/buglist.cgi?product=Firefox&bug_status=NEW"
bzr bug search --from-url "https://bugzilla.example.com/buglist.cgi?product=Firefox&bug_status=NEW" --save-as "my-query"
bzr bug search --from-url "https://bugzilla.example.com/buglist.cgi?known_name=my%20search&product=Firefox" --save-as
bzr bug search --saved-search "my triage list"
bzr bug search --saved-search "team list" --sharer 112233
```

> **Note:** Bugzilla's quicksearch defaults to OPEN bugs only. Prepend the bare token `ALL` to the query to include closed/resolved bugs. For a Summary-field-only substring match across all bug states with no quicksearch tokenization or status defaults at play, use [`bzr bug list --summary <text>`](#bzr-bug-list); quicksearch additionally searches description and comments, so `ALL <term>` is broader than `--summary <term>` against the same term.

Quicksearch uses REST in every API mode, including queries imported from URLs or
saved locally. With `--api xmlrpc` or a profile's top-level `api_mode = 'xmlrpc'`
preference, bzr warns once per search invocation, including `--paginate`.
Endpoint-bound detected/cached modes and ordinary Hybrid quicksearch
do not emit this override warning. Other raw URL parameters retain their existing
REST-routing warning. Empty results and REST errors remain authoritative; bzr
never retries quicksearch through XML-RPC. A working REST endpoint is required.

`--from-url` and the positional `<QUERY>` argument are mutually exclusive.

With `--save-as`, JSON and NDJSON stdout contains only the search result (including
`--count`). Successful save confirmations are omitted in these formats; the query is
still saved and save errors still fail the command. Table confirmations are unchanged.

`--saved-search` is a third, mutually exclusive query source: it runs a saved search stored in your Bugzilla account, which is unrelated to bzr's local saved queries (see [`bzr query`](#bzr-query----saved-query-management)).

> **Note:** Resolving a server-side saved search is a Red Hat Bugzilla extension. bzr checks the server's advertised extension list over the API mode in use before searching, and exits 15 when the server does not advertise it, rather than returning an unfiltered result — a stock Bugzilla accepts `savedsearch`/`sharer_id` and silently ignores them. Confirmed against Bugzilla 5.0.6, 5.2 and 5.3.3+: none implements the parameters. If the check itself cannot be completed, bzr says so distinctly instead of claiming the extension is absent; the structured error carries `capability_status` (`absent` or `undetermined`) so a script can tell the two apart. The check applies to `--saved-search`; parameters passed through `--from-url` (including a `buglist.cgi` saved-search URL) are forwarded verbatim and are **not** gated. `bzr server info` still reads the server version over REST, so it can fail on a REST-disabled deployment where this check now succeeds.

| Option | Required | Default | Description |
|--------|----------|---------|-------------|
| `<QUERY>` | No* | | Search query (quicksearch syntax) |
| `--from-url <URL>` | No* | | Execute a search from a Bugzilla buglist.cgi URL. Recognized parameters (product, component, status, etc.) are mapped to structured fields; unrecognized parameters (boolean charts, field-change filters) are passed through to the REST API verbatim. |
| `--save-as [NAME]` | No | | Save this URL query for future reuse. If `NAME` is omitted, uses the URL's `known_name` parameter as the query name. Requires `--from-url`. |
| `--saved-search <NAME>` | No* | | Run a saved search stored on the server (Bugzilla `savedsearch`). Mutually exclusive with `<QUERY>` and `--from-url`. Requires a Bugzilla with the Red Hat saved-search extension; exits 15 otherwise. |
| `--sharer <ID>` | No | | Numeric Bugzilla user ID of the account that shared the saved search (Bugzilla `sharer_id`). Requires `--saved-search`. |
| `--limit <N>` | No | 50 | Max results. When `--from-url` is used, the URL's own limit parameter takes precedence unless overridden here. |
| `--offset <N>` | No | | Skip the first N matches (manual paging past `--limit`). Mutually exclusive with `--paginate`; cannot be combined with `--count` or with `--limit 0` when N is nonzero. |
| `--paginate` | No | | Fetch successive pages when the effective limit is positive. Cannot be combined with `--count`. |
| `--count` | No | | Print only the count of matching bugs — an integer (table) or `{"count": N}` (JSON). Counts all matches (bounded by the server's max-results setting). |
| `--fields <F>` | No | | Comma-separated built-in fields or Bugzilla custom fields named `cf_*` requested from the server; in table output, selects which columns to show (in order). Under `--json`, the object contains only the selected fields (gh-style; `id` is included only when requested). A selection that resolves to no known fields is rejected with exit code 7 rather than emitting an empty object. |
| `--exclude-fields <F>` | No | | Comma-separated fields dropped from the server request; in table output, removes those columns. Under `--json`, the object omits the dropped fields (including custom `cf_*` fields and `id`, when excluded). Excluding every field is rejected with exit code 7 rather than emitting `{}`. |

*One of `<QUERY>`, `--saved-search`, or `--from-url` must be provided.

### `bzr bug history`

View the change history of one or more bugs, showing who changed which fields and when.

```bash
bzr bug history 12345
bzr bug history 12345 --since 2025-01-01
bzr --json bug history 12345
bzr bug history 12345 --output ndjson
bzr bug history 12345 12346 12347 --field status --field assignee
bzr bug history 12345 12346 --field target_milestone --permissive --json
bzr --json bug history 12345 --field status --fields when,new_value
```

| Option | Required | Description |
|--------|----------|-------------|
| `<ID>...` | Yes | Bug ID(s), read one at a time in argument order. A repeated ID is printed again. |
| `--since <DATE>` | No | Only show changes after this date (ISO 8601) |
| `--field <NAME>` | No | Only show changes to this field. Repeat it to match any of several fields. A blank name exits 7. |
| `--permissive` | No | Multi-ID only: report missing or inaccessible bugs on stderr and exit 0 instead of aborting. With a single ID, exits 7. |
| `--fields <F>` | No | Comma-separated JSON keys to keep (`--json`/`ndjson` only). On a multi-ID call `bug_id` is kept regardless, with a note on stderr. See [Field Projection](#field-projection---fields----exclude-fields). |
| `--exclude-fields <F>` | No | Comma-separated JSON keys to drop (`--json`/`ndjson` only). Cannot drop `bug_id` on a multi-ID call. |

`--field` chooses changes; `--fields` chooses JSON keys. With both, the changes are
filtered first. Naming `bug_id` in `--fields` or `--exclude-fields` is accepted for
any number of IDs. A single-ID record has no such key, so there `--fields bug_id`
alone yields empty objects and `--exclude-fields bug_id` changes nothing.

`--field` compares names without regard to case and resolves the aliases bzr
accepts elsewhere, so `status` and `bug_status`, `severity` and `bug_severity`,
and `assignee` and `assigned_to` are the same. Custom `cf_*` fields work too.
Output keeps the name the server reported. Names are matched against the `field`
values history uses: flag changes appear as `flagtypes.name`, for example. A name
that history does not use matches nothing and is not an error.

With several IDs, table output puts a `Bug #N` header above each bug. `--json` and
`--output ndjson` stay flat, and each record also carries `bug_id`. Single-ID
records have no `bug_id`.

With `--permissive`, each skipped bug gets one line on stderr, followed by a line
such as `2 of 3 bugs could not be read`. The exit code is 0 even when every bug is
skipped; stdout is then `data: []` under `--json` and empty otherwise. Skipped bugs
do not appear on stdout. Authentication, transport, TLS and data-integrity failures
always abort, and so does the first per-bug failure without `--permissive`. If the
server answers with a different bug's history, the command exits 10.

A bug that exists but has no changes is a success: exit 0 with
`No history for bug #N.` or `data: []`. If the server's answer has no record for a
requested bug, the command exits 2 (`not_found`), for a single ID too; with several
IDs, `--permissive` skips that bug instead.

The default table output groups changes by entry (who/when, then the fields
changed). `--json` and `--output ndjson` instead emit **flattened change
records — one per changed field**; a single history entry that changed N fields
expands to N records sharing the same `when`/`who`/`comment_id`. Each record has
the shape:

```json
{"when": "2026-06-01T14:22:01Z", "who": "alice@example.com", "field": "status", "old_value": "NEW", "new_value": "ASSIGNED", "comment_id": null}
```

`old_value`/`new_value` are the removed/added values. Empty string means
Bugzilla reported nothing on that side; `null` means the server omitted the
value.

`comment_id` is the id of the comment that likely came with the change: the only
one with the same author and the same second. It is `null` when no comment matches
or several do. A match is likely, not certain. Bugzilla records no link between a
field change and the comment posted with it, so a comment that the same person
posted separately in that second is reported too. Read the comment before you
quote it as the reason. Without credentials, a server that shortens the names of
comment authors but not those in the history gives no match at all.

Populating `comment_id` requires a second API call per bug (its comments), made only for the
JSON family and unfiltered by `--since` or `--field`; if that fetch fails the command still
prints the records with `comment_id: null` and warns on stderr. See
`bzr schema history` for the published contract.

### `bzr bug possible-duplicates`

Check a proposed report before filing, or look for candidates for an existing bug.
This command only reads. It never creates a bug or changes relationships.

For an active bug, the bundled `bzr-find-related` skill combines this lookup
with `bug list --summary` across states and `bug links` for existing relationships.
It separates active, closed and uncertain matches. You can leave the bugs
unchanged, add a dependency in either direction or mark an active report as a
duplicate. The skill asks you to confirm a single preview before using the
guarded `bug update` or `bug dup` command.

```bash
bzr bug possible-duplicates --summary "Printer stops after suspend"
bzr --json bug possible-duplicates --summary "Printer stops" --product Core
bzr --output ndjson bug possible-duplicates --id 12345
```

Supply exactly one of `--summary TEXT` or `--id ID`. With a positive numeric ID,
bzr fetches that bug's summary and removes the bug itself from the results.
Optional `--product NAME` limits the **matching reports**. Bugzilla follows
duplicate links after matching, so a closed duplicate's summary can return its
visible original even when that original belongs to another product.

The table shows candidate ID, status, resolution and summary in server order.
JSON contains a `data` array. NDJSON emits one row per candidate.
`bzr schema duplicate-candidate` describes the `id`, `summary`, `status` and
`resolution` fields. An unresolved bug has an empty resolution. No candidates
returned means success with an empty array (no NDJSON rows). Visibility, server
limits, indexing delays and ranking can all omit matches. Review the candidates
before deciding whether to file.

On stock Bugzilla 5.0 and later the lookup uses XML-RPC in every API mode,
including `--api rest`. Use an API key or anonymous access where supported.
A REST login token cannot authorize the lookup (exit 9). Pairing a token
with an explicit `--api xmlrpc` or `--api hybrid` is a configuration error (exit 3).

- Exit 7 covers unsearchable summaries, including those fetched by ID. Give
  `--summary` a word longer than two characters after trimming punctuation
  from the ends. Blank product names are invalid.
- Exit 15 indicates unavailable XML-RPC (HTTP 404, 405 or 410, or unknown
  method fault -32601). Verify the server URL and XML-RPC support.
- Other faults and transport errors keep their usual failure codes.
  Incomplete or malformed candidate data fails with exit 4. A failed check
  gives no evidence about the presence of duplicates.

### `bzr bug links`

Print a bug's relationship graph: one record per related bug across all six
Bugzilla relationship types. Read-only; works against public servers without an
API key.

```bash
bzr bug links 12345
bzr bug links 12345 --recursive --depth 2 --output ndjson
bzr bug links 12345 --relation depends_on
bzr --json bug links 12345
bzr --json bug links 12345 --fields id,relation
```

| Option | Required | Default | Description |
|--------|----------|---------|-------------|
| `<ID>` | Yes | | Bug ID |
| `--recursive` | No | | Walk the relationship graph breadth-first instead of one hop |
| `--depth <N>` | No | 1 | Maximum hop distance from the root (`1`–`10`); requires `--recursive`. Values outside the range, or `--depth` without `--recursive`, are usage errors (exit 2). |
| `--relation <TYPE>` | No | | Restrict traversal and output to one relationship type. One of `depends_on`, `blocks`, `dupe_of`, `duplicates`, `regressed_by`, `regressions`; an unknown value is a usage error (exit 2). |
| `--fields <F>` | No | | Comma-separated JSON keys to keep (`--json`/`ndjson` only). See [Field Projection](#field-projection---fields----exclude-fields). |
| `--exclude-fields <F>` | No | | Comma-separated JSON keys to drop (`--json`/`ndjson` only). |

Field selection trims the records only: `meta` and the truncation notice stay complete.

Each record has the shape:

```json
{"id": 12346, "relation": "depends_on", "direction": "out", "depth": 1, "summary": "...", "status": "NEW"}
```

`bzr schema bug-link` prints the schema of one record. `summary` and `status` are
`null` when the server does not return them.

The six relationship types and their fixed `direction` (the orientation relative
to the queried bug `N`):

| relation | direction | meaning |
|----------|-----------|---------|
| `depends_on` | `out` | N depends on the related bug |
| `blocks` | `in` | the related bug depends on N |
| `dupe_of` | `out` | N is a duplicate of the related bug |
| `duplicates` | `in` | the related bug is a duplicate of N |
| `regressed_by` | `out` | N was regressed by the related bug |
| `regressions` | `in` | the related bug is a regression caused by N |

Walking only `out` edges yields a dependency/root-cause tree; only `in` edges
yields the dependents/impact tree. `regressed_by`, `regressions`, and
`duplicates` are BMO/reverse-computed fields; servers that do not return them
simply omit those records.

Traversal is bounded: depth (`1`–`10`), per-request id chunking (≤100 ids per
request), and a total cap of 1000 distinct related bugs. When the cap prevents
visiting another distinct related bug, traversal stops, the records found so far
are emitted, and a truncation notice is written to stderr. Each bug is emitted
once, at its first (minimal) depth; cycles are followed only once. A root id that cannot be fetched (nonexistent or no read
permission) fails like `bzr bug view` — exit 2 when the server reports no such
bug, exit 4 when it reports an access error; inaccessible related bugs are
skipped silently. The root is read on Bugzilla's direct endpoint so that it can
fault at all; a stock Bugzilla answers both an absent id (`101`) and a
restricted one (`102`) with an error rather than an empty result, so exit 4 is
the usual outcome for both. See ADR-0060. In table mode, a root with no
in-scope relationships prints `No related bugs for #<id>.`.

### `bzr bug blockers`

Find the open bugs holding up one bug. Start with a positive numeric ID.
Public bugs need no credential.

```bash
bzr bug blockers 12345
bzr --json bug blockers 12345 --depth 2 --max-bugs 20
bzr schema bug-blockers
```

The walk follows `depends_on` breadth first, starting at the root even if
it is resolved. An explicit empty resolution means open. A nonempty one stops
that branch. Each open blocker appears once, with a shortest path from the root.
Ties use the first path in numeric order. The table's **OPEN CHILDREN** column
shows whether that blocker has direct open prerequisites of its own.

- `--depth N` limits hops from the root (1–10, default 5).
- `--max-bugs N` limits distinct reads (1–100, default 100), including the root
  and failed reads. Shared dependencies reuse the first observation.
  These are sequential reads, so state can change during the walk.

JSON wraps one report in `.data`. NDJSON prints the same report on one line
without the envelope. The report contains `root`, `complete`, `blockers` and
`issues`. A blocker has `id`, `path` (including both ends), `status`, `summary`
and `has_open_blockers`. The last field is true for a known open child, false
when the direct dependencies are known to be clear, and null when uncertain.

**Check `complete` before interpreting an empty list.** Partial reports exit 0
and include issues with a `kind`, `path` and `detail`.

- `inaccessible` indicates Bugzilla error 102 for anonymous access or after
  a fresh credential check. With credentials, configure the account email
  for `valid_login`. A failed or unavailable proof yields `undetermined`,
  as does a missing prerequisite resolution.
- `not_found` reports error 101. Other lookup and protocol errors abort the
  command without printing a partial report.
- `cycle` shows a path returning to an earlier ID. `depth_limit` and
  `bug_limit` show the first unread dependency for each cut parent.

### `bzr bug adjacency`

Retrieve bounded dependency adjacency for one or more bug IDs or aliases. It
is read-only and works against public bugs without an API key.

```bash
bzr bug adjacency 12345 release/2026
bzr --json bug adjacency 12345 release/2026 missing-alias
bzr bug adjacency 00123 123 release/2026 --output ndjson
bzr schema bug-adjacency
```

| Argument | Required | Description |
|----------|----------|-------------|
| `<ID_OR_ALIAS>...` | Yes | One through 100 bug IDs or exact aliases. Decimal IDs must fit in a signed 64-bit integer; an empty value, more than 100 values, or a larger decimal ID is an input-validation error (exit 7). |

There are no command-specific flags: field selection, recursion, direction
selection, and a permissive switch are deliberately unsupported. The command
keeps every positional occurrence in `requests`, including duplicates and
leading-zero spellings. It fetches distinct numeric IDs in numeric order, then
distinct exact aliases in lexical order. Canonical `bugs` are deduplicated and
sorted by numeric `id`; each `blocks` and `depends_on` array is sorted and
deduplicated.

Table output has a `Requests` section with `REQUESTED` and `RESULT` columns in
argument order, followed by `Canonical bugs` in numeric-ID order. The canonical
table always includes the fixed fields `ID`, `SUMMARY`, `STATUS`, `RESOLUTION`,
`PRODUCT`, `VERSION`, `ASSIGNEE`, `LAST CHANGE TIME`, `TARGET MILESTONE`,
`BLOCKS`, and `DEPENDS ON`; the two adjacency columns are complete,
comma-separated ID lists.

Under `--json`, the usual `4.0.27` envelope contains a closed result object:

```json
{
  "schema_version": "4.0.27",
  "data": {
    "requests": [
      {"requested": "00123", "bug_id": 123},
      {"requested": "release/2026", "bug_id": 123},
      {"requested": "missing-alias", "error": {"type": "not_found", "api_code": 100}}
    ],
    "bugs": [
      {
        "id": 123,
        "summary": "Example",
        "status": "NEW",
        "resolution": null,
        "product": "Example Product",
        "version": "unspecified",
        "assigned_to": "owner@example.invalid",
        "last_change_time": "2026-08-29T00:00:00Z",
        "target_milestone": "---",
        "blocks": [200, 300],
        "depends_on": [10, 20]
      }
    ]
  }
}
```

Each request entry has exactly `requested` plus either `bug_id` or `error`.
The only per-request errors are `{"type":"not_found","api_code":100}` for
an invalid alias, `not_found`/`101` for an invalid numeric ID, and
`{"type":"inaccessible","api_code":102}` for an access-denied bug. An
all-failure or mixed result still exits zero. The closed payload is published by
`bzr schema bug-adjacency`.

`--output ndjson` emits the entire `requests`/`bugs` result as one compact,
bare record: it has no `schema_version` envelope or `.data` wrapper. All other
API, authentication, TLS, transport, redirect, and malformed-response failures
remain command-fatal. Output is buffered, so a fatal failure writes no partial
result to stdout.

### `bzr bug tag`

Add or remove personal tags through Bugzilla's XML-RPC `Bug.update_tags`
operation. Supply at least one `--add` or `--remove` value.

```bash
bzr --api xmlrpc bug tag 12345 --add triage
bzr --api xmlrpc bug tag 12345 --add needs-review --remove stale
```

The command requires an API key and does not fall back to REST; REST-only login
tokens are not supported. Use
`bzr --api xmlrpc bug list --tag <TAG>` to find tagged bugs.

`--dry-run` previews the change without connecting or reading credentials. A
list that is not requested is left out of `changes`:

```json
{"resource": "bug", "action": "dry-run", "ids": [12345],
 "changes": {"add": ["needs-review"], "remove": ["stale"]}}
```

### `bzr bug external-bug`

Manage configured RHBZ ExternalBugs links through the `ExternalBugs` XML-RPC
extension. Every operation requires an API key and a server advertising that
extension; stock Bugzilla is refused with exit 15 before a mutation request.

```bash
bzr bug external-bug add 12345 --tracker 7 --external-id EXT-1 --status NEW --description created
bzr bug external-bug update 12345 --tracker 7 --external-id EXT-1 --status ASSIGNED --description updated
bzr bug external-bug remove 12345 --tracker 7 --external-id EXT-1
```

`--tracker` is the configured external-tracker ID, while `--external-id` is
the linked issue identifier. Add and update require non-empty `--status` and
`--description`; remove targets the same `(bug, tracker, external-id)` link.

`--dry-run` validates the arguments and prints a preview without connecting or
reading credentials. The preview is a `dry-run-result` (`bzr schema
dry-run-result`) whose `ids` holds the one bug ID given and whose `changes`
names the operation and the values as typed; it does not check that the bug,
tracker, or link exists:

```json
{"resource": "external_bug", "action": "dry-run", "ids": [12345],
 "changes": {"operation": "remove", "tracker_id": 7, "external_id": "EXT-1"}}
```

`add` and `update` previews also carry `status` and `description`. `--json`
wraps the preview in the usual envelope; `--output ndjson` prints it as one
bare line.

### `bzr bug requests`

List pending flag requests visible to the caller, including attachment flags on open
or closed bugs. By default, show requests addressed to you. Choose `outgoing` for
requests you made. Use `--user` with a full login to inspect another user's queue
with your existing permissions. Logins match exactly, ignoring ASCII case.

```bash
bzr bug requests
bzr bug requests --direction outgoing
bzr --json bug requests --user alice@example.org --direction both
bzr --output ndjson bug requests --direction both
bzr schema flag-request
```

Each matching `?` contributes one row per selected direction. A self-request in
`both` appears twice. Rows are sorted oldest first by `modification_date`, the
last change to the flag in UTC. JSON puts the rows in `.data`. NDJSON writes a
bare object per line. Each row includes that date and these fields.

| Field | Meaning |
|-------|---------|
| `flag` | Flag name, without the pending marker |
| `direction` | `incoming` or `outgoing` relative to the selected login |
| `other_party` | Setter for incoming, requestee for outgoing, null if untargeted |
| `bug_id` | Parent bug ID |
| `attachment_id` | Attachment ID or null for a bug flag |

The command uses REST even in XML-RPC mode. It verifies supplied credentials.
Servers without native `whoami` require a configured email for `valid_login`.
A public server allows `--user` without credentials when the necessary searches,
metadata and full identities are visible. Anonymous reads refuse actors without domains,
which can be masked email addresses. Sign in to query a server with short logins.

Each direction pages through candidate bugs until an empty page, with a limit
of 10,000 pages. The command then reads attachment metadata once per candidate.
It checks individual flags and stops without printing a queue on failures, missing
required data or conflicting observations. Hidden records can be omitted silently
by the server. Changes during a scan can also go undetected.

Connection setup can probe identity separately. After setup, the command makes
one attempt per identity, search or attachment request, even with `--retry`.
For eligible inline reads, a transient failure can still set `error.retryable`
to true. In that case you can rerun the whole command.

### `bzr bug my`

Show bugs related to the authenticated user. Defaults to bugs assigned to you.

```bash
bzr bug my                    # bugs assigned to me
bzr bug my --created          # bugs I created
bzr bug my --cc               # bugs I'm CC'd on
bzr bug my --created --cc     # bugs I filed or am CC'd on, each listed once
bzr bug my --all              # all of the above
bzr bug my --status NEW --limit 20
bzr bug my --product Core --target-milestone 5.0 --changed-since 2026-04-01
bzr bug my --all --status '!CLOSED'         # all non-closed bugs
bzr bug my --status NEW --status ASSIGNED   # OR filter
bzr bug my --status NEW --status '!RESOLVED'  # mixed positive and negated
```

| Option | Required | Default | Description |
|--------|----------|---------|-------------|
| `--created` | No | | Show bugs I created (instead of assigned) |
| `--cc` | No | | Show bugs I'm CC'd on (instead of assigned) |
| `--all` | No | | Show all bugs related to me (assigned + created + CC'd) |
| `--status <S>` | No | | Filter by status (repeatable; `!` prefix to exclude) |
| `--product <P>` | No | | Filter by product (repeatable; `!` prefix to exclude) |
| `--component <C>` | No | | Filter by component (repeatable; `!` prefix to exclude) |
| `--priority <P>` | No | | Filter by priority (repeatable; `!` prefix to exclude) |
| `--severity <S>` | No | | Filter by severity (repeatable; `!` prefix to exclude) |
| `--created-since <DATE>` | No | | Filter to bugs created at or after this date. Accepts `YYYY-MM-DD`, `YYYY-MM-DDTHH:MM:SS`, `YYYY-MM-DDTHH:MM:SSZ`, or `YYYY-MM-DDTHH:MM:SS±HH:MM`; malformed input exits 7. |
| `--changed-since <DATE>` | No | | Filter to bugs last modified at or after this date. Same accepted forms as `--created-since`. |
| `--whiteboard <W>` | No | | Filter by Status Whiteboard substring (repeatable; `!` prefix to exclude) |
| `--target-milestone <M>` | No | | Filter by Target Milestone (repeatable; `!` prefix to exclude) |
| `--version <V>` | No | | Filter by version (repeatable; `!` prefix to exclude) |
| `--op-sys <OS>` | No | | Filter by operating system (repeatable; `!` prefix to exclude) |
| `--platform <P>` | No | | Filter by platform/hardware (repeatable; `!` prefix to exclude) |
| `--resolution <R>` | No | | Filter by resolution (repeatable; `!` prefix to exclude; empty matches open bugs) |
| `--qa-contact <Q>` | No | | Filter by QA contact login substring (repeatable; `!` prefix excludes substring matches; bare `!` is invalid) |
| `--url <U>` | No | | Filter by URL field substring (repeatable; `!` prefix to exclude) |
| `--status-whiteboard-type <TYPE>` | No | | Boolean-chart operator for `--whiteboard`; cannot be combined with a `!`-prefixed value. |
| `--url-type <TYPE>` | No | | Boolean-chart operator for `--url`; cannot be combined with a `!`-prefixed value. |
| `--email-type <TYPE>` | No | | Boolean-chart operator for `--assignee`, `--creator`, and `--qa-contact`; cannot be combined with a `!`-prefixed value. |
| `--limit <N>` | No | 50 | Max results per category. With `--all`, each of the three categories (assigned, created, CC'd) is queried separately up to this limit; duplicates across categories are removed. |
| `--offset <N>` | No | | Skip the first N matches in each category. Mutually exclusive with `--paginate`; cannot be combined with `--count` or with `--limit 0` when N is nonzero. |
| `--paginate` | No | | Page each selected category with a positive effective limit and de-duplicate results. Cannot be combined with `--count`. |
| `--count` | No | | Print only the count of distinct matching bugs (deduped across the active categories) — an integer (table) or `{"count": N}` (JSON). |
| `--fields <F>` | No | | Comma-separated built-in fields or Bugzilla custom fields named `cf_*` requested from the server; in table output, selects which columns to show (in order). Under `--json`, the object contains only the selected fields (gh-style; `id` is included only when requested). A selection that resolves to no known fields is rejected with exit code 7 rather than emitting an empty object. |
| `--exclude-fields <F>` | No | | Comma-separated fields dropped from the server request; in table output, removes those columns. Under `--json`, the object omits the dropped fields (including custom `cf_*` fields and `id`, when excluded). Excluding every field is rejected with exit code 7 rather than emitting `{}`. |

### `bzr bug create`

File a new bug.

```bash
bzr bug create --product Fedora --component kernel \
  --summary "Boot failure on 6.x" \
  --description "System hangs at initramfs" \
  --priority high --severity major

# Read the description from a file
bzr bug create --product Fedora --component kernel \
  --summary "Boot failure" \
  --description-file /tmp/desc.txt

# Pipe the description from stdin
echo "long-form description" | bzr bug create \
  --product Fedora --component kernel --summary "Boot failure"

# Compose interactively in $EDITOR (no --summary or --description)
bzr bug create --product Fedora --component kernel

bzr bug create --template security-bug --summary "XSS in login form"

# File a bug from a structured JSON object on stdin
printf '%s' '{"product":"Fedora","component":"kernel","summary":"S"}' \
  | bzr bug create --from-json -

# Batch-create from a JSON array (one bug per element)
bzr bug create --from-json bugs.json
```

| Option | Required | Default | Description |
|--------|----------|---------|-------------|
| `--from-json <PATH>` | No | | Create one or more bugs from a JSON object or array (`-` reads stdin). See [Structured input](#structured-input---from-json) below. Mutually exclusive with `--template`. |
| `--product <P>` | Yes* | | Product name |
| `--component <C>` | Yes* | | Component name |
| `--summary <S>` | Yes** | | One-line summary |
| `--version <V>` | No | "unspecified" | Version |
| `--description <D>` | No | | Full description (mutually exclusive with `--description-file`) |
| `--description-file <PATH>` | No | | Read the description from a UTF-8 file (mutually exclusive with `--description`) |
| `--priority <P>` | No | | Priority level |
| `--severity <S>` | No | | Severity level |
| `--assignee <A>` | No | | Assignee email |
| `--op-sys <OS>` | No | | Operating system (required by some Bugzilla installations) |
| `--platform <PLAT>` | No | | Hardware platform (required by some Bugzilla installations) |
| `--blocks <IDs>` | No | | Bug IDs this bug blocks (comma-separated) |
| `--depends-on <IDs>` | No | | Bug IDs this bug depends on (comma-separated) |
| `--alias <A>` | No | | Set an alias for the new bug |
| `--url <U>` | No | | Set the URL field |
| `--whiteboard <W>` | No | | Set the Status Whiteboard |
| `--target-milestone <T>` | No | | Set the Target Milestone |
| `--deadline <DATE>` | No | | Set the deadline (`YYYY-MM-DD`); malformed input exits 7 |
| `--cc <C>` | No | | Add CC entries (comma-separated, repeatable) |
| `--keywords <K>` | No | | Add keywords (comma-separated, repeatable) |
| `--groups <G>` | No | | Add the bug to these groups (comma-separated, repeatable) |
| `--flag <F>` | No | | Set/request a flag using Bugzilla flag syntax (repeatable): `name+`, `name-`, `name?`, `name?(user@example.com)` |
| `--template <T>` | No | | Name of a saved template to use for default field values |
| `--field <KEY=VALUE>` | No | | Set any field the server declares, including custom (`cf_*`) fields (repeatable). See [Arbitrary declared fields](#arbitrary-declared-fields---field----field-json). |
| `--field-json <PATH>` | No | | Set declared fields from a JSON object of names to values (`-` reads stdin); values keep their JSON type. See [Arbitrary declared fields](#arbitrary-declared-fields---field----field-json). |
| `--comment-tag <TAG>` | No | | Tag the bug's first comment (the description) with this tag (repeatable). Requires a description from any source; using it without one is a usage error (exit 7). `Bug.create` has no `comment_tags` parameter, so this is a post-create sub-step (see [Compound create](#compound-create-comment--attachments)); a failed tag PUT does not roll back the created bug. |
| `--with-comment <TEXT>` | No | | Post a first comment after the bug is created (compound create). Literal text; no `-`/stdin. Mutually exclusive with `--with-comment-file` and `--from-json`. See [Compound create](#compound-create-comment--attachments). |
| `--with-comment-file <PATH>` | No | | Post a follow-up from a UTF-8 file; `-` reads stdin. Supply the description separately. Mutually exclusive with `--with-comment` and `--from-json`. |
| `--with-comment-private` | No | | Mark the follow-up private; requires `--with-comment` or `--with-comment-file` (otherwise exit 2). Conflicts with `--from-json`. |
| `--with-attachment <PATH>` | No | | Upload an attachment after the bug is created (repeatable). Content type guessed from the extension. Mutually exclusive with `--from-json`. |
| `--attachment-description <TEXT>` | No | | Summary for the same-position `--with-attachment` (repeatable, index-paired). Undescribed attachments default to the filename. Requires `--with-attachment` (exit 2 if absent); excess descriptions with files present exit 7. Mutually exclusive with `--from-json`. |

These field flags give `bzr bug create` parity with `bzr bug update` for the subset Bugzilla's `Bug.create` accepts, so a bug and its metadata are filed in a single API call instead of a create-then-update two-step.

*Required unless a template provides the value.
**`--summary` is required unless the editor flow is active. The editor flow opens `$EDITOR` (or `vi` fallback) with a templated buffer when stdin is a TTY and no description source is supplied; the first non-empty line above the buffer's `# ------------------------ >8 ------------------------` sentinel divider becomes the summary, the rest becomes the description.

#### Description source precedence

Highest priority first:

1. `--description "text"` — literal value.
2. `--description-file PATH` — UTF-8 file contents.
3. Piped stdin — when stdin is not a TTY (e.g. `echo body | bzr bug create ...`).
4. `$EDITOR` — when stdin is a TTY and no explicit source is supplied. The buffer is pre-filled with `--summary` (if given) and any saved-template `description` body, followed by a `git commit -v`-style sentinel divider with informational field reminders. `$EDITOR` may carry arguments; quote a program path that contains spaces (see `EDITOR` under [Environment Variables](#environment-variables)).

A value of `-` for `--description` or `--description-file` reads the description from stdin (e.g. `... --description -`).

`--description` and `--description-file` are mutually exclusive (clap rejects with exit code 2). An empty piped stdin (when no other source is supplied) aborts with exit code 7.

#### Compound create (comment + attachments)

`bzr bug create` can file a bug **and** its first comment **and** one or more
attachments in a single invocation, so an agent no longer needs three separate
process calls (`create`, then `comment add`, then `attachment upload`) — a
sequence where a failed follow-up could lose the new bug ID.

```bash
bzr bug create --product Fedora --component kernel --summary "Boot failure" \
  --description "Hangs at initramfs" \
  --with-comment "Reproduced on F42; root cause is X." \
  --with-attachment trace.log --attachment-description "boot trace" \
  --with-attachment dmesg.txt  --attachment-description "dmesg tail"
```

`--with-attachment` repeats; the Nth `--attachment-description` is the Nth
attachment's summary (index-paired). Undescribed attachments default their
summary to the filename. The comment and attachment files are validated (files
read, empty comment body rejected) **before** the bug is created, so a
missing-file or empty-comment typo never files an unfinishable bug.

Use `--with-comment-file - --with-comment-private` to pipe a private follow-up
while supplying `--description` or `--description-file` separately. Inline
`--with-comment -` stays literal. Mutually exclusive flags fail during parsing
with exit 2. Otherwise compatible stdin selectors, including an implicit piped
description, fail with exit 7 before reading. Private dry runs include
`changes.comment_private: true`; public previews omit it. With a follow-up present,
the extra bug-field key `comment_private` is reserved (exit 7 in flag or JSON mode).
For JSON arrays, explicit CLI description input is read once and applies uniformly.

**Partial-failure contract:** the bug is created first, then the comment, then
each attachment, in order. If any *post-create* sub-step fails, the new bug is
**not** rolled back — instead the created bug ID is printed to stdout (a
`compound-create-result` object under `--json`) and named in a stderr warning,
and the command exits **11** (`BatchPartialFailure`). The bug ID is the recovery
handle: complete the missing comment/attachment with a follow-up `comment add` /
`attachment upload` rather than re-filing. An unreadable attachment file fails as
an I/O error (exit 6) before anything is written.

The JSON form (`--from-json`) carries `comment` and `attachments` keys instead;
see [Structured input](#structured-input---from-json). The compound flags are
mutually exclusive with `--from-json`.

#### Exit codes (this command)

| Code | Condition |
|------|-----------|
| 0 | Success |
| 2 | Missing `--with-attachment` for `--attachment-description`, or conflicting flags (e.g. `--description` and `--description-file` both set, or a compound flag with `--from-json`) |
| 4 | Bugzilla API error (e.g. server requires `--op-sys` and it wasn't provided) |
| 6 | Unreadable `--with-attachment` / JSON `attachments[].file` |
| 7 | Input validation: missing `--summary` outside the editor flow; missing or unreadable `--description-file`; empty stdin without an explicit description; empty editor buffer; `$EDITOR` malformed or exited non-zero; empty `--with-comment` body; more `--attachment-description` than `--with-attachment` when at least one file is supplied; `--comment-tag` without a description; malformed `--from-json` (bad JSON, unknown key, wrong shape, or missing required field) |
| 9 | Authentication failure |
| 11 | Partial failure: one or more elements of a `--from-json` array failed to create, **or** a compound sub-step (comment/attachment/comment_tags) failed after the bug was created |

Agent note: use `--no-input`, pass `--description` (or `--description-file`) explicitly, and supply `--summary`. With this policy, omitted description sources exit 7 before reading ambient stdin or opening an editor. `--description -` remains explicit stdin.

#### Idempotency and ambiguous create failures

`bzr bug create` does not support a server-backed idempotency key. The Bugzilla
REST create API returns the ID for a newly filed bug, and its documented create
contract has no key, header, or token that `bzr` can replay after a transport
failure. `--retry` does not replay `bug create` after HTTP 429/5xx or a read
timeout, where Bugzilla might already have filed the bug. The separate connect
failure rule remains: a directly refused initial connection is pre-dispatch,
but a later redirect/auth hop can fail after the original write was received.
Do not treat that error classification as whole-operation non-execution proof.

Agent note: after an ambiguous create failure, do not blindly rerun the same
command. Search for the intended bug first, using the summary/product/component
and any deliberately distinctive marker you supplied, such as an alias, URL, or
whiteboard value. Treat URL and whiteboard matches as search aids, not uniqueness
proof. Inspect candidates before retrying. `--dry-run` can audit the payload
before the first write, but it is not a reservation.

#### Structured input (`--from-json`)

`--from-json <PATH>` files bugs from a structured JSON document instead of discrete flags; `-` reads the document from stdin. This is the inverse of the `--json` *output* story: an agent that already models a bug as an object can submit it directly without flattening it into shell flags.

- A top-level **object** files one bug and returns the usual `{"resource":"bug","action":"created","id":N}` result.
- A top-level **array** files one bug per element and returns a partial-failure result `{"resource":"bug","action":"created","created":[...],"failed":[{"index":N,"error":"..."}]}`. If any element fails, the command exits **11** (`BatchPartialFailure`); all input is validated before any bug is created, so a malformed element never half-creates a batch.

Accepted keys match the create flag names: `product`, `component`, `summary`, `version`, `description`, `priority`, `severity`, `assignee`, `op_sys`, `platform`, `alias`, `url`, `whiteboard`, `target_milestone`, `deadline`, `blocks`, `depends_on`, `cc`, `keywords`, `groups`, `flags` (an array of flag-syntax strings), `comment_tags` (an array of tags applied to the description comment, forwarded as `comment_tags` on `Bug.create`; requires `description` from the JSON or a CLI flag). **Unknown keys are rejected** (exit 7) rather than silently ignored, so a typo fails fast. `product`, `component`, and `summary` are required (in the JSON or via a CLI flag). For `groups`, a missing key omits `groups` from the create request, while an explicit empty array sends `"groups":[]`.

**Compound keys** (the JSON equivalent of the `--with-comment` / `--with-attachment` flags, see [Compound create](#compound-create-comment--attachments)):

- `comment` — object `{"body": "...", "is_private": false}`. Posts a first comment after the bug is created. `body` is required and must be non-empty. Distinct from the top-level `comment_tags` key above, which tags the description comment created *with* the bug, not this separate post-create comment.
- `attachments` — array of objects `{"file": "...", "description": "...", "content_type": "...", "is_patch": false, "is_private": false}`. Each uploads one file after create; `file` is required, the rest are optional (`description` defaults to the filename, `content_type` to the extension guess). Both objects reject unknown keys.

Both keys default to absent, so existing payloads are unaffected. `comment_tags` (see above) is a third sub-step on the same recovery model: a failed tag PUT after a successful create also lands in `failed` rather than rolling back. In the array form, a sub-step failure on element *N* does **not** remove that bug's ID from `created`; instead the element is also recorded in `failed` as `{"index":N,"bug_id":M,"step":"comment"|"attachment"|"comment_tags","file":"...","error":"..."}` (`file` is present only for `attachment`). **`created` and `failed` are therefore not disjoint** — `created` lists every bug the server filed, `failed` lists every failure; a created-but-partially-failed element appears in both. Count filed bugs with `created`, detect problems with `failed`. The single-object form with a failed sub-step emits a `compound-create-result` object instead (`bzr schema compound-create-result`).

**Precedence:** an explicit CLI flag overrides the corresponding JSON field, applied uniformly to every element of an array — e.g. `--product Fedora --from-json bugs.json` forces `product` on all entries. `--from-json` is mutually exclusive with `--template` and bypasses the `$EDITOR` flow.

The `bug create` payload shape is published as `bzr schema bug-create-input`.
`bug update` accepts its own structured update input via `--from-json` and
publishes `bzr schema bug-update-input`.

Admin create/update commands for products, users, groups, and components also
accept `--from-json`, but only object-shaped payloads. Their schemas are
published as `<resource>-create-input` and, where supported,
`<resource>-update-input`, for example `bzr schema product-create-input`.
Explicit CLI flags override matching editable JSON fields, and unknown JSON
keys are rejected. For [`component update`](#bzr-component-update), each product
and component target may come from flags or JSON; repeated targets must agree.

```bash
printf '%s' '{"product":"Fedora","component":"kernel","summary":"S"}' \
  | bzr bug create --from-json -

bzr bug create --from-json bugs.json --json | jq '.data.created'
```

### `bzr bug clone`

Clone an existing bug, copying its fields into a new bug. Override flags
(`--summary`, `--product`, `--component`, `--version`, `--description`,
`--priority`, `--severity`, `--assignee`, `--op-sys`, `--platform`,
`--url`, `--whiteboard`, `--target-milestone`, and `--deadline`) take
precedence over values copied from the source.

By default, clone copies product, component, version, summary, comment #0 as
the new description, priority, severity, assignee, operating system, hardware
platform, URL, whiteboard, target milestone, deadline, CC, and keywords.
Aliases, groups, and flags are not copied. Use `--cc` or `--keywords` to
replace the copied lists; these conflict with `--no-cc` and `--no-keywords`.
Use `--groups` and `--flag` to set those create-time fields explicitly on the
new bug.

```bash
bzr bug clone 12345
bzr bug clone 12345 --summary "Variant: different environment"
bzr bug clone 12345 --component NewComponent --add-depends-on
bzr bug clone 12345 --url https://example.com/repro --flag review?
bzr bug clone 12345 --cc qa@example.com --keywords regression,security
bzr bug clone 12345 --no-comment --no-cc --no-keywords
```

| Option | Required | Description |
|--------|----------|-------------|
| `<ID>` | Yes | Source bug ID or alias |
| `--summary <S>` | No | Override summary (copies from source if omitted) |
| `--product <P>` | No | Override product |
| `--component <C>` | No | Override component |
| `--version <V>` | No | Override version (copies from source if omitted) |
| `--description <D>` | No | Override description with literal text (`-` stays literal); mutually exclusive with `--description-file` |
| `--description-file <PATH>` | No | Override from a UTF-8 file (`-` reads stdin). Empty input overrides with an empty description; omitting both description options copies source comment #0. |
| `--priority <P>` | No | Override priority |
| `--severity <S>` | No | Override severity |
| `--assignee <A>` | No | Override assignee |
| `--op-sys <OS>` | No | Override operating system |
| `--platform <PLAT>` | No | Override hardware platform |
| `--url <U>` | No | Override URL |
| `--whiteboard <W>` | No | Override Status Whiteboard |
| `--target-milestone <T>` | No | Override Target Milestone |
| `--deadline <DATE>` | No | Override deadline (`YYYY-MM-DD`) |
| `--cc <C>...` | No | Replace copied CC list (comma-separated, repeatable) |
| `--keywords <K>...` | No | Replace copied keywords (comma-separated, repeatable) |
| `--groups <G>...` | No | Add the cloned bug to groups; not copied from source |
| `--flag <F>...` | No | Set or request flags; not copied from source |
| `--no-comment` | No | Skip the "Cloned from bug #N" comment |
| `--add-depends-on` | No | Make the new bug depend on the source bug |
| `--add-blocks` | No | Make the new bug block the source bug |
| `--no-cc` | No | Don't copy the CC list from the source bug |
| `--no-keywords` | No | Don't copy keywords from the source bug |

Agent note: cloning without overrides copies metadata from the source bug,
which may be broader than an agent intends. For predictable automation, use
explicit overrides such as `--summary`, `--component`, `--description`,
`--url`, `--whiteboard`, `--cc`, `--keywords`, `--no-cc`, or `--no-keywords`.

If creation succeeds but the "Cloned from" comment fails, clone exits 11 and warns on stderr.
JSON/NDJSON stdout carries the new `id` and `failed: [{"step":"comment","error":"..."}]`
in `compound-create-result` (`bzr schema compound-create-result`). Inspect `bzr comment list
<new-id>` first: a lost response can hide a comment that was saved. Add the back-reference
only if absent instead of repeating clone. Full success retains `action-result`; creation
errors emit no successful result.

### `bzr bug undo PATH`

Restore verified fields from one complete update receipt on the selected server.
Preview the changes and review every skipped field before applying them.

```bash
bzr bug update 12345 12346 --priority High --receipt-file private/triage.jsonl
bzr bug undo private/triage.jsonl --dry-run --json
bzr bug undo private/triage.jsonl --json
```

**Trust the file only if you control its contents.** Receipts contain private
values and have no signature. A substituted old value could be written to
Bugzilla. Protect the directory and captured output, including visible history.
Use an unedited regular file up to 64 MiB. The v1 JSON Lines header must name
the selected server (only trailing slashes may differ) and 1–1,000 distinct
positive IDs. Each ID needs one newline-terminated, confirmed record with a
non-null receipt in that order. A partial file, duplicate key, failed or
unknown outcome, missing evidence or extra line invalidates the file. Never
repair a gap by guessing or replaying an update. Check live history instead.

Both modes require credentials and REST. A dry run reads every target, even
one with no reversible changes. The live run checks again and uses the usual
confirmation rules above ten targets. If a timestamp differs, the entire
batch stops before writing. The report includes visible intervening fields
and comment metadata, or indicates that evidence is empty or unavailable.
A dependency edit can change a peer in the same batch. Missing required reads
and conflicts with recorded candidate values also block all writes.
Same-second edits can escape detection. A bug can change between preflight
and the write. Bugzilla provides no atomic batch guard.

- Restore the exact old summary, whiteboard, URL, priority, severity, platform
  and operating system (`op_sys`) when current values match the recorded edit.
- Version and target milestone require an active original choice in the same
  product. Assignment and QA need an exact active login and no product or
  component change. Restore explicit values after resets. An isolated QA
  assignment from empty can be cleared if the added contact is still visible.
- Invert only standalone changes to one unambiguous CC member, keyword or
  external HTTPS GitHub issue link. Check membership first, verify a CC login
  and require a legal active keyword when adding one back.
- Skip other changes by name, including aliases, time, deadlines, workflow,
  groups, flags, dependency links, custom fields and unproved conditions.
  History, comments and sent email remain. Correcting fields can send new mail.

JSON and NDJSON use `bug-undo-result`. Inspect `rows[]` in file order for
`id`, candidate `fields`, `skipped` reasons, `status` and any `failure`.
A completed pass exits 0 even with skips or empty change maps (`noop`).
A preview marks planned writes `preview`. Input and connection errors retain
their usual exit codes. Per-target failures exit 11, including a `refused`
preflight. Only `confirmed`, `failed` and `unknown` represent attempted writes.
Confirmation means server acceptance. The first rejection or uncertain result
stops later writes (`unattempted`). Earlier writes can stand. Inspect current
values and history after failure, interruption or lost output before deciding
on any further correction.

### `bzr bug update`

Modify fields on an existing bug. Supports multiple IDs for batch updates.

A comment may be posted atomically with the update via `--comment` or `--comment-file`; this avoids the need for a separate `bzr comment add` call. A value of `-` for either flag reads the comment from stdin.

If a single-ID update returns an inconclusive success response (for example,
HTTP 202), bzr skips the requested `--comment-tag` follow-up. The latest
visible comment could belong to someone else. A confirmed update still
triggers tagging even when its receipt is null.

A skipped or failed follow-up exits 11. JSON/NDJSON stdout keeps
`resource: "bug"`, `action: "updated"`, the target `id`, and
`failed: [{"step":"comment_tags","error":"..."}]` (`bzr schema compound-update-result`).
Check [the update outcome](#update-receipts) in `updates` to learn whether
the server confirmed the write. Warnings go to stderr. A primary update
error keeps its own exit code and produces no successful result.

```bash
bzr bug update 12345 --status ASSIGNED --assignee dev@example.com
bzr bug update 12345 --status RESOLVED --resolution FIXED
bzr bug update 12345 --dupe-of 67890
bzr bug update 12345 --deadline 2026-12-31 --estimated-time 3.5
bzr bug update 12345 --work-time 0.5 --remaining-time 1.25
bzr bug update 12345 --url https://example.com/repro --target-milestone 5.0
bzr bug update 12345 --reset-assigned-to --reset-qa-contact
bzr bug update 12345 --flag "review?(alice@example.com)"
bzr bug update 12345 --blocks-add 100,200 --depends-on-add 50
bzr bug update 12345 --keywords-add fix-needed,regression \
    --cc-add alice@example.com
bzr bug update 12345 --see-also-add https://example.com/issue/42 \
    --see-also-add https://other.example/bug/7
bzr bug update 12345 --status RESOLVED --resolution FIXED \
    --comment "Fixed by patch in #200"
bzr bug update 100 200 300 --status RESOLVED --resolution WONTFIX
bzr bug update 12345 --from-json update.json
bzr bug update --from-json updates.json --json | jq '.data.failed'
```

| Option | Required | Description |
|--------|----------|-------------|
| `<ID...>` | Yes unless `--from-json` supplies targets | Bug ID(s) — pass multiple for batch updates |
| `--from-json <PATH>` | No | Apply structured update input from a JSON object or array (`-` reads stdin). See [Structured update input](#structured-update-input---from-json) below. |
| `--status <S>` | No | New status |
| `--resolution <R>` | No | Resolution (FIXED, WONTFIX, DUPLICATE, etc.) |
| `--dupe-of <ID>` | No | Mark this bug as a duplicate of another bug; Bugzilla sets status/resolution |
| `--alias <ALIAS>` | No | Set this bug's alias; only valid for single-bug updates |
| `--deadline <DATE>` | No | Set deadline date (`YYYY-MM-DD`) |
| `--estimated-time <HOURS>` | No | Set total estimated work time in hours |
| `--remaining-time <HOURS>` | No | Set remaining work time in hours |
| `--work-time <HOURS>` | No | Add work time in hours for this update |
| `--reset-assigned-to` | No | Reset assignee to the component default; conflicts with `--assignee` |
| `--reset-qa-contact` | No | Reset QA contact to the component default |
| `--assignee <A>` | No | Reassign to email |
| `--platform <PLAT>` | No | Set hardware platform |
| `--priority <P>` | No | Set priority |
| `--severity <S>` | No | Set severity |
| `--summary <S>` | No | Update summary text |
| `--whiteboard <W>` | No | Set whiteboard text |
| `--url <U>` | No | Set the URL field |
| `--target-milestone <M>` | No | Set the target milestone |
| `--field <KEY=VALUE>` | No | Set any field the server declares, including custom (`cf_*`) fields (repeatable). See [Arbitrary declared fields](#arbitrary-declared-fields---field----field-json). |
| `--field-json <PATH>` | No | Set declared fields from a JSON object of names to values (`-` reads stdin); values keep their JSON type. See [Arbitrary declared fields](#arbitrary-declared-fields---field----field-json). |
| `--flag <F>` | No | Set flags (repeatable; see [Flag Syntax](#flag-syntax)) |
| `--blocks-add <IDs>` | No | Add bug IDs to the blocks list (comma-separated) |
| `--blocks-remove <IDs>` | No | Remove bug IDs from the blocks list (comma-separated) |
| `--depends-on-add <IDs>` | No | Add bug IDs to the depends-on list (comma-separated) |
| `--depends-on-remove <IDs>` | No | Remove bug IDs from the depends-on list (comma-separated) |
| `--keywords-add <K>` | No | Add keywords (comma-separated) |
| `--keywords-remove <K>` | No | Remove keywords (comma-separated) |
| `--cc-add <U>` | No | Add CC entries (comma-separated; usernames or emails) |
| `--cc-remove <U>` | No | Remove CC entries (comma-separated) |
| `--groups-add <G>` | No | Add groups (comma-separated; requires permission) |
| `--groups-remove <G>` | No | Remove groups (comma-separated; requires permission) |
| `--see-also-add <URL>` | No | Add a see-also URL (repeat for multiple; no comma-list) |
| `--see-also-remove <URL>` | No | Remove a see-also URL (repeat for multiple) |
| `--comment <BODY>` | No | Post a comment atomically with the field changes; `-` reads stdin (mutually exclusive with `--comment-file`) |
| `--comment-file <PATH>` | No | Read the comment body from a UTF-8 file; `-` reads stdin (mutually exclusive with `--comment`; missing or non-UTF-8 paths exit 7) |
| `--comment-private` | No | Mark the comment private (requires `--comment` or `--comment-file`) |
| `--comment-tag <TAG>` | No | Tag the comment posted with this update (repeatable). Requires `--comment` or `--comment-file` (exit 7 if missing). Servers may ignore the inline tag request, so bzr looks up the newest comment and tags it after confirmation. A concurrent post can still receive the tags in that window. For a skipped or failed follow-up see [update receipts](#update-receipts). |
| `--receipt-file <PATH>` | No | Save [update receipts](#update-receipts) to a new JSON Lines file as each update returns. |
| `--minor-update` | No | Suppress bugmail notifications for this update (forwards Bugzilla's `minor_update` field). Core upstream functionality with a version floor, not a vendor extension — verified present on Bugzilla 5.3.3, absent on 5.0.6 and 5.2. bzr has no runtime capability detection for this; on a server below the floor it warns on stderr (naming the detected version) and sends the notification anyway rather than failing the update. |
| `--expect-unchanged-since <TIMESTAMP>` | No | Optimistic-concurrency guard: only apply if the bug's `last_change_time` still equals this value (pass the `last_change_time` from a preceding `bug view`). Re-reads each target before writing and exits 14 (collision) without writing on a mismatch. Client-side, so a narrow check-then-write window remains; with multiple IDs any mismatch aborts the whole batch |

#### Collision evidence

When a timestamp differs, bzr refuses the update and reads visible field
history and new comments since the guard time. Flags (even with multiple
IDs) and one JSON object report the first mismatch on stderr, exit 14.
With a JSON array, a failed guard prevents all writes. Exit 11 reports
the batch summary on stderr. Individual failures appear on stdout for
JSON and NDJSON output, or on stderr for table output.

Read `error.evidence` for exit 14 or `data.failed[].evidence` on collision
rows for exit 11 (bare `failed[]` in NDJSON). See `bzr schema collision-evidence`.
Each source, `fields` and `comments`, has its own `status`.

- `available` includes `entries` with `who` and `when`. Fields give `field`,
  `removed` and `added` (null means unknown). Comments give `id` only in
  addition to author and time. Comment text stays out of the report.
- `empty` means no visible later records from that source.
- `unavailable` gives a `reason`, for example a failed read or unsupported
  history on an XML-RPC-only connection. Repeated response members or
  expanded evidence above the per-source 64 MiB limit also make that
  source unavailable. Verbose logs omit the evidence response bodies.

Private records, same-second edits and later activity can limit what
the report explains. An empty or unavailable source never permits a write.
Keep the output private. Read the bug again and reassess before editing.
A refusal creates no update receipt and bzr never retries the rejected edit.

#### Arbitrary declared fields (`--field` / `--field-json`)

`bzr bug create` and `bzr bug update` can set any field the target server
declares — custom (`cf_*`) fields and built-ins bzr has no dedicated flag for —
without a bzr release adding a flag for each one.

```bash
bzr bug create --product Fedora --component kernel --summary "Boot failure" \
  --description d --field cf_release=9.6 --field cf_environment=staging
bzr bug update 12345 --field cf_release=9.7
bzr bug update 12345 --field-json fields.json   # {"cf_targets": ["a", "b"]}
```

`--field-json -` reads the document from stdin, which can only be read once, so
it cannot be combined with `--from-json -`, `--description -`,
`--description-file -`, `--comment -`, `--comment-file -`, or a piped bug
description. Those combinations are rejected with exit 7 naming both flags —
pass a file path instead.

`--field KEY=VALUE` splits on the first `=`, so `--field k=a=b` sets `a=b`.
The value is sent as a string; `--field k=` sends the empty string, which is how
Bugzilla clears a field. `--field-json` takes a JSON object whose values keep
their JSON type, which is the way to set multi-select, boolean, and numeric
custom fields.

**Every key is validated before anything is sent.** A key is accepted when the
server's own field catalogue declares it, or when it is a bug field bzr already
models — Bugzilla's catalogue reports internal column names for many built-ins
(`status_whiteboard` for `whiteboard`, `short_desc` for `summary`) while the
write API takes the REST names, so both sets count. A name in neither fails with
exit 7 naming the field — rather than being accepted by Bugzilla, which silently
ignores request keys it does not recognise and would report success having
changed nothing. `bzr field list`, with no argument, enumerates every field
name this server accepts here.

Three caveats on that listing. A field the server *removes* after its names
were cached is still accepted on a cache hit, while the listing — which always
probes — no longer shows it; that is the one accepted-but-unlisted case, and
closing it would mean probing on every write. A field *added* since the listing
is a cache miss, which always re-probes, so it is never wrongly rejected. And a
listed name is one bzr will not refuse, not one Bugzilla will honour: that
covers the read-only catalogue names (`bug_id`, timestamps) and the read-only
entries of bzr's own `--fields` list, so `id`, `creator`, `creation_time`, and
`last_change_time` appear with `source: bzr` and no write can set them.

A key bzr already models needs no request at all; for the rest the catalogue is
fetched once per server and cached in the config beside the detected auth method
and API mode. A key the cache does not list always forces a fresh fetch, so a
field added on the server since is accepted rather than wrongly rejected.

Combined with `--from-json`, the flags apply on top of the document — and to
every element of an array form, the same way the other CLI overrides do.

For `bug create` (including `--from-json`) and `bug update`, bzr leaves
requestee validation to Bugzilla when you supply raw flag objects under
`flags` in `--field-json`. For local [flag syntax](#flag-syntax) checks,
use `--flag` or put flag strings in the `flags` array of the `--from-json`
document. If those inputs already set a nonempty list of flags, bzr rejects
a second `flags` key from `--field-json` (exit 7).

If the catalogue cannot be fetched at all, the write is **refused** rather than
sent unvalidated. That failure keeps the underlying error's own exit code (4, 5,
8, or 9) and says the field catalogue was not retrieved, so it is never
confusable with the exit-7 "server does not declare this field" refusal.

Other usage errors, all exit 7: an argument without `=`, an empty field name, a
key supplied more than once across `--field` and `--field-json`, a
`--field-json` document that is not a JSON object, and a key that a dedicated
flag on the same command line already sets (`--whiteboard x --field
whiteboard=y` is rejected rather than silently resolved).

The check bounds what can be sent; it is not a writability oracle, and Bugzilla
publishes no endpoint that is one. Passing a declared *internal* name
(`--field status_whiteboard=x`) or a read-only one (`--field id=5`) is accepted
and then ignored by the server, so use the REST names this document lists.

`--dry-run` makes no connection, so it neither validates the keys nor writes;
the previewed payload shows them as they would be sent. The strict `--from-json`
document shapes do not accept these keys — combine `--from-json` with `--field`
on the command line instead.

#### Update receipts

`bug update`, including `--from-json` and convenience verbs such as
`bug resolve`, reports one record per attempted bug write in input order.
Look for `data.updates` in JSON or `updates` in NDJSON on stdout, even for
one bug. A single write error puts the same array in `error.updates` on
stderr. Dry runs and errors before the write have no records.

For example, a confirmed priority change could produce this array element.

```json
{
  "id": 101,
  "outcome": "confirmed",
  "receipt": {
    "last_change_time": "2026-01-15T11:08:43Z",
    "changes": {"priority": {"removed": "Normal", "added": "High"}}
  }
}
```

- `confirmed` means the server accepted the update. The receipt preserves
  the server's timestamp, field names and added and removed strings. Keep
  strings intact, including commas. An empty `changes` object means the
  server reported no field changes. A null receipt means usable details
  were unavailable, for example if the reply omitted the timestamp.
- `failed` means a refusal. Inspect the original error for the reason.
- `unknown` means the reply could not establish the outcome. The server
  may have committed the write. Even a successful exit can carry this
  outcome for a non-final reply or after a redirect. Both `failed` and
  `unknown` have null receipts.

On exit 11, match each `comment_tags` failure on stdout with its update by ID.
A confirmed write stands even if tagging failed. With an `unknown` outcome,
bzr skipped the follow-up lookup and tag request. The primary request still
included the tags. Check bug history, identify the intended comment and
inspect its tags. Only then use `bzr comment tag` with that comment ID to
add missing tags. Do not repeat the update for tags or a receipt. Repeating
`--comment` could post a duplicate.
Check the current bug and its history before deciding on another action.
Treat captured output as confidential because it can include old field values.
Use `bzr schema bug-update-record` for the record contract.

##### Save results as they arrive

To keep earlier evidence if the command stops, choose a fresh path in an
existing private directory. The following command **writes both bugs**.

```bash
bzr bug update 101 102 --whiteboard review --receipt-file private/review.jsonl
```

Pass `--receipt-file PATH` on the command line, including with `--from-json`
objects and arrays. The flag also works in table mode. Normal output still
arrives at the end. Previews, cancellations and preflight failures leave the
path alone. After confirmation bzr creates a new file exclusively. A literal
`-`, existing file or symlink is refused. On Unix bzr requests mode 0600
subject to umask. On Windows the file inherits directory permissions.
Protect the file as confidential. Treat all server strings as untrusted data.

The format is UTF-8 JSON Lines with a final LF on each line. For example,
a refusal after an accepted write could leave this file.

```jsonl
{"version":1,"server":"https://bugs.example.org/bz","ids":[101,102]}
{"id":101,"outcome":"confirmed","receipt":null}
{"id":102,"outcome":"failed","receipt":null}
```

1. Validate the first line against `bzr schema bug-update-receipt-header`.
   Check version 1, then compare `server` with the intended client base URL
   including spelling, port and installation path, ignoring trailing slashes.
   The writer refuses an empty base, URL login, query or fragment. Keep
   secrets out of installation paths. The header lists unique target IDs
   in input order. It is flushed before the first update.
2. Each subsequent line follows `bzr schema bug-update-record`. bzr flushes
   it after the attempt returns, before any comment tagging or later update.
   Expect one record per ID in exact order. Tags have no record here.
3. A missing, extra, malformed, reordered or unterminated line means the
   file is incomplete or inconsistent. Use only the valid matching prefix
   as evidence. An unrecorded write may already have landed. Check the
   current bug and history before acting. Never replay the batch to fill
   gaps. Flushing protects against process interruption, with no guarantee
   against power loss or delayed storage errors.

Creation or header failure prevents all updates. A partial file can remain.
On a later file error, bzr warns which record may be missing, finishes any
tag handling for that bug and stops before the next bug. It reports attempted
results normally. Server errors and exit 11 take precedence over file errors
(exit 6). Check stdout and stderr even on failure.


#### Structured update input (`--from-json`)

`--from-json <PATH>` applies bug updates from a structured JSON document; `-`
reads the document from stdin.

- A top-level **object** applies one update to the positional `<ID...>` targets.
  If no positional ID is supplied, the object must include `id`. Positional IDs
  and object `id` are mutually exclusive.
- A top-level **array** applies one independent update per element. Each element
  must include `id`; positional IDs are rejected with array input. Array input
  always emits the batch result shape, even for one element.

Accepted update keys are `id`, `status`, `resolution`, `dupe_of`, `alias`,
`deadline`, `estimated_time`, `remaining_time`, `work_time`,
`reset_assigned_to`, `reset_qa_contact`, `assignee`, `platform`, `priority`, `severity`,
`summary`, `whiteboard`, `url`, `target_milestone`, `flags`,
`blocks_add`, `blocks_remove`, `depends_on_add`, `depends_on_remove`,
`keywords_add`, `keywords_remove`, `cc_add`, `cc_remove`, `groups_add`,
`groups_remove`, `see_also_add`, `see_also_remove`, `comment`,
`comment_file`, `comment_private`, `comment_tags` (an array of tags for the
posted comment; requires `comment` or `comment_file`), `minor_update`
(suppresses bugmail notifications), and `expect_unchanged_since`.
**Unknown keys are rejected** (exit 7).

List fields use the same add/remove semantics as the flags: for example,
`"keywords_add": ["fix-needed"]` sends `{"keywords":{"add":["fix-needed"]}}`.
`flags` is an array of normal `--flag` syntax strings.

**Precedence:** explicit CLI flags override the corresponding JSON field. For
arrays, overrides apply to every element. CLI `--comment -` / `--comment-file -`
cannot be combined with `--from-json -`, and array input rejects CLI stdin
comment sources. JSON `comment_file` must name a file path; `"-"` is rejected.
The payload shape is published as `bzr schema bug-update-input`.

```bash
printf '%s' '{"status":"ASSIGNED","comment":"Taking this"}' \
  | bzr bug update 12345 --from-json -

bzr bug update --from-json updates.json --json | jq '.data.succeeded'
```

When updating multiple bugs, failures on individual bugs do not abort the batch. A summary is printed showing which bugs succeeded and which failed.

Agent note: before automated status, priority, severity, or resolution changes, validate allowed values with `bzr field list <field>`, for example `bzr field list status` or `bzr field list resolution`.

### `bzr bug resolve` / `close` / `reopen` / `dup`

Convenience verbs — thin sugar over `bzr bug update` for the common state
transitions, so you don't have to spell out `--status`/`--resolution` each
time. Each accepts multiple IDs (batch, except `dup`) and the same
`--comment` / `--comment-file` / `--comment-private` flags as `bug update`,
posting the comment atomically with the change. Batch behavior (per-bug
partial-failure reporting, exit code 11) is inherited from `bug update`.
All four accept [`--receipt-file PATH`](#update-receipts).
`--expect-unchanged-since <TIMESTAMP>` is also inherited from `bug update`: it
re-reads each target and exits 14 without writing if `last_change_time` differs
from the supplied value.

```bash
bzr bug resolve 12345                       # → update --status RESOLVED --resolution FIXED
bzr bug resolve 12345 --status CUSTOM_RESOLVED  # install with a custom resolved status
bzr bug resolve 12345 12346 --as WONTFIX    # batch, custom resolution
bzr bug close 12345 --comment "Shipped"     # → update --status VERIFIED (resolution preserved)
bzr bug close 12345 --as INVALID            # close an open bug with a resolution
bzr bug close 12345 --status CLOSED         # install with a custom closed status
bzr bug reopen 12345                         # → update --status CONFIRMED
bzr bug reopen 12345 --status REOPENED       # install with a custom open status
bzr bug dup 12345 100                        # → update --dupe-of 100
```

| Verb | Equivalent `update` | Notes |
|------|---------------------|-------|
| `resolve <ID...> [--status <S>] [--as <R>] [--expect-unchanged-since <T>]` | `--status <S> --resolution <R>` | `--status` defaults to `RESOLVED`; `--as` defaults to `FIXED` |
| `close <ID...> [--status <S>] [--as <R>] [--expect-unchanged-since <T>]` | `--status <S> [--resolution <R>]` | `--status` defaults to `VERIFIED`; resolution set only when `--as` is given, otherwise the existing one is preserved |
| `reopen <ID...> [--status <S>] [--expect-unchanged-since <T>]` | `--status <S>` | `--status` defaults to `CONFIRMED`; Bugzilla clears the resolution automatically |
| `dup <ID> <TARGET> [--expect-unchanged-since <T>]` | `--dupe-of <TARGET>` | Bugzilla sets RESOLVED/DUPLICATE automatically |

`resolve`, `close`, and `reopen` default to the stock Bugzilla 5.x statuses
`RESOLVED`, `VERIFIED`, and `CONFIRMED`. Installs that define custom statuses
(e.g. `CUSTOM_RESOLVED`, `CLOSED`, `REOPENED`) reach them with `--status`. The
target status is validated against the server's status list before writing; an
unknown status exits 7 (input validation) with the list of valid statuses,
instead of the server's opaque API error. The match is exact and case-sensitive.
Validation confirms the status exists; an otherwise-legal status whose
*transition* the workflow forbids still fails with the same server error `bug
update` would return.

---

## `bzr comment` -- Comment Operations

### `bzr comment list`

List all comments on one or more bugs.

```bash
bzr comment list 12345
bzr comment list 12345 12346 12347
bzr comment list 12345 12346 --permissive
bzr comment list 12345 --since 2025-06-01
bzr --json comment list 12345
bzr --json comment list 12345 12346 | jq '.data | group_by(.bug_id)'
bzr --json comment list 12345 --fields id,tags                  # tag/index view, fewer tokens
```

| Option | Required | Description |
|--------|----------|-------------|
| `<BUG_ID>...` | Yes | One or more bug IDs, fetched in argument order. No maximum, matching `bzr bug view` |
| `--permissive` | No | Multi-ID only: report inaccessible bugs on stderr and exit 0 instead of aborting. Failures appear on stderr only, so under `--json` a bug that failed is indistinguishable from a bug with no comments -- and under `--output ndjson`, if every bug fails, stdout is empty. Exits 7 when given with a single ID. |
| `--since <DATE>` | No | Only show comments after this date (ISO 8601). Applies to every requested bug |
| `--fields <F>` | No | Comma-separated JSON keys to keep (`--json`/`ndjson` only). On a multi-ID call `bug_id` is kept regardless, with a note on stderr -- it is what attributes each record to its bug. See [Field Projection](#field-projection---fields----exclude-fields). |
| `--exclude-fields <F>` | No | Comma-separated JSON keys to drop (`--json`/`ndjson` only). Cannot drop `bug_id` on a multi-ID call. |

Multi-ID `--json` output is **one flat array**, not a `{bugs, failed}` wrapper:
each record carries its own `bug_id`, so group with
`jq '.data | group_by(.bug_id)'`. Table output separates the bugs with a
`Bug #N` header and shows a `Tags:` line before the body when a comment has
tags. Single-ID output keeps its shape, though `bug_id` is now
always populated -- it was `null` on servers that omit the field. When every
bug fails under `--permissive`, the result is `data: []` under `--json`, a
single `No comments.` line in table mode, and empty stdout under
`--output ndjson`.

### `bzr comment add`

Add a comment to a bug. The body is resolved in this order: `--body <TEXT>`, `--body-file <PATH>`, piped stdin, then `$EDITOR` (falls back to `vi`) at a TTY. `$EDITOR` may carry arguments; quote a program path that contains spaces (see `EDITOR` under [Environment Variables](#environment-variables)). A value of `-` for `--body` or `--body-file` reads from stdin. `--body` and `--body-file` are mutually exclusive (clap rejects with exit code 2). Add `--private` to mark the comment as visible only to users with elevated permissions on the server.

```bash
bzr comment add 12345 --body "Confirmed on Fedora 42"
bzr comment add 12345                                 # opens editor
echo "Automated comment" | bzr comment add 12345      # reads stdin
echo "Automated comment" | bzr comment add 12345 --body -   # explicit stdin
bzr comment add 12345 --body-file notes.txt           # reads a file
bzr comment add 12345 --body "internal note" --private  # private
```

| Option | Required | Description |
|--------|----------|-------------|
| `<BUG_ID>` | Yes | Bug ID |
| `--body <TEXT>` | No | Comment text; `-` reads stdin. Reads piped stdin or opens `$EDITOR` if both body flags omitted |
| `--body-file <PATH>` | No | Read the comment body from a UTF-8 file; `-` reads stdin (mutually exclusive with `--body`; missing or non-UTF-8 paths exit 7) |
| `--private` | No | Mark the comment as private (visible only to users with elevated permissions) |

Agent note: use `bzr --no-input comment add <BUG_ID> --body "text"`. With no body source, this policy exits 7 without reading ambient stdin or opening an editor. Select `--body -` or `--body-file -` explicitly for piped text.

`--dry-run` previews the comment without connecting or reading credentials. It
reads the body from the same sources, so it consumes piped stdin or opens the
editor, and it does not keep the text for the real run. The command takes one bug
and one body; there is no batch form. The comment has no ID yet, so `ids` is
empty and `changes` names the bug:

```json
{"resource": "comment", "action": "dry-run", "ids": [],
 "changes": {"bug_id": 12345, "comment": "Confirmed on Fedora 42", "is_private": false}}
```

### `bzr comment tag`

Add or remove tags on a comment.

```bash
bzr comment tag 98765 --add spam
bzr comment tag 98765 --remove spam
bzr comment tag 98765 --add needs-info --add follow-up
bzr --dry-run comment tag 98765 --remove spam         # preview, no connection
```

A `--dry-run` preview has the comment ID in `ids` and the requested `add` and
`remove` lists in `changes`. It does not show the tags the comment would end up with.

| Option | Required | Description |
|--------|----------|-------------|
| `<COMMENT_ID>` | Yes | Comment ID |
| `--add <TAG>` | No | Tags to add (repeatable) |
| `--remove <TAG>` | No | Tags to remove (repeatable) |

### `bzr comment search-tags`

Search for comments by tag.

```bash
bzr comment search-tags spam
bzr --json comment search-tags needs-info
```

| Option | Required | Description |
|--------|----------|-------------|
| `<QUERY>` | Yes | Tag to search for. Whole `.` and `..` queries fail locally with exit 7. An empty string retains the server’s empty-search behavior. |

---

## `bzr attachment` -- Attachment Operations

### `bzr attachment list`

List the attachments on one or more bugs.

```bash
bzr attachment list 12345
bzr attachment list 12345 12346 12347
bzr attachment list 12345 12346 --permissive
bzr --json attachment list 12345
bzr --json attachment list 12345 --fields file_name,size   # metadata index only
```

| Option | Required | Description |
|--------|----------|-------------|
| `<BUG_ID>...` | Yes | Bug ID(s), read one at a time in argument order. A repeated ID is printed again. |
| `--permissive` | No | Multi-ID only: report missing or inaccessible bugs on stderr and exit 0 instead of aborting. With a single ID, exits 7. |
| `--fields <F>` | No | Comma-separated JSON keys to keep (`--json`/`ndjson` only). On a multi-ID call `bug_id` is kept regardless, with a note on stderr. See [Field Projection](#field-projection---fields----exclude-fields). |
| `--exclude-fields <F>` | No | Comma-separated JSON keys to drop (`--json`/`ndjson` only). Cannot drop `bug_id` on a multi-ID call. |

`data` is never populated by `attachment list`, so `--fields data` yields empty
objects for a single ID.

With several IDs, table output puts a `Bug #N` header above each bug. `--json` and
`--output ndjson` stay flat, and every record carries `bug_id`, filled in from the
requested ID when the server omits it. A single-ID record shows what the server
sent, so `bug_id` can be `null` there.

With `--permissive`, each skipped bug gets one line on stderr, followed by a line
such as `2 of 3 bugs could not be read`. The exit code is 0 even when every bug is
skipped; stdout is then `data: []` under `--json`, `No attachments.` in table mode,
and empty under `--output ndjson`. Skipped bugs do not appear on stdout.
Authentication, transport, TLS and data-integrity failures always abort, and so
does the first per-bug failure without `--permissive`.

A bug that exists but has no attachments is a success. If the server's answer has
no entry for a requested bug, the command exits 2 (`not_found`), for a single ID
too; with several IDs, `--permissive` skips that bug instead. If the answer holds
an attachment that belongs to another bug, the command exits 10.

### `bzr attachment view`

Show a single attachment's metadata by attachment ID — summary, bug, file
name, content type, size, the boolean state markers (patch/obsolete/private),
creator, and timestamps — **without** downloading its bytes. On REST the
`data` field is excluded server-side, so inspecting a large attachment is
cheap. The `data` field is omitted from `--json` output.

Bugzilla review `flags` set on the attachment are shown when present, each
rendered as `name` + status token with the requestee in parentheses (e.g.
`review+`, `review?(qa@example.com)`). Under `--json` the `flags` array is
always present (empty `[]` when there are none).

```bash
bzr attachment view 9876
bzr --json attachment view 9876 | jq '.data.summary, .data.size'
bzr --json attachment view 9876 --fields summary,size
```

| Option | Required | Description |
|--------|----------|-------------|
| `<ATTACHMENT_ID>` | Yes | Attachment ID |
| `--fields <F>` | No | Comma-separated JSON keys to keep (`--json`/`ndjson` only). `data` is never loaded, so `--fields data` yields an empty object. See [Field Projection](#field-projection---fields----exclude-fields). |
| `--exclude-fields <F>` | No | Comma-separated JSON keys to drop (`--json`/`ndjson` only). |

### `bzr attachment download`

Download one or more attachments to disk, or stream one attachment's bytes to stdout.

Attachment bytes are decoded incrementally through the authenticated REST/XML-RPC API.
The 64 MiB response limit still applies to metadata, but does not cap the downloaded
payload. Downloads use private temporary disk space proportional to the decoded data;
ensure the system temporary directory has enough free space. The response is validated
before opening the destination or writing stdout. Temporary storage is released when
the download finishes or fails.

**Synopsis:**

```
bzr attachment download <ID>...
bzr attachment download <ID> --out <PATH>
bzr attachment download <ID> --out -
bzr attachment download [<ID>...] --bug <BUG_ID>... [--ignore-obsolete] [--out-dir <DIR>]
```

**Arguments and flags:**

| flag | description |
|---|---|
| `<ID>` | Attachment ID(s). Repeatable as positional arguments. |
| `--bug <BUG_ID>` | Download every attachment for the given bug. Repeatable. |
| `--ignore-obsolete` | Skip attachments the server marks obsolete. Applies to `--bug` targets only; a positional `<ID>` is always downloaded. Requires at least one `--bug`. |
| `-o`, `--out <PATH>` | Output file path, or `-` for stdout. Single-attachment shape only. |
| `--out-dir <DIR>` | Output directory for batch downloads. Default: `./attachments`. Files land at `<out-dir>/<bug-id>/<att-id>.<file_name>`. |

`--out` conflicts with `--out-dir` and `--bug`. Use `./-` if you need a literal file
named `-`.

**Examples:**

```bash
# Single attachment, original filename in cwd
bzr attachment download 9876

# Single attachment, custom path
bzr attachment download 9876 --out patch.diff

# Single attachment to stdout
bzr attachment download 9876 --out - > patch.diff

# Multiple attachment IDs into a directory
bzr attachment download 9876 9877 9878 --out-dir /tmp/patches

# Every attachment of one or more bugs
bzr attachment download --bug 12345 --bug 67890 --out-dir /tmp/all

# Mixed: per-bug + explicit attachment ID
bzr attachment download --bug 12345 9876 --out-dir /tmp/mixed

# Every non-obsolete attachment of a bug; the named ID downloads regardless
bzr attachment download --bug 12345 9876 --ignore-obsolete --out-dir /tmp/current
```

**Output:**

The single-attachment file-output shape emits a one-line
`Downloaded attachment #N to PATH (BYTES bytes)` summary or a `DownloadResult` JSON
object.

With `--out -`, stdout is the raw attachment byte stream. `--json`, `--output json`,
and `--output table` do not emit a `DownloadResult`; success is reported by exit code
only, and stderr is left for diagnostics.

The bulk shapes emit an `AttachmentBatchResult` (table or JSON, published as
`attachment-download-batch-result`): per-bug success rows with each saved file,
per-attachment rows for positional IDs, and a `Summary: X succeeded, Y failed, Z total bytes`
trailer. Bug-level and per-attachment failures are written to stderr in table mode.

For each `--bug`, bzr checks the attachment list before applying `--ignore-obsolete`
or requesting file contents. If a keyed reply omits the requested bug, or a listed
attachment has a missing or different `bug_id`, that target fails without saving
files. The batch continues with the remaining targets and exits 11. An acknowledged
empty list succeeds. Flat REST lists are also supported.

**Exit codes:**

- `0` — every target succeeded
- `6` — `--out-dir` could not be created (pre-flight)
- `7` — input validation (no IDs and no `--bug`; `--out` with `--bug` or with multiple IDs; `--out` paired with `--out-dir`; `--ignore-obsolete` with no `--bug`)
- `11` — at least one target failed (`BatchPartialFailure`)
- other — see the global exit-code table

**See also:** `bzr attachment list` (discover IDs).

### `bzr attachment upload`

Upload a file as an attachment to a bug. MIME type is auto-detected from the file extension if not specified. Add `--private` to mark the attachment as visible only to users with elevated permissions on the server.

Post an attachment comment with `--comment` or `--comment-file`; a value of `-` for either option reads the comment from stdin. Empty or whitespace-only comments are rejected.

```bash
bzr attachment upload 12345 screenshot.png
bzr attachment upload 12345 data.csv --summary "Performance data" --content-type text/csv
bzr attachment upload 12345 patch.diff --flag "review?(alice@example.com)"
bzr attachment upload 12345 secret.bin --summary "internal trace" --private
bzr attachment upload 12345 fix.patch --comment "see #6789 for context"
bzr attachment upload 12345 fix.patch --comment-file notes.md
printf '%s\n' "Generated test log" | bzr attachment upload 12345 logs.txt --comment-file -
bzr attachment upload 12345 patch.diff --comment "sensitive context" --comment-private
bzr attachment upload 12345 fix.patch --patch
bzr attachment upload 12345 67890 24680 patch.diff --summary "Backport"
bzr --dry-run attachment upload 12345 67890 24680 patch.diff
```

| Option | Required | Description |
|--------|----------|-------------|
| `<BUG_ID>...` | Yes | Bug ID(s). One or more, before the file. A repeated ID exits 7. |
| `<FILE>` | Yes | File to upload |
| `--summary <S>` | No | Description of the attachment (default: filename) |
| `--content-type <MIME>` | No | MIME type (auto-detected if omitted; defaults to `text/plain` when `--patch` is set without an explicit type) |
| `--private` / `--no-private` | No | Mark the attachment private (or explicitly public; default public) |
| `--patch` / `--no-patch` | No | Mark the attachment a patch (or non-patch; default non-patch); `--patch` defaults `--content-type` to `text/plain` |
| `--comment <BODY>` | No | Post a comment alongside the attachment in the same API call; `-` reads stdin (mutually exclusive with `--comment-file`) |
| `--comment-file <PATH>` | No | Read the attachment comment from a UTF-8 file; `-` reads stdin (mutually exclusive with `--comment`; missing or non-UTF-8 paths exit 7) |
| `--comment-private` | No | Mark the comment posted via `--comment` or `--comment-file` private. Issues a follow-up `Bug.update` call (two API round-trips). Requires one comment source. |
| `--flag <F>` | No | Set flags (repeatable; see [Flag Syntax](#flag-syntax)) |

Agent note: for clearer audit trails, agents should usually pass `--summary` explicitly instead of relying on the filename-derived default.

**Output:**

One bug ID emits today's `UploadResult` (`bzr schema upload-result`) and the
`Uploaded attachment #N to bug #M (X bytes)` line. Two or more bug IDs prompt
for confirmation when the target count exceeds 10 (see `-y, --yes` above),
then emit the published `attachment-upload-batch-result` (`BatchUploadResult`)
instead: the same file is uploaded to every target, `uploaded` pairs each bug
with the attachment it received, and `failed` pairs a bug with an error. A
per-bug failure exits 11 (`BatchPartialFailure`) and leaves earlier uploads in
place — Bugzilla has no attachment-delete call, so a partial fan-out is never
rolled back. A `failed[]` entry carrying `step: "comment_private"` means the
attachment landed (the bug also appears in `uploaded`) and only the follow-up
`--comment-private` flip failed; do not retry it, or the same file uploads
again. That failure also stops the fan-out to any remaining bugs — the flip
almost always fails because the credential lacks `insider`/`editbugs`, which
would recur on every target and publish the private comment text on each of
them — and every bug the stop left untried gets its own `failed[]` entry with
`step: "not_attempted"` naming the bug whose flip failed. A `failed[]` entry
with no `step` is not proof the attachment was never created — a timeout after
the POST was accepted, or a 2xx response with no id in its body, both surface
as a bare failure — so list the bug's attachments before retrying one.

**Argument order:** an option may no longer sit between the bug IDs and the
file — it terminates the variadic, so the token after it has no positional
slot left. `bzr attachment upload 12345 --summary s patch.diff` now fails with
a clap `UnknownArgument` (exit 2). `upload 12345 patch.diff --summary s` and
`upload --summary s 12345 patch.diff` both still work. Separately, with an
all-numeric argument list the last token is always taken as the file, so
`bzr attachment upload 12345 67890` means bug `12345` and a file named `67890`,
not two bugs with a missing file.

**Preview:** `--dry-run` checks the file and the options and reports the upload
without connecting or reading credentials. It needs no confirmation or `--yes`,
whatever the number of bugs. The file's content is neither loaded nor printed. The
attachment has no ID yet, so `ids` is empty and `changes.bug_ids` lists every target:

```json
{"resource": "attachment", "action": "dry-run", "ids": [],
 "changes": {"bug_ids": [12345, 67890], "file_name": "fix.patch", "summary": "Backport",
             "content_type": "text/plain", "size": 2048, "is_private": false, "is_patch": true,
             "flags": [{"name": "review", "status": "?"}],
             "comment": "see #6789", "comment_private": true}}
```

`flags` is present only with `--flag`; `comment` and `comment_private` only with a
comment. The comment is read from the same source as in the upload, so a preview
consumes piped stdin. A `FILE` that is a pipe is also consumed, because its bytes are
counted. A missing or unreadable file exits 6 as in the upload. The preview does not
check that the bugs exist, or that the server accepts the file's size or type, the
flags or your permissions.

### `bzr attachment update`

Update metadata on an existing attachment.

```bash
bzr attachment update 67890 --summary "Updated patch"
bzr attachment update 67890 --obsolete
bzr attachment update 67890 --no-private
bzr attachment update 67890 --flag "review+"
bzr --dry-run attachment update 67890 --obsolete
bzr attachment update --from-json update.json
printf '%s\n' '{"is_obsolete":false,"flags":["review+"]}' |
  bzr attachment update 67890 --from-json -
```

`--dry-run` previews the change without connecting or reading credentials. It does
not check that the attachment exists. `changes` is the request body, with only the
requested fields:

```json
{"resource": "attachment", "action": "dry-run", "ids": [67890],
 "changes": {"is_obsolete": true}}
```

Each boolean property is a `--x` / `--no-x` pair: pass `--x` to set it true,
`--no-x` to set it false, or neither to leave it unchanged. (If both are given,
the last one on the command line wins.)

`--from-json` reads one JSON object. Arrays and unknown keys are rejected.

| JSON key | Type | Replaced by |
|----------|------|-------------|
| `id` | integer | (none) |
| `summary`, `file_name`, `content_type` | string | `--summary`, `--file-name`, `--content-type` |
| `is_obsolete`, `is_patch`, `is_private` | boolean | the matching `--x` / `--no-x` |
| `flags` | list of strings in the [Flag Syntax](#flag-syntax) | `--flag` (the whole list) |

- Give the attachment ID as an argument or as `id`. Giving both exits 7, even when they are equal.
- An omitted key leaves the property unchanged, and `false` is sent. `null` counts as omitted,
  except for `flags`.
- The input is checked before the configuration is read. Invalid input, a missing ID, and an
  update that changes nothing exit 7.

The payload shape is published as `bzr schema attachment-update-input`.

| Option | Required | Description |
|--------|----------|-------------|
| `<ATTACHMENT_ID>` | Unless the JSON has an `id` | Attachment ID |
| `--from-json <PATH>` | No | Read the update from a JSON object (`-` reads stdin) |
| `--summary <S>` | No | New summary |
| `--file-name <N>` | No | New file name |
| `--content-type <MIME>` | No | New content type |
| `--obsolete` / `--no-obsolete` | No | Mark obsolete / un-obsolete (unset = unchanged) |
| `--patch` / `--no-patch` | No | Mark as patch / non-patch (unset = unchanged) |
| `--private` / `--no-private` | No | Mark private / public (unset = unchanged) |
| `--flag <F>` | No | Set flags (repeatable; see [Flag Syntax](#flag-syntax)) |

---

## `bzr product` -- Product Operations

### `bzr product list`

List products accessible to the authenticated user.

```bash
bzr product list
bzr product list --type selectable
bzr --json product list
```

| Option | Required | Default | Description |
|--------|----------|---------|-------------|
| `--type <TYPE>` | No | "accessible" | Product type: `accessible`, `selectable`, or `enterable` |

### `bzr product view`

View product details including components, versions, and milestones.

```bash
bzr product view Fedora
bzr --json product view Fedora
```

### `bzr product create`

Create a new product (requires admin privileges).

```bash
bzr product create --name "New Product" --description "A new product"
bzr product create --name "New Product" --description "Desc" --version "1.0" --is-open true
bzr product create --from-json product.json --name "CLI name"
bzr --dry-run product create --name "New Product" --description "Preview"
```

| Option | Required | Default | Description |
|--------|----------|---------|-------------|
| `--from-json <PATH>` | No | | Read product fields from a JSON object (`-` reads stdin). Schema: `bzr schema product-create-input` |
| `--name <N>` | Yes unless JSON supplies it | | Product name |
| `--description <D>` | Yes unless JSON supplies it | | Product description |
| `--version <V>` | No | "unspecified" | Initial version |
| `--is-open <BOOL>` | No | true | Whether the product is open for bugs |

Agent note: this is a write operation with admin impact. For unattended workflows, prefer `--json` plus a preceding `bzr --json product view` or `bzr --json product list` check when you need to avoid duplicate names or confirm current state.

### `bzr product update`

Update an existing product (requires admin privileges).

```bash
bzr product update "My Product" --description "Updated description"
bzr product update "My Product" --is-open false
bzr product update "My Product" --default-milestone "2.0"
bzr product update --from-json product-update.json --is-open false
bzr --dry-run product update "My Product" --is-open false
```

| Option | Required | Description |
|--------|----------|-------------|
| `<NAME>` | Yes unless JSON supplies `name` | Product name or ID |
| `--from-json <PATH>` | No | Read product update fields from a JSON object (`-` reads stdin). Schema: `bzr schema product-update-input` |
| `--description <D>` | No | New description |
| `--default-milestone <M>` | No | Default milestone |
| `--is-open <BOOL>` | No | Whether the product is open for bugs |

---

## `bzr field` -- Field Name and Value Lookup

### `bzr field list`

Two forms. With no argument, lists the field **names** this server accepts; with a
name, lists that field's legal **values**.

#### No argument -- which names a write accepts

Enumerates every bug field name `bzr bug create` and `bzr bug update` accept for
`--field` / `--field-json`. Each row carries a `source` saying why the name is
accepted:

| `source` | meaning |
|----------|---------|
| `server` | the connected server's `field/bug` catalogue declares it |
| `bzr` | bzr models it as a canonical REST bug field |
| `both` | both sources name it |

Both spellings are listed because both are accepted. Bugzilla's catalogue reports
internal column names for several built-ins, while the write API takes the REST
names -- `status_whiteboard`/`whiteboard`, `short_desc`/`summary`,
`rep_platform`/`platform`, `bug_file_loc`/`url`, `blocked`/`blocks`. bzr does **not**
pair them in the output: it has no source for that mapping, and inventing one would
mean a hand-maintained table that drifts. The `source` column is the relationship it
does record. See
[ADR 0062](adr/0062-field-list-enumerates-the-accepted-write-field-set.md).

Three caveats:

- A field the server *removes* after its names were cached is still accepted on a
  cache hit, while this listing -- which always probes -- no longer shows it. That is
  the one accepted-but-unlisted case; closing it would mean probing on every write.
- A field *added* since the listing is a cache miss, which always re-probes, so it is
  never wrongly rejected.
- Listed means bzr will not refuse the key, **not** that Bugzilla will honour it.
  That covers the read-only catalogue names (`bug_id`, timestamps) and the read-only
  entries of bzr's `--fields` list, so `id`, `creator`, `creation_time`, and
  `last_change_time` appear with `source: bzr` and no write can set them.

```bash
bzr field list
bzr --json field list
bzr --json field list | jq -r '.data[] | select(.name | startswith("cf_")) | .name'
```

Schema: `bzr schema field-name`.

#### With a name -- which values a field accepts

List valid values for a bug field (e.g. status, priority, severity, resolution). For status fields, shows allowed state transitions.

Common field name aliases are resolved automatically (matching is case-insensitive). Aliases apply to this form only; the no-argument listing does no alias resolution.

| You type | API Field Name |
|----------|----------------|
| `file_loc` | `bug_file_loc` |
| `group` | `bug_group` |
| `id` | `bug_id` |
| `severity` | `bug_severity` |
| `status` | `bug_status` |
| `type` | `bug_type` |

Aliases only target built-in `bug_*` fields. Custom fields (which Bugzilla requires to use the `cf_` prefix) are unaffected. Fields without aliases (e.g. `priority`, `resolution`) are passed through as-is. Run `bzr field aliases` to see the full alias list.

```bash
bzr field list status
bzr field list priority
bzr --json field list severity
```

### `bzr field aliases`

Show all available field name aliases and their corresponding API field names.

```bash
bzr field aliases
bzr --json field aliases
bzr --output ndjson field aliases --fields alias
```

| Option | Required | Description |
|--------|----------|-------------|
| `--fields <F>` | No | Comma-separated JSON keys to keep (`--json`/`ndjson` only). See [Field Projection](#field-projection---fields----exclude-fields). |
| `--exclude-fields <F>` | No | Comma-separated JSON keys to drop (`--json`/`ndjson` only). |

Schema: `bzr schema field-alias` (one element of the array).

---

## `bzr user` -- User Operations

### `bzr user search`

Search for users by name or email.

```bash
bzr user search "alice"
bzr user search "alice" --details   # includes groups and login status
bzr --json user search "example.com"
```

| Option | Description |
|--------|-------------|
| `--details` | Show extended details (groups, login status). Only affects table output; JSON always includes all fields. Group visibility depends on caller privileges. |

### `bzr user create`

Create a new user (requires admin privileges).

```bash
bzr user create --email alice@example.com --full-name "Alice Smith"
bzr user create --email bob@example.com --password s3cret
bzr user create --email carol@example.com --login carol   # Bugzilla 5.3+ with use_email_as_login disabled
bzr user create --from-json user.json --email alice@example.com
bzr --dry-run user create --email alice@example.com --full-name "Alice Smith"
```

| Option | Required | Description |
|--------|----------|-------------|
| `--from-json <PATH>` | No | Read user fields from a JSON object (`-` reads stdin). Schema: `bzr schema user-create-input` |
| `--email <E>` | Yes unless JSON supplies it | User email |
| `--login <L>` | No | Login name (if different from email). Required on Bugzilla 5.3+ when `use_email_as_login` is disabled |
| `--full-name <N>` | No | Full name (visible alias: `--real-name`) |
| `--password <P>` | No | Password (server generates one if omitted) |

> **Note:** On Bugzilla 5.3+ with `use_email_as_login` disabled, the REST API has a
> conflict with the `login` field. Use `--api hybrid`, `--api xmlrpc`, or the
> matching per-server `api_mode`; Hybrid and XML-RPC send `--login` creates
> through XML-RPC to avoid this issue.

Agent note: if the server's login policy is not known, inspect existing users or
server conventions before automating `--login`. On affected Bugzilla 5.3+ setups,
prefer `api_mode = "hybrid"` as noted above.

### `bzr user update`

Update an existing user (requires admin privileges).

```bash
bzr user update alice@example.com --real-name "Alice J. Smith"
bzr user update alice@example.com --disable-login true --login-denied-text "Account suspended"
bzr user update --from-json user-update.json --disable-login false
bzr --dry-run user update alice@example.com --disable-login false
```

| Option | Required | Description |
|--------|----------|-------------|
| `<USER>` | Yes unless JSON supplies `user` | User login name |
| `--from-json <PATH>` | No | Read user update fields from a JSON object (`-` reads stdin). Schema: `bzr schema user-update-input` |
| `--real-name <N>` | No | New real name (visible alias: `--full-name`) |
| `--email <E>` | No | New email |
| `--disable-login <BOOL>` | No | Disable login |
| `--login-denied-text <T>` | No | Custom message shown when login is denied |

---

## `bzr group` -- Group Management

### `bzr group add-user`

Add a user to a group.

```bash
bzr group add-user --group testers --user alice@example.com
bzr --dry-run group add-user --group testers --user alice@example.com
```

`--dry-run` previews the change without connecting or reading credentials. It
does not check that the user or group exists. `group remove-user` previews the
same object with `"operation": "remove"`. The preview names the resource
`group`; the result of the real change names it `group_membership`:

```json
{"resource": "group", "action": "dry-run", "ids": [],
 "changes": {"operation": "add", "user": "alice@example.com", "group": "testers"}}
```

| Option | Required | Description |
|--------|----------|-------------|
| `--group <G>` | Yes | Group name |
| `--user <U>` | Yes | User email or login |

### `bzr group remove-user`

Remove a user from a group.

```bash
bzr group remove-user --group testers --user alice@example.com
bzr --dry-run group remove-user --group testers --user alice@example.com
```

| Option | Required | Description |
|--------|----------|-------------|
| `--group <G>` | Yes | Group name |
| `--user <U>` | Yes | User email or login |

### `bzr group list-users`

List all users in a group.

```bash
bzr group list-users --group admin
bzr group list-users --group admin --details   # includes groups and login status
bzr --json group list-users --group admin
```

| Option | Description |
|--------|-------------|
| `--group <G>` | **Required.** Group name |
| `--details` | Show extended details (groups, login status). Only affects table output; JSON always includes all fields. Group visibility depends on caller privileges. |

### `bzr group view`

View group details.

```bash
bzr group view admin
bzr --json group view admin
```

### `bzr group create`

Create a new group (requires admin privileges).

```bash
bzr group create --name "qa-team" --description "QA team members"
bzr group create --name "qa-team" --description "QA" --is-active true
bzr group create --from-json group.json --name "qa-team"
bzr --dry-run group create --name "qa-team" --description "QA team members"
```

| Option | Required | Default | Description |
|--------|----------|---------|-------------|
| `--from-json <PATH>` | No | | Read group fields from a JSON object (`-` reads stdin). Schema: `bzr schema group-create-input` |
| `--name <N>` | Yes unless JSON supplies it | | Group name |
| `--description <D>` | Yes unless JSON supplies it | | Group description |
| `--is-active <BOOL>` | No | true | Whether the group is active |

Agent note: this is an admin write. In automation, pair it with a preceding `bzr --json group view <name>` or existing state check when you need idempotent behavior.

### `bzr group update`

Update an existing group (requires admin privileges).

```bash
bzr group update qa-team --description "Updated QA team description"
bzr group update qa-team --is-active false
bzr group update --from-json group-update.json --is-active false
bzr --dry-run group update qa-team --is-active false
```

| Option | Required | Description |
|--------|----------|-------------|
| `<GROUP>` | Yes unless JSON supplies `group` | Group name or ID |
| `--from-json <PATH>` | No | Read group update fields from a JSON object (`-` reads stdin). Schema: `bzr schema group-update-input` |
| `--description <D>` | No | New description |
| `--is-active <BOOL>` | No | Whether the group is active |

---

## `bzr whoami`

Show the currently authenticated user, the server the identity resolved
against, and how the connection authenticated.

```bash
bzr whoami
bzr --json whoami
bzr --json whoami --fields server_name,auth_mode
```

| Option | Required | Description |
|--------|----------|-------------|
| `--fields <F>` | No | Comma-separated JSON keys to keep (`--json`/`ndjson` only). See [Field Projection](#field-projection---fields----exclude-fields). |
| `--exclude-fields <F>` | No | Comma-separated JSON keys to drop (`--json`/`ndjson` only). |

`whoami` takes no subcommand. (The former no-op `whoami show` alias was
removed in favor of the single bare form.)

The `--json` `data` object carries the server-provided identity fields plus two
connection-metadata fields resolved locally by `bzr`:

| Field | Description |
|-------|-------------|
| `id` | Bugzilla user id |
| `name` / `real_name` / `login` | identity fields (`null` when the server omits them) |
| `server_name` | the configured/inline server the identity resolved against — a named server's config key (e.g. `default`, `auto`), or the literal `(inline)` for an inline `--server-url` connection |
| `auth_mode` | how the connection authenticated: `api_key`, `token`, or `anonymous` |

```json
{
  "id": 1,
  "name": "admin@example.com",
  "real_name": "Admin User",
  "login": "admin@example.com",
  "server_name": "default",
  "auth_mode": "api_key"
}
```

Validate the shape with `bzr schema whoami`. `whoami` is an identity-derived
command, so it requires a credential; an anonymous connection fails before the
network call rather than returning `auth_mode: anonymous`.

Bugzilla 5.3+ and BMO-derived servers provide native `/rest/whoami`. Bugzilla
5.0 and 5.2 use an email-backed user lookup instead: configure a named server
with `bzr config set-server <NAME> ... --email <EMAIL>`, or pair an inline
`--server-url` invocation with `--server-email <EMAIL>`.

---

## `bzr server` -- Server Diagnostics

### `bzr server info`

Show server version and installed extensions.

```bash
bzr server info
bzr --json server info
bzr --json server info --fields version
```

| Option | Required | Description |
|--------|----------|-------------|
| `--fields <F>` | No | Comma-separated JSON keys to keep (`--json`/`ndjson` only). See [Field Projection](#field-projection---fields----exclude-fields). |
| `--exclude-fields <F>` | No | Comma-separated JSON keys to drop (`--json`/`ndjson` only). |

The `extensions` map is kept or dropped whole. `bzr schema server-info` prints the
schema of the full output.

### `bzr server capabilities`

Dump the server's capability surface as structured JSON: supported API
transports (`api_modes`) and auth modes, status-transition summaries, custom
field definitions, the attachment-size limit, and `supports_*` feature flags.
Complements `server info` with the behavior an agent needs to plan mutations.

Works without a saved config or API key. Fields a stock server does not expose
anonymously degrade to `null` rather than failing: `max_attachment_size` is only
fetched when a credential is present (Bugzilla's parameter is admin-gated) and is
reported in **bytes**; `flag_types` is `null` until a per-product path lands. The
`supports_*` flags are transport-derived — `supports_flag_requests: true` means
the flag-update endpoint exists, not that flag types are configured, so it can
coexist with `flag_types: null`.

```bash
bzr server capabilities --json
bzr --server-url https://bugzilla.example.com server capabilities --json
bzr server capabilities --json | jq .data.status_transitions
bzr server capabilities --json --fields api_modes,status_transitions
```

| Option | Required | Description |
|--------|----------|-------------|
| `--fields <F>` | No | Comma-separated JSON keys to keep (`--json`/`ndjson` only). See [Field Projection](#field-projection---fields----exclude-fields). |
| `--exclude-fields <F>` | No | Comma-separated JSON keys to drop (`--json`/`ndjson` only). |

Only top-level keys can be selected; `status_transitions`, `flag_types` and
`custom_fields` are kept or dropped whole. A selection changes the output, not the
requests bzr makes.

Example output:

```json
{
  "version": "5.0.4",
  "api_modes": ["rest"],
  "auth_modes": ["api_key"],
  "max_attachment_size": null,
  "status_transitions": [{"from": "NEW", "can_change_to": ["ASSIGNED", "RESOLVED"]}],
  "flag_types": null,
  "custom_fields": [{"name": "cf_release", "type": "single_select", "values": ["1.0"]}],
  "supports_comments": true,
  "supports_attachments": true,
  "supports_history": true,
  "supports_flag_requests": true
}
```

Validate the shape with `bzr schema server-capabilities`.

---

## `bzr classification` -- Classification Operations

### `bzr classification list`

List the server's classifications with their ID, name, description, and
product count. JSON output is the full classification array.

Bugzilla has no bulk classification endpoint, so bzr reads the names from the
`classification` field's legal values and fetches each one's detail.
Classifications are an optional feature. When a disabled server returns API
error 900, table output writes the disabled note to stdout. JSON output writes
an empty classification array to stdout and the note to stderr; NDJSON writes
no stdout records and the note to stderr. If Bugzilla successfully returns only
`Unclassified`, bzr preserves that row and writes the note to stderr.

```bash
bzr classification list
bzr --json classification list | jq '.data[].name'
```

### `bzr classification view`

View a classification by name or ID.

```bash
bzr classification view "Unclassified"
bzr --json classification view "Unclassified"
```

---

## `bzr component` -- Component Operations

### `bzr component list`

List a product's components with their ID, name, description, default
assignee, and active flag. Reads the same data as `bzr product view
<product>`; JSON output is the full component array.

```bash
bzr component list --product Fedora
bzr --json component list --product Fedora | jq '.data[].name'
```

### `bzr component view`

View a single component by exact name within a product. JSON output is the
`Component` object. Errors if the product has no component with that name.

```bash
bzr component view Fedora kernel
bzr --json component view Fedora kernel
```

### `bzr component create`

Create a new component in a product (requires admin privileges).

```bash
bzr component create --product Fedora --name "new-component" \
  --description "Handles new features" --default-assignee dev@example.com
bzr component create --from-json component.json --product Fedora
bzr --dry-run component create --product Fedora --name "new-component" \
  --description "Handles new features" --default-assignee dev@example.com
```

| Option | Required | Description |
|--------|----------|-------------|
| `--from-json <PATH>` | No | Read component fields from a JSON object (`-` reads stdin). Schema: `bzr schema component-create-input` |
| `--product <P>` | Yes unless JSON supplies it | Product name |
| `--name <N>` | Yes unless JSON supplies it | Component name |
| `--description <D>` | Yes unless JSON supplies it | Component description |
| `--default-assignee <E>` | Yes unless JSON supplies it | Default assignee email |

Agent note: this is safer after confirming the product exists with `bzr --json product view <product>` and that the assignee is valid with `bzr --json user search "<email-or-name>"`.

### `bzr component update`

Update a component through Red Hat Bugzilla's XML-RPC `Component.update`
capability. Stock Bugzilla is refused before a mutation request is sent. The
command requires an API key rather than a REST login token.

```bash
bzr component update --product Fedora --component kernel \
  --description "Kernel team component" --is-active true
bzr --dry-run component update --product Fedora --component kernel \
  --default-assignee maintainer@example.com
bzr component update --from-json update.json --is-active false
printf '%s\n' '{"product":"Fedora","component":"kernel","is_active":false}' |
  bzr --dry-run component update --from-json -
```

Product and component may each come from CLI or JSON. If a target appears in
both sources, its values must agree. Missing or blank merged targets and target
conflicts fail before connection. Explicit editable CLI values override JSON,
including `--is-active false`; omitted or null editable fields preserve the
server's values. At least one editable value is required after merging.
Dry-run uses identical input validation and does not connect to the server.
Inspect the input schema with `bzr schema component-update-input`.

| Option | Required | Description |
|--------|----------|-------------|
| `--from-json <PATH>` | No | Read one JSON object (`-` reads stdin) |
| `--product <P>` | Unless supplied in JSON | Product containing the component |
| `--component <C>` | Unless supplied in JSON | Current component name |
| `--description <D>` | One mutable field | New description |
| `--default-assignee <E>` | One mutable field | New default assignee |
| `--is-active <BOOL>` | One mutable field | New active state |

## `bzr config` -- Configuration Management

Configuration is stored in `~/.config/bzr/config.toml`. Multiple servers can be configured and switched between using aliases.

Config writes take an advisory lock on `config.lock` beside the config file. While another
bzr process holds it, bzr prints a warning that it is waiting. That warning and the Unix
permission warnings are tracing output on stderr: `--quiet`, or a `RUST_LOG` that excludes
`bzr=warn`, hides them.

### `bzr config import-bugzillarc`

Import server URLs and API keys from python-bugzilla configuration. Without `--path`, bzr reads
`/etc/bugzillarc`, `~/.bugzillarc`, and `~/.config/python-bugzilla/bugzillarc` in that order;
later files override earlier settings. An explicit `--path` reads only that file. The command is
local-only and does not contact imported servers.

`api_key` is imported as an inline bzr API key. `user`, `password`, and `cert` are reported as
unsupported and are not stored: python-bugzilla login credentials are not interchangeable with
an already-issued Bugzilla login token. Existing bzr server aliases with the same URL are updated;
otherwise bzr derives an alias from the URL host.

When `[DEFAULT]` contains `url`, that URL is imported with its existing exact-authority section
override behavior. A file without `DEFAULT.url` may instead contain one or more sections named by
full HTTP(S) URLs; each such section becomes a server using only that section's import settings.
Other section names are not URL targets in this mode. Settings in `DEFAULT` do not become credentials
for section-only targets, so credentials are never routed by a substring match or shared default.
A malformed URL section is rejected before bzr writes configuration. A `DEFAULT.url` or URL section
that contains a [login](#logins-in-server-urls) is refused with exit 7.

```bash
bzr config import-bugzillarc
bzr --json config import-bugzillarc --path ~/.bugzillarc
```

| Option | Required | Description |
|--------|----------|-------------|
| `--path <FILE>` | No | Import only this bugzillarc file instead of the standard search paths |

### `bzr config set-server`

Add or update a named server configuration.

```bash
export REDHAT_BZ_API_KEY=abc123
bzr config set-server redhat --url https://bugzilla.redhat.com --api-key-env REDHAT_BZ_API_KEY --email you@redhat.com
bzr config set-server mozilla --url https://bugzilla.mozilla.org --api-key-env MOZILLA_BZ_API_KEY
bzr config set-server internal --url https://bugzilla.internal --api-key-env INTERNAL_BZ_API_KEY --tls-insecure
bzr config set-server legacy --url https://bugzilla.example.com --api-key abc123
bzr config set-server public-bz --url https://bugzilla.example.org
```

The `--email` flag supplies the Bugzilla 5.0/5.2 fallback for named servers;
Bugzilla 5.3+ and BMO-derived servers use native `/rest/whoami`. Inline
connections use `--server-email` with `--server-url` instead.

Public Bugzilla servers can be configured without an API key for read-only
exploration:

```bash
bzr config set-server public-bz --url https://bugzilla.example.org
bzr --server public-bz bug list --product Firefox --limit 10
bzr --server-url https://bugzilla.example.org bug view 12345
bzr --server-url https://bugzilla.internal --server-tls-ca-cert /etc/pki/internal-ca.pem server info
bzr --server-url https://bugzilla.internal --server-tls-pin-now server info
```

Writes and identity-derived commands such as `whoami` and `bug my` require a
credential source and fail before writing when none is configured.

Automatic redirects are followed only within the original request's origin:
scheme, host, and port must all match. A same-host `http://` to `https://`
upgrade is also refused. Configure the server URL with `https://` directly;
otherwise credentials can be sent over cleartext HTTP before the redirect arrives.
Other cross-origin redirects remain refused to prevent forwarding credentials.

Ad-hoc `--server-url` invocations support prefixed TLS trust flags for
stateless internal-server runs: `--server-tls-insecure`,
`--server-tls-ca-cert <PATH>`, `--server-tls-pin-sha256 <PIN>`, and
`--server-tls-pin-now`. These choices are mutually exclusive, require
`--server-url`, and are never written to config. `--server-tls-pin-now`
captures the first certificate presented and pins it only for the current
process; use an explicit CA or fingerprint when CI needs reproducible trust.
There is no ad-hoc `--tls-pin-clear` equivalent because no pin is stored.

The `--tls-insecure` flag disables TLS certificate verification for the server. Use this for servers with self-signed, expired, or wrong-hostname certificates (e.g. internal Bugzilla instances behind corporate firewalls).

`--tls-insecure-acknowledged` suppresses only that server's disabled-verification
warning and requires `--tls-insecure`. It does not restore verification or silence
other diagnostics. The persisted `tls_insecure_acknowledged` boolean defaults to
false; true without `tls_insecure = true` is invalid configuration. Inline servers
have no acknowledgment control. Agents must obtain explicit user authorization
before enabling acknowledgment; repeated warnings or `--yes` are not consent.

`set-server` replaces the complete entry, including credentials and cached settings.
Resupply the intended URL, credential source and other settings when enabling or
revoking acknowledgment. For example, after the user authorizes acknowledgment:

```bash
bzr config set-server my-bz --url https://bugzilla.example.com --api-key-env BZR_API_KEY --tls-insecure --tls-insecure-acknowledged
# Revoke while retaining the same credential source and insecure trust choice:
bzr config set-server my-bz --url https://bugzilla.example.com --api-key-env BZR_API_KEY --tls-insecure
```

For an existing entry, editing only `tls_insecure_acknowledged = true` in
`config.toml` preserves its other settings; set it to false or remove that key to
restore the warning. Verify the selected entry has `tls_insecure = true` first.

The first server added is automatically set as the default.

| Option | Required | Description |
|--------|----------|-------------|
| `<NAME>` | Yes | Server alias name |
| `--url <URL>` | Yes | Server URL |
| `--api-key <KEY>` | No | API key value (less secure: can leak via shell history or process args) |
| `--api-key-env <ENV_VAR>` | No | Environment variable name containing the API key |
| `--api-key-command <JSON_ARGV>` | No | JSON array containing a credential helper program and its arguments |
| `--email <EMAIL>` | No | Login email for the Bugzilla 5.0/5.2 `whoami` fallback |
| `--auth-method <METHOD>` | No | Override auto-detected auth method (`header` or `query_param`) |
| `--tls-insecure` | No | Disable TLS certificate verification (self-signed, expired, wrong hostname) |
| `--tls-insecure-acknowledged` | No | Suppress this warning; requires `--tls-insecure` and explicit user authorization for agents |

#### Logins in server URLs

A server URL can contain a user name or password for HTTP Basic authentication, such as
`https://user:password@bugzilla.example.com`. `set-server`, `update-server` and
`import-bugzillarc` refuse to save such a URL (exit 7). `set-server --tls-pin-clear` saves no URL
and does not check it.

This includes a URL with a doubled scheme, such as `https://https://user:password@host`.

Write `/`, `\`, `?` and `#` in a user name or password as `%2F`, `%5C`, `%3F` and `%23`. As plain
characters they end the host part of the URL, so bzr can read such a URL as one without a login. It
then saves the URL and prints all of it up to the first `?` or `#`.

`--server-url` accepts a login for one invocation. A login that is already in the config file keeps
working. bzr sends both to the server, but leaves them out of its output, including logs. When bzr
cannot tell where a login ends, because the URL does not parse or has no host, it hides all
text before the last `@`. The request that only reads the certificate of an untrusted server goes
to the scheme, host and port, without the login, path and query.

#### Queries in server URLs

A server URL can be saved with a query or fragment, but requests to it usually fail, because bzr
adds the API path to the end. Output shows a query as `?...` and a fragment as `#...`. Only the
links of `bug view --web` contain them in full.

If a server URL has a query, a fragment or a login after a doubled scheme, request errors and logs
show only the server URL without the content of these parts, followed by `/...`. They do not show
the API path or the search terms.

bzr also prints text that the server sends back, in errors and in `-vvv` logs. If that text repeats
the address of the request, it can contain these parts.

#### TLS Options

| Flag | Description |
|------|-------------|
| `--tls-insecure` | Accept invalid TLS certificates |
| `--tls-ca-cert <PATH>` | Path to PEM CA certificate file |
| `--tls-pin-sha256 <HASH>` | Pin a certificate fingerprint |
| `--tls-pin-now` | Connect and pin the server's current certificate |
| `--tls-pin-clear` | Remove a stored certificate pin |

`--tls-pin-clear` only clears the pin; because that call cannot set or change
any other field, it is rejected at parse time when combined with `--api-key`,
`--api-key-env`, `--email`, `--auth-method`, `--tls-insecure`,
`--tls-ca-cert`, `--tls-pin-sha256`, or `--tls-pin-now`. To rotate a credential and remove
a pin on an existing profile, use
`bzr config update-server NAME --api-key-env NEW_KEY --clear tls-pin-sha256`.

Agent note: prefer `--api-key-env` in local shells, CI, and agent environments. API keys passed on the command line may end up in shell history or process listings, and inline keys are stored in `config.toml`. Verify public connectivity with `bzr server info`; use `bzr whoami` only after adding credentials.

### `bzr config set-default`

Change which server is used when `--server` is not specified.

```bash
bzr config set-default mozilla
```

### `bzr config remove-server <NAME>`

Remove a server alias from the config. Deletes the `[servers.<NAME>]` block.
If it references an OS keychain entry, preserve that entry while a surviving
profile in the removal's committed config snapshot references the same effective
service and account. The service defaults to `bzr`; the account defaults to each
profile's own name, so omitted and explicit defaults compare equally.
Delete an unreferenced entry only after the config write succeeds (idempotently —
a missing entry is not an error). A failed config write preserves the entry.
References acquired after commit or held in other config files are outside this
snapshot guarantee. The server must exist.

The check compares identical effective service/account strings. A native backend
can map different pairs to one physical credential; the Windows backend's default
delimiter mapping permits this ([mapping documentation][windows-keyring-mapping]).
That backend aliasing is outside this coordinate-pair guarantee.

[windows-keyring-mapping]: https://docs.rs/windows-native-keyring-store/1.1.0

Removing the current **default** server is refused while other servers
remain — set a new default first with `bzr config set-default <other>`.
Removing the **only** configured server is allowed and leaves the config
with no default. Emits the standard mutation JSON (`"action": "removed"`)
under `--json`.

```bash
bzr config remove-server staging
bzr --json config remove-server throwaway
```

### `bzr config rename-server <OLD> <NEW>`

Rename a server alias, preserving all of its fields. `<OLD>` must exist and
`<NEW>` must not. If the API key lives in the OS keychain under the default
account (the server name), the stored secret is moved to the new account so
credentials keep working; an explicitly configured `--account` is left as-is.
The destination must be unreferenced in this config and absent from the keychain;
occupied entries are refused even when their secret equals the source. An unreadable
destination is also refused before config or credentials change. The source is retained
while another profile in this config references its effective service/account. Otherwise
it is deleted only after config persistence succeeds.

A copy or config write failure retains the source. Before config replacement, a failed
write can leave an orphan destination copy. An error syncing the parent after replacement
can leave the renamed config visible. Inspect config before retrying or cleaning a copy.
A cleanup error occurs after the rename commits and can leave the old entry behind.

Default-account rename holds the config directory's lock for destination checks, source
retrieval and credential copy. A prolonged unlock or permission prompt during these calls
can make other config writers in the same directory wait, even with a different config
filename. Linux Secret Service permits very long prompt waits. Final source cleanup runs
after the config lock is released. Answer the prompt or terminate the pending rename to
release its lock; inspect config before cleaning any copied entry after cancellation.

These guarantees compare logical coordinate pairs within this config, with the same
[backend identity limitation](#bzr-config-remove-server-name) as removal.
If `default_server` pointed at `<OLD>`, it is updated to `<NEW>`. Emits the
standard mutation JSON (`"action": "renamed"`, with `previous_name`) under
`--json`.

```bash
bzr config rename-server stage staging
bzr --json config rename-server old-name new-name
```

### `bzr config update-server <NAME>`

Update an existing profile in place. Omitted fields, other profiles and the default selection
are preserved; `set-server` continues replacing the complete entry. Missing names exit 2.

Optional setters are `--url`, `--api-key`, `--api-key-env`, `--api-key-command`, `--email`,
`--auth-method`, `--tls-insecure`, `--tls-insecure-acknowledged`, `--tls-ca-cert`,
`--tls-pin-sha256` and `--tls-pin-now`. One new credential source replaces the old inline,
environment, helper, keyring reference or login token without resolving or executing it.
One new TLS mode replaces the previous mode. Repeatable `--clear FIELD` accepts
`credentials`, `email`, `auth-method`, `tls-insecure`, `tls-insecure-acknowledged`,
`tls-ca-cert` and `tls-pin-sha256`. Clearing credentials only removes local values/references:
it neither deletes a keychain secret nor revokes a remote token. Empty requests, unknown clears,
multiple sources, and setting/clearing the same field are rejected.

Successful JSON and NDJSON results omit the optional `url` field so an unrelated edit does not
echo credentials stored in the URL. The saved URL is preserved; `set-server` output is unchanged.
A new `--url` that contains a [login](#logins-in-server-urls) is refused with exit 7, also with
`--dry-run`. A login that is already saved does not block other edits.

An endpoint change requires explicit credential clear/replacement and explicit clearing or
replacement of existing TLS overrides. Only trailing-slash differences count as the same
endpoint. Repointing invalidates discovered state, stale issuer information and insecure-warning
acknowledgement; explicit auth/API-mode overrides remain. Clearing an auth-method override
permits retained same-endpoint discovery to govern. Clearing insecure also clears acknowledgement;
restating insecure on the same endpoint preserves an omitted acknowledgement. Agents must obtain
explicit user authorization before enabling acknowledgement; warning noise is not consent.

```sh
bzr config update-server work --email alice@example.com
bzr config update-server work --api-key-env NEW_BZR_KEY
bzr config update-server work --clear tls-insecure-acknowledged
bzr config update-server work --url https://new.example.com --clear credentials --clear tls-ca-cert
bzr --dry-run --json config update-server work --email alice@example.com
```

`--dry-run` validates offline without creating a config lock or writing settings. Its shared
`dry-run-result` has resource `server`, ids `[]`, and `changes` with `name`, sorted unique
`updated_fields` (explicit setter names), `cleared_fields` (explicit clear names),
`discovery_invalidated` (endpoint identity changed, even with no cache), and
`pending_pin_capture` (`--tls-pin-now` requested). Preview lists omit values and implicit cleanup.
Actual updates use `config-result` with action `updated`.

Real `--tls-pin-now` requires interactive confirmation and refuses `--no-input`. It contacts
only the proposed HTTPS scheme/host/port origin, without URL userinfo, path, query or fragment;
the saved profile URL stays unchanged. The destination and fingerprint appear before consent.
Capture/confirmation happens outside the lock; changed endpoint or TLS settings under the lock
cause refusal with a retry remedy, while unrelated concurrent edits survive. A dry-run with
`--tls-pin-now` validates HTTPS eligibility but previews pending intent without connecting or
confirming; it does not validate a certificate that has not been observed.

### `bzr config show`

Display the current configuration. Inline API keys and tokens appear as `***` in table,
JSON, and NDJSON output. A [login](#logins-in-server-urls) in a server URL is left out, and a
[query or fragment](#queries-in-server-urls) is shown as `?...` or `#...`.

On stock Bugzilla 5.0 and 5.2, an explicitly pinned REST header profile can receive
HTTP 401 and Bugzilla code 102 for a restricted bug the member can read. bzr reports
that refusal directly, with a hint explaining that these servers ignore the API-key
header on REST and naming the configuration edit. The hint appears only for an
explicitly header-pinned profile receiving initial HTTP 401 / Bugzilla code 102;
it is included in the existing error message in table, JSON and NDJSON output.
bzr does not retry or edit the profile. To migrate the existing profile, change only
it with `bzr config update-server <NAME> --auth-method query-param`. This preserves its credential source and TLS settings.
Fresh unpinned profiles use existing auth detection.

The `Auth Source` field (`auth_method_source` in JSON) displays `pinned`, `detected`, or
`unstamped`. An explicit pin keeps the `pinned` marker in the server's profile. Confirmed detection
writes `auth_method_source = "differential-probe"` in that profile's `discovery` table.
Copying the display label `detected` into the file would cause bzr to probe again on its
next connection.

```bash
bzr config show
bzr --json config show
bzr --json config show --fields config_file,default_server
```

| Option | Required | Description |
|--------|----------|-------------|
| `--fields <F>` | No | Comma-separated JSON keys to keep (`--json`/`ndjson` only). See [Field Projection](#field-projection---fields----exclude-fields). |
| `--exclude-fields <F>` | No | Comma-separated JSON keys to drop (`--json`/`ndjson` only). |

The `servers` map is kept or dropped whole; keys inside a server, such as `url`, cannot be
selected. A selection does not change the masking of credentials.

Schema: `bzr schema config`.

### `bzr config set-keyring <server> [--service NAME] [--account NAME]`

Store an API key for a previously-configured server in the OS keychain
(macOS Keychain, Windows Credential Manager, or Linux Secret Service).
Use `--api-key-env <ENV>` or `--api-key-stdin` for scripted import; they are mutually
exclusive. Without either source, hidden input requires a terminal and interaction
to be enabled. `--no-input` or non-terminal stdin without a selected source exits 7.
Selected environment input must be set, nonempty UTF-8; selected stdin is unmasked, reads to EOF
and strips one final LF or CRLF, preserving other text. Empty or unreadable input
exits 7 before keychain storage when keyring support is enabled. Builds without keyring
support exit 12 with a rebuild hint before reading input. After storage, `config.toml` is
rewritten to drop an existing `api_key`, `api_key_env`, or `api_key_command` and add an
`api_key_keyring` reference.

- `--service NAME` overrides the keyring service name (default: `bzr`).
- `--account NAME` overrides the keyring account name (default: the
  server alias).

Example:

```bash
$ bzr config set-keyring prod
Enter API key for service='bzr' account='prod' (input hidden):
Stored API key for server 'prod' in OS keychain (service=bzr, account=prod)
```

### `bzr config unset-keyring <server>`

Clear the server's `api_key_keyring` reference from `config.toml`. Delete the
keychain entry only when no surviving profile in this config references the same
effective service/account; invalid profiles also protect their references.
The server entry and any other configured credential source are preserved. If no
API key source remains, re-run `bzr config set-server` or `bzr config set-keyring`
before writes; public reads can still work.

Missing keychain entries are silently ignored during last-reference cleanup.
The server must still have a keyring reference to unset. Cleanup happens after
config persistence; a write error preserves the secret, and a cleanup error may
leave an unreferenced entry after the reference was cleared. Protection uses the
same logical-coordinate and same-config boundaries as removal.

### `bzr config migrate-to-keyring <server> [--service NAME] [--account NAME] --yes`

Copy an existing inline or env-backed API key into the OS keychain.

- For **inline** sources, `config.toml` is rewritten: `api_key` is
  dropped and `api_key_keyring` is added.
- For **env** sources, `config.toml` is left unchanged — the env var may
  be shared with other tools. The secret is still stored in the
  keychain so you can later edit `config.toml` manually to switch over.

`--yes` (or `-y`) is required to confirm the migration. This global flag may appear before or after the subcommand.

---

## Credential storage

`bzr` supports four mutually exclusive API key sources per server:

| Source | Config field | Typical use |
|---|---|---|
| Inline | `api_key = "..."` | Personal dev machines with hardened file permissions |
| Environment variable | `api_key_env = "BZR_API_KEY"` | Headless servers, CI/CD, containers |
| Command | `api_key_command = ["op", "read", "op://Private/Bugzilla/credential"]` | Rotating keys in an external password manager |
| OS keychain | `api_key_keyring = {}` | Desktop workstations with an unlocked keychain daemon |

A named server can have one API-key source, a login token, or no credentials.

### Command-backed keys

Configure the standard bzr file using a JSON argv. Quote the whole array as one CLI argument.

```sh
bzr config set-server work --url https://bugzilla.example.com \
  --api-key-command '["op","read","op://Private/Bugzilla/credential"]'
bzr --server work whoami
```

Only the standard config file and paths referring to that same file can authorize a helper.
For URL-derived and saved-query targets, bzr checks the server choice against the trusted file.
When several configured servers match a bug-list URL hostname, the first name in lexical order wins.
A separate file selected by `--config` or `BZR_CONFIG` can be inspected with `config show`.
Automatic config updates replace the standard file. Use a symlink for a durable alias.
A hard link still points at the previous file after replacement, so it loses execution authority.
Keep the standard config, its directory, the helper and PATH under your control.
Use a program name on PATH or an absolute executable path. Windows requires a native
.exe. Put pipelines inside an operator-managed executable script.

The selected server runs the argv directly at most once per invocation. The helper
inherits stdin and stderr for unlock prompts. It has 30 seconds to exit and close
stdout. Print a single UTF-8 key of up to 16,384 bytes including its optional LF or
CRLF. Remaining spaces are preserved and control characters are rejected.
On timeout or lookup cancellation, bzr terminates descendants still attached to the
helper's Unix process group or Windows job, even if the direct helper has exited.
On Unix, launch bzr with the default SIGCHLD disposition or a handler that leaves the
helper waitable. Explicitly ignoring SIGCHLD or setting SA_NOCLDWAIT causes a config
error (exit 3) before the helper runs. Programs embedding bzr must keep the disposition
stable and let bzr alone reap the helper until lookup and cleanup finish.

On Unix, foreground helpers receive terminal control for prompts. bzr restores it
when collection ends or startup fails. Other foreground jobs retain their terminal.
If bzr held the foreground at helper launch and Ctrl-Z stops the helper at a prompt,
bzr returns the terminal to its own job and tries to suspend it. If the job stops,
the shell regains the terminal.
`fg` gives the terminal back to the helper and resumes its prompt. After `bg`, a helper
that reads the terminal, directly or through one of its child processes, stops again
until `fg`. If the helper ignores SIGTTIN, a child's prompt instead keeps waiting until
the deadline. Only the time bzr actually spends suspended by its own stop signal
pauses the 30-second deadline. Other stops of the bzr job count toward it.

Inside a command substitution such as `identity=$(bzr whoami)`, Ctrl-Z depends on
whether bzr held the terminal foreground when it launched the helper.

- If it did, bzr tries to suspend its job as above. If the substitution shares an
  orphaned process group with the shell, the kernel can discard the stop signal.
  In that case bzr resumes the helper immediately and the deadline keeps running.
- If it did not, bzr does not coordinate suspension. A stopped helper stays stopped
  until the deadline terminates it and its attached descendants.

A successful lookup leaves background services running. Services must close or
redirect their copies of credential stdout so lookup can complete. Ordinary errors
(such as oversized output or a nonzero exit) clean up the direct helper without
terminating its services. Independently supervised services outside the group or job
are unaffected; abrupt termination of bzr itself is outside this cleanup guarantee.
A failed helper produces a config error (exit 3). The key enters bzr’s existing
redaction path. Keep secrets out of argv, which `config show` displays, and out
of the helper’s own stderr. To replace the command with a manually supplied keyring
credential, use `config set-keyring`. Dynamic command credentials cannot be migrated
using `config migrate-to-keyring`.

### Headless / CI environments

Keychain access requires an unlocked user keyring daemon, which is
typically not available in headless servers, CI runners, or containers.
Use the environment variable source instead:

```toml
[servers.ci]
url = "https://bugzilla.example.com"
api_key_env = "BZR_API_KEY"
```

Inject the secret at runtime without writing it to disk:

**GitHub Actions:**

```yaml
    - name: Run bzr
      env:
        BZR_API_KEY: ${{ secrets.BZR_API_KEY }}
      run: bzr bug list --status NEW
```

**systemd drop-in:**

```ini
[Service]
EnvironmentFile=/etc/bzr.env    # mode 0600, owner root
```

**Docker:**

```dockerfile
ENV BZR_API_KEY=""
# Inject at runtime: docker run -e BZR_API_KEY=... ...
```

See also: `docs/troubleshooting.md` for platform-specific keychain
troubleshooting.

---

## `bzr template` -- Bug Template Management

Templates store named sets of default field values for bug creation. They are
saved in the config file and can be used with `bzr bug create --template`.

### `bzr template save`

Save a named template with default field values for `bug create`. Templates can
store routing fields and one-call create metadata: URL, whiteboard, target
milestone, deadline, CC, keywords, groups, and flags.

```bash
bzr template save security-bug --product Security --component Triage \
  --priority P1 --severity critical
bzr template save kernel-bug --product Fedora --component kernel --assignee dev@example.com
bzr template save security-routing --product Security --component Triage \
  --whiteboard needs-triage --cc triage@example.com --flag 'review?'
```

| Option | Required | Description |
|--------|----------|-------------|
| `<NAME>` | Yes | Template name |
| `--product <P>` | No | Default product |
| `--component <C>` | No | Default component |
| `--version <V>` | No | Default version |
| `--priority <P>` | No | Default priority |
| `--severity <S>` | No | Default severity |
| `--assignee <A>` | No | Default assignee |
| `--op-sys <OS>` | No | Default operating system |
| `--rep-platform <PLAT>` | No | Default hardware platform (visible alias: `--platform`; stored key stays `rep_platform`) |
| `--description <D>` | No | Default description |
| `--url <U>` | No | Default URL field |
| `--whiteboard <W>` | No | Default Status Whiteboard |
| `--target-milestone <M>` | No | Default Target Milestone |
| `--deadline <DATE>` | No | Default deadline (`YYYY-MM-DD`) |
| `--cc <C>...` | No | Default CC entries (comma-separated, repeatable) |
| `--keywords <K>...` | No | Default keywords (comma-separated, repeatable) |
| `--groups <G>...` | No | Default groups (comma-separated, repeatable) |
| `--flag <F>...` | No | Default Bugzilla flag updates. See [Flag Syntax](#flag-syntax). |

At least one field must be set.

When used with `bzr bug create --template <NAME>`, these values are applied as
defaults. Explicit `bug create` flags still override the template values.

Agent note: templates are agent-friendly because they remove repeated
server-specific defaults from future `bug create` calls. Prefer them when agents
repeatedly file similar bugs.

### `bzr template list`

List all saved templates.

```bash
bzr template list
bzr --json template list
bzr --json template list --fields product,component
```

| Option | Required | Description |
|--------|----------|-------------|
| `--fields <F>` | No | Comma-separated JSON keys to keep (`--json`/`ndjson` only). See [Field Projection](#field-projection---fields----exclude-fields). |
| `--exclude-fields <F>` | No | Comma-separated JSON keys to drop (`--json`/`ndjson` only). |

The flags select keys inside each template. Every template name stays in the output:

```json
{"fedora-kernel":{"product":"Fedora","component":"kernel"},"triage-only":{}}
```

Without these flags, JSON output includes every stored template field, including
the create metadata fields. Unset fields are omitted from the saved config and from JSON values.

Schema: `bzr schema template-list` (the whole object, keyed by name).

### `bzr template show`

Show details of a template.

```bash
bzr template show security-bug
bzr --json template show security-bug
bzr --json template show security-bug --exclude-fields description
```

| Option | Required | Description |
|--------|----------|-------------|
| `--fields <F>` | No | Comma-separated JSON keys to keep (`--json`/`ndjson` only). See [Field Projection](#field-projection---fields----exclude-fields). |
| `--exclude-fields <F>` | No | Comma-separated JSON keys to drop (`--json`/`ndjson` only). |

Use `--json` when an agent needs the full stored-default object, including
`url`, `whiteboard`, `target_milestone`, `deadline`, `cc`, `keywords`,
`groups`, and `flags`.

Schema: `bzr schema template`.

### `bzr template update`

Edit an existing template in place. A supplied field flag replaces that field;
an omitted flag leaves it unchanged. `--clear <FIELD>` is repeatable and resets a
stored field. Valid clear names are `product`, `component`, `version`,
`priority`, `severity`, `assignee`, `op-sys`, `rep-platform`, `description`,
`url`, `whiteboard`, `target-milestone`, `deadline`, `cc`, `keywords`, `groups`,
`flag`, and `flags`. At least one change is required, and a fully-cleared
template is rejected (exit 7). If a field is both set and cleared in one call,
`--clear` wins.

```bash
bzr template update security-bug --severity blocker
bzr template update security-bug --clear assignee
bzr template update security-bug --target-milestone M1 --clear whiteboard
```

### `bzr template delete`

Delete a saved template.

```bash
bzr template delete security-bug
```

---

## `bzr query` -- Saved Query Management

Manage saved queries — reusable bug searches stored in your config file.

### `bzr query save`

Save a named query with filters.

```bash
# Save a structured list query
bzr query save firefox-new --product Firefox --status NEW --status ASSIGNED --limit 25

# Save a free-text search query
bzr query save crashes --search "crash in tab" --limit 10

# Save with multiple filters
bzr query save my-p1 --assignee me@example.com --priority P1 --status NEW --status ASSIGNED

# Import a query from a Bugzilla URL
bzr query save my-query --from-url "https://bugzilla.example.com/buglist.cgi?product=Firefox&bug_status=NEW"

# Save a date-range query (recent activity)
bzr query save recent-firefox --product Firefox --changed-since 2026-04-01
```

`--from-url`, `--search`, and structured manual filter flags (including `--tag`) are mutually exclusive input modes. Multiple structured filters may be combined. Date overrides remain valid with URL and search modes.

| Option | Required | Description |
|--------|----------|-------------|
| `<NAME>` | Yes | Query name |
| `--from-url <URL>` | No* | Import query from a Bugzilla buglist.cgi URL. Mutually exclusive with manual filter flags (`--search`, `--product`, `--component`, etc.). |
| `--product <P>` | No* | Filter by product name (repeatable; prefix with `!` to exclude) |
| `--component <C>` | No* | Filter by component name (repeatable; prefix with `!` to exclude) |
| `--status <S>` | No* | Filter by status (repeatable; prefix with `!` to exclude) |
| `--assignee <A>` | No* | Filter by assignee login substring (repeatable; `!` prefix excludes substring matches; bare `!` is invalid) |
| `--creator <C>` | No* | Filter by creator login substring (repeatable; `!` prefix excludes substring matches; bare `!` is invalid) |
| `--priority <P>` | No* | Filter by priority (repeatable; prefix with `!` to exclude) |
| `--severity <S>` | No* | Filter by severity (repeatable; prefix with `!` to exclude) |
| `--search <Q>` | No* | Free-text search query |
| `--limit <N>` | No | Max results |
| `--fields <F>` | No | Stored with the query (comma-separated built-in fields or Bugzilla custom fields named `cf_*`); at run time sets the fields requested from the server and selects table columns. Under `--json`, the object contains only the selected fields (gh-style; `id` is included only when requested). |
| `--exclude-fields <F>` | No | Stored with the query (comma-separated); at run time drops those fields from the server request and removes table columns. Under `--json`, the object omits the dropped fields (including custom `cf_*` fields and `id`, when excluded). |
| `--created-since <DATE>` | No | Save a `creation_time >= DATE` filter into the query. Same accepted forms as [`bzr bug list --created-since`](#date-format). |
| `--changed-since <DATE>` | No | Save a `last_change_time >= DATE` filter into the query. Same accepted forms as [`bzr bug list --changed-since`](#date-format). |

At least one filter must be set. Use either `--from-url` or one or more manual filter flags.

When `--from-url` is used, `--limit`, `--fields`, and `--exclude-fields` may still be provided and will be stored with the saved query as overrides.

All `bzr bug list` filter flags are also accepted; see
[bug list](#bzr-bug-list) for syntax and semantics, including the
`--whiteboard`, `--target-milestone`, `--version`, `--op-sys`,
`--platform`, `--resolution`, `--qa-contact`, and `--url` filters
added in #158.

Agent note: saved queries are useful for agents because they turn multi-flag searches into stable named workflows. Pair them with `bzr --json query run <name>` for deterministic reuse.

### `bzr query list`

List all saved queries.

```bash
bzr query list
bzr --json query list --fields kind,product
```

| Option | Required | Description |
|--------|----------|-------------|
| `--fields <F>` | No | Comma-separated JSON keys to keep (`--json`/`ndjson` only). See [Field Projection](#field-projection---fields----exclude-fields). |
| `--exclude-fields <F>` | No | Comma-separated JSON keys to drop (`--json`/`ndjson` only). |

The flags select keys inside each saved query, and every query name stays in the output. They do
not select bug fields: a saved query stores that choice under its own keys `fields` and
`exclude_fields`, and `query run` applies it.

Schema: `bzr schema query-list` (the whole object, keyed by name).

### `bzr query show`

Show details of a saved query.

```bash
bzr query show firefox-new
bzr --json query show firefox-new --fields kind,fields,exclude_fields
```

| Option | Required | Description |
|--------|----------|-------------|
| `--fields <F>` | No | Comma-separated JSON keys to keep (`--json`/`ndjson` only). See [Field Projection](#field-projection---fields----exclude-fields). |
| `--exclude-fields <F>` | No | Comma-separated JSON keys to drop (`--json`/`ndjson` only). |

The flags select keys of the saved query. The keys `fields` and `exclude_fields` hold the bug
fields that `query run` selects.

For URL-sourced queries (saved with `--from-url`), the output also includes the
original source URL, the associated server name, and a count of raw passthrough
parameters. In JSON format, the full list of raw parameters is included.

Schema: `bzr schema query`.

### `bzr query update`

Edit an existing saved query in place. A supplied filter flag (repeatable)
replaces that field's saved list; a scalar flag (`--limit`, `--fields`,
`--search`, `--created-since`, ...) replaces that value; an omitted flag leaves
it unchanged. `--clear <FIELD>` (repeatable; names match the long flags, e.g.
`status`, `limit`, `search`, `created-since`, `sort`) resets a saved field. At
least one change is required, and an update that would leave the query with no
filters is rejected (exit 7). Raw passthrough params from an existing
`--from-url` query are preserved during manual updates. `--sort` / `--order`
set the persisted ordering; explicit `--order` requires `--sort`. If a field is both set and cleared in one call,
`--clear` wins.

`--from-url <URL>` refreshes the saved query from a Bugzilla `buglist.cgi` URL.
This replaces the saved URL-derived filters, raw passthrough params, source
URL, and associated server with the newly parsed URL. It is mutually exclusive
with `--search`, manual filter flags, and `--clear`. `--limit`, `--fields`,
`--exclude-fields`, `--created-since`, `--changed-since`, `--sort`, and
`--order` may still be supplied as stored overrides for the refreshed query.
An explicit `--order` requires `--sort` in this invocation.

```bash
bzr query update firefox-new --status ASSIGNED
bzr query update firefox-new --limit 100 --clear severity
bzr query update firefox-web --from-url "https://bugzilla.example.com/buglist.cgi?product=Firefox&bug_status=NEW"
```

| Option | Required | Description |
|--------|----------|-------------|
| `<NAME>` | Yes | Query name |
| `--from-url <URL>` | No | Refresh query from a Bugzilla buglist.cgi URL. Mutually exclusive with `--search`, manual filter flags, and `--clear`. |
| `--search <Q>` | No | Replace the saved free-text search. Conflicts with `--from-url` and structured manual filters including `--tag`; date overrides remain valid. |
| `--limit <N>` | No | Replace the saved limit; with `--from-url`, overrides the URL's `limit=` value |
| `--fields <F>` | No | Replace the saved field selection; with `--from-url`, stores this selection on the refreshed query |
| `--exclude-fields <F>` | No | Replace the saved field exclusion; with `--from-url`, stores this exclusion on the refreshed query |
| `--created-since <DATE>` | No | Replace the saved `creation_time` filter. Same accepted forms as [`bzr bug list --created-since`](#date-format). |
| `--changed-since <DATE>` | No | Replace the saved `last_change_time` filter. Same accepted forms as [`bzr bug list --changed-since`](#date-format). |
| `--clear <FIELD>` | No | Reset a saved field during manual updates. Not valid with `--from-url`. |

Manual `bzr bug list` filter flags are also accepted for non-URL updates; see
[`query save`](#bzr-query-save) and [bug list](#bzr-bug-list) for the shared
filter syntax.

### `bzr query delete`

Delete a saved query.

```bash
bzr query delete firefox-new
```

### `bzr query run`

Execute a saved query. Supports runtime filter, limit, field and server
overrides, plus count-only output.

```bash
# Run a saved query
bzr query run firefox-new

# Run with a different limit
bzr query run firefox-new --limit 10

# Count matching bugs without printing rows
bzr query run firefox-new --count

# Run with field selection
bzr query run firefox-new --fields id,summary,status
bzr query run firefox-new --fields id,summary,cf_release

# Run against a different server
bzr query run my-query --server other-server --limit 50

# Replace saved status and actor filters for this run
bzr query run firefox-new --status ASSIGNED --status REOPENED --assignee me@example.com

# Run with a different date cutoff
bzr query run recent-firefox --changed-since 2026-05-01
```

| Option | Required | Description |
|--------|----------|-------------|
| `<NAME>` | Yes | Query name |
| `--limit <N>` | No | Override the saved limit |
| `--offset <N>` | No | Skip the first N matches (manual paging past `--limit`). Mutually exclusive with `--paginate`; cannot be combined with `--count` or with an effective `--limit 0` when N is nonzero. |
| `--paginate` | No | Fetch successive pages when the effective limit is positive. Cannot be combined with `--count`. |
| `--count` | No | Print only the count of matching bugs — an integer (table) or `{"count": N}` (JSON). Fetches ids only and lifts the row limit, so the count reflects all matches (bounded by the server's max-results setting). Ignores saved and per-run `--fields` and `--limit`; sort settings do not affect the count output. |
| `--fields <F>` | No | Comma-separated built-in fields or Bugzilla custom fields named `cf_*` requested from the server; in table output, selects which columns to show (in order). Under `--json`, the object contains only the selected fields (gh-style; `id` is included only when requested). |
| `--exclude-fields <F>` | No | Comma-separated fields dropped from the server request; in table output, removes those columns. Under `--json`, the object omits the dropped fields (including custom `cf_*` fields and `id`, when excluded). |
| `--server <NAME>` | No | Use the global server selection to override the server stored in the saved query. May appear before or after the subcommand; omitted selection falls back to the saved server, then `BZR_SERVER`, then the configured default. |
| `--created-since <DATE>` | No | Override the saved `creation_time` filter for this run. Same accepted forms as [`bzr bug list --created-since`](#date-format). |
| `--changed-since <DATE>` | No | Override the saved `last_change_time` filter for this run. Same accepted forms as [`bzr bug list --changed-since`](#date-format). |

The sixteen shared `bzr bug list` filters are accepted: `--product`,
`--component`, `--status`, `--priority`, `--severity`, `--whiteboard`,
`--target-milestone`, `--version`, `--op-sys`, `--platform`, `--resolution`,
`--qa-contact`, `--url`, `--tag`, `--assignee` and `--creator`. Passing a flag
replaces that field's saved list; repeated flags supply the complete replacement
list. Omitting a flag keeps the saved values. This applies to structured,
free-text and imported URL queries, preserving free text and unrelated imported
parameters. These overrides apply to this run only — to change a saved field
permanently use
[`bzr query update`](#bzr-query-update) (with `--clear <FIELD>` to
reset one). Manual filter updates retain raw URL parameters. If an imported query
has a colliding raw filter alias, persist its replacement by refreshing the
corrected URL with `query update --from-url`.

### `bzr query snapshot`

```bash
bzr query snapshot firefox-new monday.json
```

Write every visible match to a **new** private file. Choose a trusted directory and
protect the file like your config. It contains the server base URL, name, full saved
definition (including any imported URL), Unix completion time `captured_at`, `version: 1`,
`complete: true`, `count` and `bugs`. Each bug has an ID and a UTC `last_change_time`
to the second. Inspect the format with `bzr schema query-snapshot`. After publication
the command prints the count (`count-result` under JSON or NDJSON). An existing path
is never overwritten. The file size limit is 128 MiB.

Server selection follows `query run`, including anonymous access. Remove credentials
from imported URLs and use a server base without login, query or fragment. Keep sensitive
text out of filters. The scan replaces limits, offsets, field selection and sort order.
It requests 100 rows at a time in ID order, advances by the returned length even when
the server caps results, and requires an empty page within 10,000 requests.
Missing fields, invalid timestamps, repeated IDs or out-of-order pages fail the scan.
Raw filters and quicksearch use REST. Some servers ignore paging for quicksearch.
If pages repeat, use a structured query. Concurrent edits can shift rows between
requests without detection.

### `bzr query compare`

```bash
bzr query compare firefox-new monday.json --json
```

Compare the saved file with another complete scan. Keep the same server URL, name
and exact saved definition. Even a limit-only edit invalidates the baseline. A file
with the wrong version, a missing completion flag or fields, a count mismatch,
invalid timestamps or IDs out of sequence is rejected before searching.
Use a trusted original file. These checks cannot detect deliberate edits that
preserve the format. The command leaves the file untouched.

- `entered` lists IDs visible only now.
- `left` lists IDs visible only in the file.
- `changed` lists matches in both with unequal `last_change_time`, each with
  `id`, `before` and `after`. Comments alone can change this time.

Each group is in ascending ID order. Table output lists the differences or says
`No changes.`. JSON places one `query-comparison` object in `.data`. NDJSON emits
that object on one line. Empty groups are empty arrays. Compare with the same account.
Visibility changes can look like membership changes. Edits within one second may be
indistinguishable.

#### Inspect departed bugs

```bash
bzr query compare firefox-new monday.json --explain-left --json
```

Use `--explain-left` to inspect the first 20 departed IDs in ascending order.
This authorizes reads for IDs from the file. Protect the output like bug history.
After a successful comparison, each lookup makes one request for current state and
at most one more for history or credential verification. These extra requests
(up to 40) skip retries and redirects, including when `--retry` is set.

The table shows details below each departed ID. JSON and NDJSON add `departures`
in `left` order and `departure_limit_reached`, true at 20 or more departures.
Each row contains `id` and an `outcome`.

- `visible` includes `current` status, resolution, product, version and target
  milestone. Null means unset or unavailable. In REST and Hybrid, `history.recorded`
  lists entries strictly after that bug's saved `last_change_time`, with `who`, `when`
  and `changes` (field name, removed and added values and optional attachment ID).
  An empty array means no recorded changes. In XML-RPC, `history` is `"unsupported"`.
- `not_found` means Bugzilla reported the ID missing.
- `inaccessible` means Bugzilla denied access to the anonymous reader or to a
  verified account. The table says “Bugzilla denied access to this bug.” The
  snapshot cannot establish who had access earlier or why the bug left.
- `undetermined` means the current credential could not be verified, for example without a
  configured email. Check the account before drawing conclusions.
- `failed` names the operation and error category. A history failure withholds
  current details too, since access may have changed between reads. In REST and
  Hybrid, invalid UTF-8 anywhere in the history JSON, even in an unused alias,
  yields `operation: "history"` and `error: "data_integrity"`.
- `limited` marks each ID after the first 20. No lookup ran for it.

Detail errors leave the completed comparison intact (exit 0). Check each outcome.
The observations can happen at different times. A move or fix in history is evidence,
and the query may also have stopped matching for a reason history does not record.

---

## `bzr skills` -- Bundled Agent Skills

List or install the agent skills embedded in the running `bzr` binary. The command is
offline: it does not read Bugzilla configuration or contact a server. The embedded
payload matches the installed `bzr` release.

```bash
# Inspect bundled metadata without installing
bzr skills list
bzr --json skills list
bzr --output ndjson skills list

# Install for Codex in the global ~/.agents/skills layout
bzr skills install --agent codex --global

# Install both supported layouts beneath the current repository
bzr skills install --agent all --project .

# Preview the same install without writing
bzr skills install --agent all --project . --dry-run
```

`skills list` records contain `name`, `description`, `source_version`,
`source_commit`, `sha256` and `installations`, sorted by name. Without selectors,
`installations` is empty and listing resolves no home/project root or installed file.
The unscoped table keeps its five metadata columns. JSON wraps the record array
under `.data`; NDJSON emits one bare record per line. `bzr schema skills-list`
publishes the record schema. `source_commit` can be `unknown` when checkout metadata
was unavailable.

To inspect copies, supply `--agent <standard|bob|codex|claude|all>` and exactly one
of `--global` or `--project <PATH>`:

```bash
bzr skills list --agent all --project .
bzr --json skills list --agent codex --global
```

Each installation entry has `layout`, target `path` and `status`; the scoped table
adds those columns. Standard, Bob and Codex use `.agents/skills`; Claude uses
`.claude/skills`; `all` reports agents then claude. Managed copies whose payload
names and bytes match are `installed`; managed differences are `outdated`; absent
targets are `missing`; unverifiable ownership, links/reparse points or unsupported
entries are `foreign`. Source version/commit differences alone are not drift.
Listing continues past foreign entries and reports genuine filesystem errors.
Inspection normalizes ordinary Windows parent paths lexically. This
preserves drive/UNC roots and verbatim behavior, and leaves Unix traversal unchanged.
The selected home or project path may be a link or lie below one: inspection resolves it,
as `skills install` does, and still reports paths below the root as selected. Links/reparse
points below that root are never followed and are `foreign`. A root that cannot be resolved
is inspected as given: an absent folder is `missing`, but a dangling link, or an absent
folder below a link, is `foreign`.
Selected roots that cannot be represented as Unicode fail with input exit code 7.
Inspection writes nothing, takes no lock and makes no atomic snapshot promise:
concurrent changes can yield a mixed observation. It never reads Bugzilla configuration or credentials
or contacts a Bugzilla server. Listing never installs, repairs or removes skills.

The digest hashes each skill's embedded files sorted by full relative path, including
the skill directory. For each file, hash the unsigned 64-bit big-endian byte length
of its UTF-8 path, path bytes, unsigned 64-bit big-endian content length, then exact
content bytes. The result is lowercase SHA-256 hex; build provenance is not hashed.
Repository test directories, Python caches and `.pyc` files are excluded by the build.
Malformed embedded description metadata fails with the skill name and a rebuild remedy.

For `skills install`, exactly one scope is required. `--global` installs under the current
user's home;
`--project <PATH>` requires an existing directory and uses its canonical absolute
path. The command never guesses a repository root. Omitting both flags exits 7 with
copyable examples in table mode. JSON/NDJSON suppresses the examples preamble and
emits the input error envelope. Independent diagnostics remain on stderr (see
[Structured error body](#structured-error-body)), including the warning when both
`--json` and `--output` are supplied. Passing both scope flags is a clap usage error.

| Option | Required | Description |
|--------|----------|-------------|
| `--agent <AGENT>` | Yes | `standard`, `bob`, or `codex` installs `.agents/skills`; `claude` installs `.claude/skills`; `all` installs both, in that order. |
| `--global` | One scope | Install beneath the current user's home directory. Conflicts with `--project`. |
| `--project <PATH>` | One scope | Install beneath an existing project directory. Use `--project .` for the current directory. Conflicts with `--global`. |

Re-running the command replaces skill directories managed by `bzr` or by the
standalone installer. It refuses a same-named foreign directory or any symlinked
destination component; there is no force flag. Successful table output names each
skill and destination. JSON uses the normal envelope, while NDJSON emits one bare
compact result object.

`--dry-run` reports the planned action for each destination (`create`, `use` or
`refuse`) and skill (`create`, `replace` or `refuse`), with the reason for each
refusal. It runs the install's own checks offline and writes nothing: no directory,
lock or permission change. JSON and NDJSON follow `bzr schema skills-install-preview`:

```json
{"resource": "skills", "action": "dry-run", "agent": "codex", "scope": "project",
 "project": "/work/p", "refused": false,
 "destinations": [{"layout": "agents", "path": "/work/p/.agents/skills",
   "action": "use", "reason": null,
   "skills": [{"name": "bzr-reference", "action": "replace", "reason": null}],
   "unverified": [{"check": "write-access", "detail": "…"}]}]}
```

- One refusal stops the whole install, so `refused` is then true and no skill would be
  installed, also where other rows say `create` or `replace`. The report is still printed
  on stdout; the command then fails with the first of the install's errors that it can
  establish: exit 10, or 6 for an I/O error. An `unverified` lock can make the install
  stop earlier with a different error. Without a refusal it exits 0.
- `unverified` lists what only a write or a lock can show: `write-access`, `lock` (an
  install lock exists; it may be held, be stale or have an unusable PID file) and
  `staging-permissions`. Exit 0 does not promise that these succeed.
- `replace` discards local edits in a managed copy. `skills list --agent … --project …`
  shows edited copies as `outdated`.

Run one installer at a time per destination. A failed restore reports the locations of
recoverable files. On Windows the installed skill and its contents inherit destination
permissions after activation. A permission adjustment failure warns with the installed
path. A backup cleanup warning leaves the installed skill active.
A restored or retained original keeps its previous permissions, including on Windows.
Existing readers can retain access to the reported recovery path.
A skill directory owns only the storage on its own mount. Replacement refuses (exit 10)
when anything below the existing directory belongs to another mount, or when that cannot
be checked: a Linux mount point (bind mounts included), a directory on another device, or a
Windows directory junction, mount point or link. If the detached backup reaches another
mount after activation, the install succeeds with a warning that names the retained backup.
On Windows any directory reparse point counts, including cloud-sync placeholders such as
OneDrive folders, so keep managed skills outside cloud-synced folders.
On Linux, the installer verifies that its empty reservation is a directory owned by the
effective user, with no group or other access, before writing payloads. If that check
fails, it attempts to remove the empty reservation and reports any cleanup error.
Select a destination that supports private, user-owned directories.
On macOS, installation proceeds with one warning on stderr when the destination volume
ignores ownership, another principal has an inheritable grant permitting modification,
or the read-only permission check cannot run or parse its result. The warning says that
other principals can modify skills installed at that destination. Read-only grants do not
warn. These warnings leave successful installation output and exit status unchanged.

For a machine without `bzr`, the standalone installers in
[`agent-skills/`](../agent-skills/) fetch `main` by default. Set `BZR_SKILL_REF` to a
tag or commit for a pinned standalone payload. That path is intentionally independent
of the release-matched payload embedded in a `bzr` binary.

---

## `bzr completion` -- Shell Completion

Generate a shell completion script and print it to stdout. The script is
produced from bzr's live clap command tree, so it always matches the
installed binary's subcommands and flags. This command is local: it makes
no network calls and needs no configured server.

```
bzr completion <SHELL>
```

| Argument | Required | Description |
|----------|----------|-------------|
| `<SHELL>` | Yes | One of `bash`, `zsh`, `fish`, `powershell`, or `elvish`. |

An unrecognized shell name exits 2 with the list of accepted values.

### Install

| Shell | One-line install |
|-------|------------------|
| bash | `bzr completion bash > ~/.local/share/bash-completion/completions/bzr` |
| zsh | `bzr completion zsh > ~/.zfunc/_bzr` (ensure `~/.zfunc` is on `$fpath`, then restart the shell) |
| fish | `bzr completion fish > ~/.config/fish/completions/bzr.fish` |
| powershell | `bzr completion powershell >> $PROFILE` |

For bash, the target directory must exist and `bash-completion` must be
installed and sourced by your shell startup. For zsh, the file name must be
`_bzr` and live in a directory listed in `$fpath` before `compinit` runs.

---

## `bzr schema` -- Published JSON Schemas

Print a JSON Schema (draft 2020-12) describing a JSON contract used by `bzr`.
The schemas are checked into `schemas/` and embedded in the binary, so a
consumer can validate `bzr` output or selected `--from-json` input payloads
against a contract instead of branching over per-command shape differences.
This command is local: it makes no network calls and needs no configured server.

```
bzr schema [NAME]
bzr schema --commands
bzr schema --for <COMMAND>
```

| Argument | Required | Description |
|----------|----------|-------------|
| `[NAME]` | No | Schema to print. Omit to list the available schema names. |
| `--commands` | No | List every command with the schemas that apply to it. Conflicts with `[NAME]` and `--for`. |
| `--for <COMMAND>` | No | Show the schemas that apply to one command. Quote a command of more than one word. Conflicts with `[NAME]`. |

Run without a name to list the available schemas; pass one to print it:

```bash
bzr schema                      # list schema names
bzr schema bug                  # the bug object (bug view / list elements)
bzr schema bug-adjacency        # bounded bug request outcomes and adjacency
bzr schema bug-blockers         # open blockers, paths and unresolved branches
bzr schema bug-create-input     # `bug create --from-json` payload
bzr schema bug-update-input     # `bug update --from-json` payload
bzr schema bug-update-receipt-header # first line of an update receipt file
bzr schema bug-update-record    # each subsequent line
bzr schema error                # stderr error envelope under JSON-family output
bzr schema product-create-input # `product create --from-json` payload
bzr schema batch-result | jq .  # the batch `bug update` envelope
```

Listing honors `--output`: a name-per-line table at a TTY, a JSON array under
`--json`, one JSON string per line under `--output ndjson`. Printing a named schema
emits the schema document verbatim. An unknown name exits 7 with the list of
valid names.

### Schemas of a command

`--for` shows which schemas apply to one command, and `--commands` shows the same
record for every command:

```bash
bzr schema --for "bug update"               # one command
bzr --json schema --for "bug update" | jq -r '.data.dry_run[]'
bzr --output ndjson schema --commands       # one record per command
```

| Field | Contents |
|-------|----------|
| `command` | The command as typed after `bzr`, without arguments. |
| `input` | Schemas of the payload that `--from-json` accepts. |
| `output` | Schemas of the JSON result on stdout. |
| `dry_run` | Schemas of the JSON preview under `--dry-run`. Empty when the command has no preview. |
| `progress` | Schemas of the events that the command itself prints on stderr. |
| `note` | What the command prints that no schema describes, or `null`. |

- Each list holds every schema that the command can use in that role. The record
  does not say which flags select a schema.
- When a command prints an array, or NDJSON records, the schema describes one element.
- Two shared schemas are not listed: `envelope`, which wraps a `--json` result but not a
  completion script or a printed schema document, and `error`, which any command can print.
  A failure of any command also prints the `error` event of `progress-event` under
  `--progress ndjson`.
- Table output leaves out the empty lists.
- An unknown command exits 7. A group such as `bug` also exits 7, and the message
  names its commands.

`bzr schema command-schemas` prints the schema of a record.

### Available schemas

`bug`, `bug-adjacency`, `bug-blockers`, `comment`, `attachment`, `product`, `component`,
`classification`, `user`, `group`, `skills-list`, `field-name`, `field-value`, `field-alias`,
`whoami`, `config`, `template`, `template-list`, `query`, `query-list`, `bug-link`,
`duplicate-candidate`, `flag-request`,
`server-info` (read shapes); `command-schemas` (the schemas of one command);
`progress-event` (one JSON event on stderr); and the
mutation/result envelopes `action-result`, `batch-result`,
`batch-create-result`, `compound-create-result`, `compound-update-result`,
`bug-undo-result`, `multi-bug-view`, `bug-web-url`, `tag-result`, `bug-tag-result`,
`membership-result`, `count-result`, `download-result`, `upload-result`,
`attachment-download-batch-result`, `attachment-upload-batch-result`,
`auth-result`, `saved-result`, `config-import-result`, `skills-install-result`,
`skills-install-preview`,
`config-result`, `search-result`, `dry-run-result`, `batch-bug-dry-run-result`,
`external-bug-result`, `component-update-result`, `component-update-dry-run-result`,
`error` and the structured input contracts
`bug-create-input`, `bug-update-input`, `product-create-input`,
`product-update-input`, `component-create-input`, `component-update-input`,
`user-create-input`, `user-update-input`, `group-create-input`,
`group-update-input`, `attachment-update-input`.

For these commands, validate the `data` field of a `--json` response against the
schema for the operation and input shape.

| Command | Schema | Identifiers |
| --- | --- | --- |
| `bug external-bug` (all verbs) | `external-bug-result` | `bug_id`, `tracker_id`, `external_id` |
| Same commands with `--dry-run` | `dry-run-result` | One bug ID in `ids` |
| `bug tag` with `--dry-run` | `dry-run-result` | Bug ID in `ids` |
| `comment tag` with `--dry-run` | `dry-run-result` | Comment ID in `ids` |
| `comment add` with `--dry-run` | `dry-run-result` | `changes.bug_id`; empty `ids` |
| `attachment upload` with `--dry-run` | `dry-run-result` | `changes.bug_ids`; empty `ids` |
| `attachment update` with `--dry-run` | `dry-run-result` | Attachment ID in `ids` |
| `group add-user`, `group remove-user` with `--dry-run` | `dry-run-result` | `changes.user` and `changes.group`; empty `ids` |
| `component update` | `component-update-result` | `product` and `component` |
| `component update --dry-run` | `component-update-dry-run-result` | `product` and `component` |
| `skills install --dry-run` | `skills-install-preview` | `path` and `name` |
| `bug create --from-json` array with `--dry-run` | `batch-bug-dry-run-result` | Empty `ids` |
| `bug update --from-json` array with `--dry-run` | `batch-bug-dry-run-result` | Ordered `ids` |

The batch previews carry an array of objects in `changes`, even for a one-item array.
Object inputs keep the `dry-run-result` schema with a single `changes` object.

---

## Flag Syntax

Flags use the pattern `name[status](requestee)`:

| Syntax | Meaning |
|--------|---------|
| `review?(alice@example.com)` | Request review from alice |
| `review+` | Grant review (no specific user) |
| `review-` | Deny review |
| `reviewX` | Clear an existing review flag |
| `needinfo?(bob@example.com)` | Request needinfo from bob |
| `approval+` | Grant approval |

A requestee is only valid with `?`, and it cannot be empty or blank. Malformed
flags are input errors (exit 7). Even when the status or parentheses are
missing, bzr replaces requestee text with `[REDACTED]` and escapes terminal
controls in the displayed flag. Because a hyphen can also mean deny, an
error can shorten a hyphenated name such as `needs-info` to `needs-([REDACTED])`.
JSON and NDJSON errors use the same display
in `error.value` and identify the field as `flags`.

You can repeat `--flag` to set multiple flags on `bzr bug create`, `bzr bug clone`,
`bzr bug update`, `bzr attachment upload`, and `bzr attachment update`. You can also
repeat `--flag` to set defaults with `bzr template save` and `bzr template update`.

---

## JSON Output

### The `schema_version` envelope

Every pretty `--json` response is wrapped in a stable envelope. Search-backed bug
results and bug links additionally carry optional top-level `meta` as documented
under [Pagination and truncation](#pagination-and-truncation):

```json
{
  "schema_version": "4.0.27",
  "data": <the command's payload>
}
```

`data` holds what earlier versions emitted at the top level — a bug object, an
array of bugs, a mutation result, etc. Consumers read fields under `.data`:

```bash
bzr --json bug view 12345 | jq -r '.data.assigned_to'
bzr --json bug search "crash" | jq -r '.data[].id'
bzr --json schema | jq -r '.schema_version'   # the contract version itself
```

`--json` error output carries the version too, beside an `error` object:

```json
{
  "schema_version": "4.0.27",
  "error": {
    "type": "input",
    "message": "EDITOR must be valid UTF-8",
    "exit_code": 7,
    "transient": false,
    "retryable": false
  }
}
```

Two outputs are deliberately **not** enveloped:

- **`--output ndjson`** — streamed records (and the single-line error) stay bare,
  one compact value per line, with no `schema_version`. Read the contract version
  out of band via `bzr schema --json` (`.schema_version`) or `bzr --version`.
- **`bzr schema <name>`** — prints the raw JSON-Schema document verbatim. The bare
  `bzr schema` *list*, `--commands` and `--for` are enveloped.

### Mutation result discriminators

Schema 4.0.9 adds compatible discriminators to these existing result payloads:

| Command family | resource | action | Schema |
| --- | --- | --- | --- |
| auth login/logout | auth | logged-in / logged-out | auth-result |
| template save/update/delete | template | saved / updated / deleted | saved-result |
| query save/update/delete | query | saved / updated / deleted | saved-result |
| config import-bugzillarc | config | imported | config-import-result |
| bulk attachment download | attachment | downloaded | attachment-download-batch-result |
| skills install | skills | install | skills-install-result |

Template and query `save` emit `saved` for a new name and `updated` when replacing an existing name.

Existing names, counts, paths, destination lists and nested statuses remain present.
Authentication results contain only server (the configured alias), resource and action.
The bulk attachment wrapper remains one result record, including partial failures and
empty collections. Skills keeps its existing install action. These mutations emit a
versioned JSON payload or one bare NDJSON record, with the same field meanings.

Bug tags retain requested added/removed lists under bug-tag-result; comment tags retain
their resulting tags under tag-result. External-bug and component-update results keep
their existing schemas and values, including nullable component-preview changes.
Validate output using the schema matching its reported contract version; older closed
schemas do not accept newly added properties.

### Structured error body

When a command fails under `--json` / `--output ndjson`, the structured `error`
object is written to **stderr** (stdout carries success payloads, and the report of a
batch or `skills install --dry-run` that then fails; detect
failure via the exit code, then read `error` from stderr). Its schema is
published as `bzr schema error`. Ordinary machine output contains one error
document. On dispatch failures, explicit `--progress ndjson` retains its separate
progress error event before the error envelope, including missing skills-install
scope. Parsing and format resolution precede progress events. Independent
runtime warnings (such as invalid `BZR_TIMEOUT` or combining `--json` with
`--output`) and requested verbose logs remain on stderr; filter those
diagnostics/events when reading the error document.
Every current error emits five universal fields: `type`, `message`, `exit_code`,
`transient` and `retryable`. The schema requires the original three fields; the two
booleans remain optional so older records still validate under ADR 0014.
Other details depend on `type` — **branch on `type` first**, then read the keys
relevant to that type:

| Key | Type | Present for `type` | Meaning |
|-----|------|--------------------|---------|
| `type` | string | all | Error class (`usage` for CLI parsing; otherwise `BzrError::error_type()`). |
| `message` | string | all | Human-readable message (same text as the stderr prose in table mode). |
| `exit_code` | integer | all | Process exit code (matches the table below). |
| `transient` | boolean | all | Temporary transport evidence; independent of replay safety. |
| `retryable` | boolean | all | A transient failure with proved safe whole-command replay; false when uncertain. |
| `kind` | string | HTTP context | `timeout`, `connect`, or `request`, with timeout precedence. |
| `retry_after_secs` | integer | HTTP 429/503 | Supported numeric seconds; unsupported/missing values are omitted. |
| `api_code_status` | string | decoded XML-RPC missing/malformed code | `missing` or `malformed` disambiguates the compatibility -1 sentinel. |
| `field` | string | `input` | The offending field or CLI flag (e.g. `--deadline`, `--fields`, `product`), when known. |
| `value` | string | `input` | The rejected value, when known. |
| `bug_id` | integer | `collision` | The bug whose write was rejected. |
| `last_change_time` | string | `collision` | The bug's current `last_change_time`. Do not retry with it alone: read the bug again and decide again. |
| `if_match_token` | string | `collision` | The now-stale token the client sent. |
| `evidence` | object | `collision` | [Visible field history and new comments](#collision-evidence). |
| `resource` | string | `not_found` | The resource kind (e.g. `bug`). |
| `identifier` | string | `not_found` | The identifier that was not found. |
| `status` | integer | HTTP context, including `api` | Received status, including contextual refusals and known error statuses on oversized responses. |
| `api_code` | integer | `api` | Bugzilla fault code for API errors, including XML-RPC faults. REST errors without a code and XML-RPC fault structs without an integer faultCode use -1. The latter add `api_code_status` (`missing`/`malformed`); real numeric -1 omits that status. XML-RPC protocol errors omit this field. |
| `operation` | string | `response_too_large` | The operation whose response was refused. |
| `limit_bytes` | integer | `response_too_large` | The response-body byte limit that was exceeded. |
| `succeeded` / `failed` | integer | `batch_partial_failure` | Counts of elements that succeeded / failed. |
| `server` / `expected` / `actual` | string | `tls` | The server whose TLS trust changed and the expected vs. presented pin/issuer. |
| `capability` | string | `unsupported_server_capability` | The server capability (Bugzilla extension or XML-RPC service) the command required. |
| `capability_status` | string | `unsupported_server_capability` | `absent` when the server answered without the required capability; `undetermined` when the capability probe was inconclusive; consult `retryable` for whole-command safety. |

```bash
# Recover the field an agent must fix after a rejected mutation:
bzr --json bug update 123 --deadline bogus 2>err.json; jq -r '.error.field, .error.value' err.json
```

After a mid-air collision (exit 14), read the bug again:

```bash
(umask 077; bzr --json bug view 123 >bug-123.json) && cat bug-123.json
```

Decide again from that response. If the change is still right, guard the write with the same
response, not with the time from the error. The file can hold restricted bug data: never commit
it, and remove it after the write or if you decide not to write:

```bash
bzr --json bug update 123 --status RESOLVED --resolution FIXED \
  --expect-unchanged-since "$(jq -r '.data.last_change_time' bug-123.json)" && rm bug-123.json
```

For a **partial failure** (`type: "batch_partial_failure"`, exit 11) the stderr
`error` object carries only the `succeeded`/`failed` counts. Read the command's **stdout**
result body, printed before the error. For `bug undo`, inspect `.data.rows[]` in JSON
or `.rows[]` in NDJSON. Each row has a status and can include a `failure` object.
Other batch results report successful IDs and `failed[]` detail.
For bug create, clone and update, select the schema by command and input mode:
clone and single create use
`compound-create-result`, and single update uses `compound-update-result`. These
compound results carry a top-level `id` and `failed[]` entries with `step` / `error`.
Batch create uses `batch-create-result`, whose failures identify the input `index`;
batch update uses `batch-result`, whose failures identify the bug `id`. This includes
array input containing one element. Both carry `error` and a `step` for a compound sub-step.

The stdout `failed[]` entries for batch bug update, array-form `bug create --from-json`,
multi-target attachment upload and permissive multi-bug view carry paired optional
`error_type` and `exit_code` fields when the original typed error is available.
Unattempted upload targets omit both fields. Item classifications and step markers
describe partial results; they do not establish that retrying a write is safe.

A failed mutation-batch result accompanies exit 11 and the stderr summary described
above. Permissive view can emit per-bug failures with exit 0 and no stderr summary;
inspect its stdout `failed[]` even when the command succeeds.

Recovery guidance is separate from automatic retries. `error.transient` means the failure has
temporary evidence (timeout, connection failure, or HTTP 429/500–599). `error.retryable` is true
only when that failure occurred in a known-safe whole command. Discard any partial output before
replaying. Writes, browser/file/save actions, startup errors and unproved workflows are false.
Named profiles conservatively remain false because they may run credential helpers or persist
discovery. Eligible inline reads require an HTTP(S) `--server-url` without query/fragment or
`--server-tls-pin-now`; ordinary base subpaths are supported. The read set is bug view (without
`--web`), list, search (without `--save-as` or `--from-url`), my, requests, history, links
and adjacency;
comment list/search-tags;
attachment list/view; product/component list/view; user search; group view/list-users; field
aliases/list; classification list/view; server info/capabilities; and whoami. All `bug search
--from-url` and `query run` invocations stay non-retryable, including simple queries, because these
forms can carry opaque parameters with unknown server semantics.

HTTP `kind` is `timeout`, `connect`, or `request`, with timeout precedence. Ordinary HTTP refusals
use `request`; failed refusal-body reads preserve their kind. Optional `retry_after_secs` carries
original numeric seconds only for HTTP 429/503. Unsupported dates, absent or malformed values are
omitted. A decoded XML-RPC fault with missing/malformed code retains `api_code: -1` for compatibility
and adds `api_code_status: "missing"` or `"malformed"`; an actual numeric -1 omits that status.
Protocol parse failures remain distinct. Fixed TLS and response-size refusals are non-transient.

When upgrading bzr, rerun `bzr skills install` for your existing agent and scope before using the
dependency collector: the previously installed strict reader rejects new error fields. For example,
repeat `bzr skills install --agent codex --global` for an existing global Codex installation,
or repeat your original agent/project invocation. The updated
collector accepts older records. For Rust callers, existing `BzrError` constructors remain valid,
but direct matches may encounter `HttpResponse`, `XmlRpcFault` or `XmlRpcFallback`. Use
`underlying()`, `api_code()` and `http_status()` when inspecting classified causes; Hybrid failure
retains its original category and combines diagnostics while recovery details follow the final leg.

### JSON Output Stability

`schema_version` is a semver string identifying the `--json` contract (the
envelope plus the payload shapes inside `data`). It is bumped manually,
independent of the crate version, by these rules:

| Bump | Meaning |
|------|---------|
| **patch** (`x.y.Z`) | additive only — a new field in a payload or the envelope. Consumers that ignore unknown fields are unaffected. |
| **minor** (`x.Y.0`) | a field rename or restructure, shipped with a one-release deprecation alias (old and new field both present for one minor release). |
| **major** (`X.0.0`) | a breaking removal or retype with no alias. |

Agents should branch on `schema_version` and either adapt or warn. For pinned
line-oriented automation, prefer `--output ndjson` (its record shapes are the
`data` payloads and are unaffected by the envelope).

### Terminal-control escaping in table output

Table output goes straight to a terminal, so bzr escapes the characters a
server-supplied value could use to manipulate what you see. Two sets are
escaped, rendered as `\u{…}`:

- **C0/C1 control characters** (Unicode `Cc`), including ESC — an unescaped ESC
  lets a hostile or compromised Bugzilla clear the screen, move the cursor, or
  forge table rows.
- **The Trojan-Source bidirectional controls** (`U+202A`–`U+202E`,
  `U+2066`–`U+2069`, `U+200E`, `U+200F`, `U+061C`), which reorder rendered text
  invisibly. This is the same set rustc's `text_direction_codepoint_in_literal`
  lint covers for CVE-2021-42574.

Consequences worth knowing:

- A tab inside a comment body renders as `\t`. Comment bodies frequently carry
  pasted logs, and a raw tab breaks a table frame.
- Other invisible format characters are **not** escaped: `U+200C`/`U+200D`
  (ZWNJ, ZWJ) are load-bearing for Persian and Hindi orthography and for emoji
  sequences, and `U+200B`/`U+FEFF` are invisible but do not reorder.
- A script matching on a value that contains one of these characters sees the
  escaped spelling. Match against `--json` output instead.
- The same escaping applies to every message bzr composes from server text and
  prints outside a table: the per-item error in a batch failure (`Failed to
  update bug #…: …`, `Failed to create bug (item …): …`, `Failed to upload to
  bug #…: …`), the `warning: …` lines a partly-applied command prints when a
  sub-step fails, the tag listings from `comment tag` and `comment search-tags`,
  the destination in `attachment download`, and the `error: …` line printed at
  process exit.
- The `error: …` line is escaped **per line**, so bzr's own multi-line hints —
  the TLS trust hint, for instance — keep their layout. A server message that
  contains a newline therefore prints as an extra line; everything else on it is
  still escaped.

`--json` and `--output ndjson` success and structured-error output escape the
same twelve bidi controls using standard JSON spellings such as `\u202e` (without
braces). Decoding restores the original keys and values; envelopes, record shapes,
and `schema_version` are unchanged. Other Unicode, including non-bidi `Cf`, stays
unchanged. A consumer displaying decoded strings (for example, `jq -r`) must apply
its own presentation escaping: the protection applies to bzr's raw JSON text.

### Auto-detection

When stdout is not a TTY (i.e. piped to another program or redirected to a file), bzr automatically outputs JSON. At a TTY, it defaults to table format. Override with `--json`, `--output`, or the `BZR_OUTPUT` env var.

Agent note: rely on explicit `--json` rather than TTY auto-detection when writing skills or scripts. It makes the command behavior stable across terminals, CI, and agent runners.

### List and view commands

All list and view commands support JSON output for scripting and piping to tools like `jq`:

```bash
# Get bug IDs matching a search
bzr --json bug search "memory leak" | jq '.data[].id'

# Extract assignee from a bug
bzr --json bug view 12345 | jq -r '.data.assigned_to'

# List attachment filenames
bzr --json attachment list 12345 | jq -r '.data[].file_name'

# Get product component names
bzr --json product view Fedora | jq -r '.data.components[].name'

# List allowed status transitions from NEW
bzr --json field list status | jq '.data[] | select(.name == "NEW") | .can_change_to'

# Get only specific fields from a bug
bzr --json bug view 12345 --fields id,summary,status | jq .data

# Check authenticated user
bzr --json whoami | jq -r '.data.name'

# List server extensions
bzr --json server info | jq -r '.data.extensions | keys[]'

# View config as JSON
bzr --json config show | jq .data
```

### Mutation responses

Create, update, and delete commands return structured JSON with `--json`. The
payloads below are the `data` value; under `--json` they are nested inside the
`{"schema_version":...,"data":...}` envelope, while `--output ndjson` emits them
bare exactly as shown:

```json
{"id":123,"resource":"bug","action":"created"}
{"id":456,"bug_id":123,"resource":"comment","action":"created"}
{"id":789,"resource":"attachment","action":"updated"}
{"user":"alice","group":"qa","resource":"group_membership","action":"added"}
{"id":67890,"file":"/tmp/patch.diff","size":4096,"resource":"attachment","action":"downloaded"}
```

Template mutations use `name` instead of `id`:

```json
{"name":"security-bug","action":"saved","resource":"template"}
{"name":"security-bug","action":"deleted","resource":"template"}
```

Server config mutations key on `name` and carry `config_file`; `rename-server` also includes `previous_name`:

```json
{"name":"staging","config_file":"~/.config/bzr/config.toml","resource":"server","action":"removed"}
{"name":"new-name","previous_name":"old-name","config_file":"~/.config/bzr/config.toml","resource":"server","action":"renamed"}
```

All mutation responses include `resource` and `action` fields. Most include `id` for the created/updated resource. Note: `comment tag` responses use `comment_id`, not `id`. Membership responses (`group_membership`) have no `id` field. Template responses use `name` instead of `id`. Server config responses (`remove-server`/`rename-server`) key on `name` (and `previous_name` for renames) with no `id`.

Dependency-analysis users upgrading the binary should rerun `bzr skills install`
with their existing agent and scope options to refresh previously installed
collector scripts. Older extracted copies reject the new search metadata.

### NDJSON output

`--output ndjson` (or `BZR_OUTPUT=ndjson`) emits newline-delimited JSON: each
element of a list/array result is printed as one compact value on its own line,
and single objects print as one compact line. This is the streaming shape for
agents and `jq -c`, and avoids buffering a whole pretty-printed array:

```bash
# One bug object per line
bzr --output ndjson bug search "memory leak" | jq -c '{id, summary}'

# Stream a large result set line-by-line
bzr --output ndjson bug list --product Fedora --limit 500 | while read -r line; do
  echo "$line" | jq -r '.id'
done
```

An empty list emits no stdout lines. A truncated search or links result emits
one automatic structured `truncated` event on stderr (see
[Pagination and truncation](#pagination-and-truncation)); stdout remains bare records.

`template list`, `query list`, `comment search-tags`, and `bug view` with several IDs (without
`--web`) currently print their items inside one object on one line. So do `bug adjacency` and `bug blockers`,
which keep that shape.

**Next major release (scheduled):**
[ADR 0259](adr/0259-next-major-ndjson-records-and-action-names.md) records the decision to
print one line per item for these four commands under `--output ndjson`, and to change the
`skills install` action from `install` to `installed`. These changes are not implemented yet.
The ADR shows the current and planned output and how to adapt a script.

### Published schemas

`bzr schema` prints checked-in JSON Schemas (draft 2020-12) describing the
`--json` shape of each command family, so an agent can validate output
against a contract instead of branching per command. `bzr schema --for "<command>"`
names the schemas of a command. See
[`bzr schema`](#bzr-schema----published-json-schemas).

### Error output

When `--json` is active, errors are emitted as JSON on stderr:

```json
{"error":{"type":"api","message":"Bugzilla API error: Invalid Bug ID (code 101)","exit_code":4}}
```

Library `dispatch` returns `Result<(), bzr::error::DispatchError>`. The error owns an
already-redacted display message, exit code, type, and structured details. Dispatch releases
its redaction context before returning, including when the caller discards the error. Callers
migrating from `BzrError` should use these metadata methods; the manual
`clear_error_redaction_context` hook and raw-error/source traversal are removed. Calls remain
sequential on the current thread; direct-client `BzrError` handling keeps its existing limits.

The error envelope schema is published as `bzr schema error`.

---

## Configuration File Format

`~/.config/bzr/config.toml`:

```toml
default_server = "redhat"

[servers.redhat]
url = "https://bugzilla.redhat.com"
api_key_env = "REDHAT_BZ_API_KEY"
email = "you@redhat.com"

[servers.mozilla]
url = "https://bugzilla.mozilla.org"
api_key_env = "MOZILLA_BZ_API_KEY"

[servers.older]
url = "https://bugzilla.example.com"
api_key = "old-server-key"
email = "you@example.com"
# Optional operator override. Omit to use the transport detected from this endpoint.
# api_mode = "hybrid"

[servers.older.discovery]
url = "https://bugzilla.example.com"
generation = 1
auth_method = "query_param"
auth_method_source = "differential-probe"
api_mode = "hybrid"
server_version = "5.0.4"

# Self-hosted with a private CA — pin the CA file so a compromised public
# CA cannot mint a cert for this hostname. tls_insecure is mutually
# exclusive with tls_ca_cert and tls_pin_sha256.
[servers.internal]
url = "https://bugzilla.internal"
api_key_env = "INTERNAL_BZ_API_KEY"
tls_ca_cert = "/etc/pki/internal-ca.pem"

# TOFU pin: leaf certificate fingerprint captured by `--tls-pin-now`.
# `tls_pin_issuer` is display-only. `tls_pin_issuer_der` is the DER-backed
# issuer guard generated by `--tls-pin-now`; without it, a pin mismatch cannot
# be classified as IssuerChanged. Re-pin with `--tls-pin-now` or remove with
# `--tls-pin-clear`.
[servers.pinned]
url = "https://bugzilla.example.com"
api_key_env = "PINNED_BZ_API_KEY"
tls_pin_sha256 = "sha256//AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="
tls_pin_issuer = "/CN=example-internal-ca"
tls_pin_issuer_der = "MB4xHDAaBgNVBAMME2V4YW1wbGUtaW50ZXJuYWwtY2E="

# Disable TLS verification entirely (last resort; prefer tls_ca_cert).
[servers.scratch]
url = "https://bugzilla.lab"
api_key_env = "LAB_BZ_API_KEY"
tls_insecure = true

[templates.security-bug]
product = "Security"
component = "Triage"
priority = "P1"
severity = "critical"
```

bzr uses discovery only while its URL matches the profile URL and its generation is supported.
The next operation that writes config converts older flat discovery entries. Reads and skipped
writes leave the file bytes intact. A mode saved by itself or a legacy mode that differs from what
the older version detector would choose stays as an override. A matching flat mode and version is
ambiguous, so bzr probes again. To keep an intentionally selected matching mode, remove the flat
`server_version` before the first rewrite. `--api` selects a mode for one invocation.

Auth chosen with `config set-server --auth-method` stays in the profile with source `pinned`.
The prior legacy method is kept only until a confirmed probe can report a change. If you run an
older bzr that may write this file, use a separate copy and keep the canonical config for the
newer client. Older versions can overwrite an explicit mode during discovery.

---

## Authentication

For REST connections to `bugzilla.redhat.com`, bzr sends configured API keys as
`Authorization: Bearer <key>`, matching Red Hat Bugzilla's documented API-key
transport. Other hosts retain their configured or detected API-key header/query
method; XML-RPC continues to place API keys in its request body.

`bzr` uses a Bugzilla API key when a command needs an identity or write access.
Public Bugzilla servers can omit credentials for read-only commands. Writes and
identity-derived reads such as `whoami` and `bug my` fail fast until you configure
a credential source. Prefer `--api-key-env` to resolve the secret at runtime and
keep it out of `~/.config/bzr/config.toml`. On Unix, `bzr` warns if the config
directory or file permissions are broader than owner-only access. `--quiet` hides
this warning. On first use of an API key, bzr checks for header authentication
(`X-BUGZILLA-API-KEY`) or query authentication (`Bugzilla_api_key`) and caches a
confirmed choice.

For username/password login, configure a named server with no API-key source and run
`bzr --server <NAME> auth login --email <EMAIL>`. Select one of `--password`,
`--password-env <ENV>`, or `--password-stdin`. Prefer environment or explicit stdin
for automation to keep passwords out of argv. Selected environment input must be
set, nonempty UTF-8; explicit stdin is unmasked, reads to EOF, and removes one final
LF or CRLF. Without a selected source, hidden prompting requires a terminal and
interaction enabled; otherwise exit 7 names the source flags. `--no-input` permits
explicit stdin but prohibits ambient input. Missing, empty or invalid environment
and stdin sources fail without falling back to a prompt or printing the secret.
Literal `--password` values are sent to Bugzilla as provided. The command
stores the server-issued token in the protected config file; `--restrict-login` asks
Bugzilla to restrict the session. Login checks the named profile again under the config lock
before saving its token and email. If the profile was removed or its URL changed during login,
the command returns a config error and leaves the replacement config untouched; retry login
after checking the profile. Trailing slashes alone do not change endpoint identity.
`bzr --server <NAME> auth logout` invalidates the
remote token before removing the local copy. Auth login is a network command and cannot
use `--server-url`, because an inline server has no safe persistent token location.

Detection probes endpoints in order:

1. `rest/whoami` (Bugzilla 5.3+/BMO-derived) — tries header auth, then query param
2. `rest/valid_login` (Bugzilla 5.0/5.2, requires an email hint) — tries header auth, then query param
3. If step 2 detects query param, compares `rest/user` replies with header auth, without credentials and with the query param — if the server honors the header, prefers header auth (avoids leaking API keys in URLs)

If a header sign-in probe returns HTTP 429, a 5xx status or a malformed success
response and bzr settles on query sign-in, that choice lasts for this run only.
The key can appear in request URLs during this run. A fresh profile checks sign-in
again next time, even if the version and API mode were saved. A confirmed header
choice or a query choice after a normal header refusal can still be saved.

If no probe succeeds, the command fails and saves no sign-in method. The first line that applies
gives the error:

| Probe replies | Exit | Type |
|---------------|------|------|
| One of them is HTTP 429 or 5xx: the server failed, and your key may be fine. The error has the HTTP `status`. If another probe did not confirm the key, the message says so. | 5 | `http` |
| One of them refuses the key: check the API key and email | 9 | `auth` |
| `rest/valid_login` returns 404: check the server URL | 5 | `http` |
| Anything else, for example no email for `rest/valid_login` | 9 | `auth` |

A transport error, such as a timeout, does not fail detection unless a probe before it got HTTP
429 or 5xx: bzr tries the command with header auth. A certificate error always fails detection,
and a server that closes the connection during the TLS handshake can fail it too. A reply over
the 64 MiB response limit ends detection with exit 16. bzr does not retry detection.

For Bugzilla 5.0/5.2, configure a named server with `bzr config set-server
<NAME> ... --email <EMAIL>`, or pass `--server-email <EMAIL>` beside an inline
`--server-url`; auth detection uses `/rest/valid_login`, which requires it.

If auto-detection picks the wrong method (e.g. on servers with custom extensions), override it with `--auth-method`:

```bash
bzr config set-server myserver --url https://bugzilla.example.com --api-key-env BZR_API_KEY --auth-method header
```

The new detection rule leaves existing confirmed choices intact. A method with a missing or unknown
source marker is checked again on credentialed use. When detection confirms a different method,
bzr warns and explains how to pin the previous choice. Temporary choices do not trigger this
warning. A value you set with `--auth-method` is a deliberate pin and skips sign-in detection.
An old pin from before bzr recorded its source looks unstamped. Re-run the full `set-server`
command with `--auth-method` to restore it.

For REST requests, a pinned auth method stays in use after a refusal. With
automatically selected query-parameter auth, a known read may try header auth once
per REST request when the server returns an eligible authentication refusal.
Header auth stays in the header. Writes, login, and logout keep the configured
method. If a legacy server requires query authentication, pin it with
`--auth-method query_param` on the `set-server` line above. `set-server` replaces
the whole entry, so re-supply every credential and TLS option the profile uses.

To generate an API key:

1. Log in to your Bugzilla instance
2. Go to **Preferences > API Keys**
3. Generate a new key
4. Add it with `bzr config set-server --api-key-env <ENV_VAR>` (preferred) or `--api-key <KEY>` (legacy)

Servers may also contain a persisted `token = "..."`. A token is mutually
exclusive with every API-key source and is sent only to REST endpoints as
`Bugzilla_token`; it does not support XML-RPC or hybrid overrides. Do not add a
token by hand unless you can protect the configuration file like any other
inline credential.

---

## API Transport

`bzr` supports three preferred API transport modes: `rest`, `hybrid`, and `xmlrpc`. On first use, it auto-detects the server version and selects the best mode:

| Server Version | Mode | Notes |
|----------------|------|-------|
| < 5.0 | `xmlrpc` | REST API not available |
| 5.0.x | `hybrid` | REST exists but may return empty results for some queries; falls back to XML-RPC |
| >= 5.1 | `rest` | REST API is mature |

The detected mode is cached in the config file alongside the server version. If version detection fails due to a transient error, the mode is not cached and will be re-detected on the next invocation.

Override per-invocation with `--api` (does not modify the cached config value):

```bash
bzr --api xmlrpc bug list --product MyProduct
bzr --api hybrid bug search "crash"
bzr --api rest bug view 12345
```

`--api` is a transport preference, not an exclusivity guarantee. Some resource
methods use transport-specific exceptions when one Bugzilla API cannot provide
equivalent behavior. For example, selected reads may fall back across transports
to avoid known Bugzilla REST gaps, while mutations that only have implemented
REST support continue to use REST.

In `hybrid` mode, `bzr` chooses the transport per operation. Bug search/list is
REST-first and retries via XML-RPC only when REST returns empty results for a
query with active filters (product, status, etc.). Direct bug lookups (`bug
view`) are REST-first and fall back to XML-RPC on server errors but not on
authentication failures. Comments and attachments are XML-RPC-first in Hybrid
mode because XML-RPC carries the API key in the request body, so it is
unaffected by a REST endpoint that ignores the configured auth method. A REST
reply filtered that way is a normal `200` and cannot be told apart from a bug
that genuinely has no private comments or attachments. See ADR-0059.
