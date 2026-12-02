# Command-backed API keys for named Bugzilla servers

## Scope and success

Implement #950 and [ADR 0085](../../adr/0085-command-backed-api-key.md) at the existing
named-server credential boundary. Rust 1.89.0, current-thread Tokio, Linux x86_64,
aarch64, powerpc64le and s390x, macOS aarch64, Windows x86_64 and aarch64.

- Persist optional `api_key_command = ["op", "read", "op://Private/Bugzilla/credential"]`.
  The set-server flag accepts one JSON array argument, so provider flags and empty
  arguments retain their boundaries. Require a nonblank program, forbid NUL bytes,
  and include the command in the mutually exclusive inline, env, keyring and token sources.
  A bare program or absolute executable path is valid. Relative paths containing separators
  are ambiguous across working directories. Windows accepts a native .exe and adds
  .exe for bare names. Resolve bare names only in absolute PATH directories on Windows,
  avoiding implicit batch or working-directory execution.
- The store identifies the standard file by the existing absolute XDG_CONFIG_HOME or
  platform config directory, independent of --config and BZR_CONFIG. Only for a selected
  command source, compare opened filesystem identities for aliases (Unix device/inode or
  Windows volume serial and full 128-bit file ID). Deny unprovable aliases. Read from the standard path on a match and use it for detection
  persistence and subsequent capability, field-catalogue and saved-query writes. A symlink continues to
  resolve to the standard path after an atomic rewrite. A hard link then names the previous file. Reselect the requested/default server from this trusted snapshot.
  Legacy noncommand sources still use the normal config path. Missing default files remain
  valid for passive or alternate legacy config.
- Only the selected named server’s credential resolution may launch. Inherit stdin and
  stderr and pipe stdout. Spawn directly with independent argv elements. Allow 30 seconds
  for stdout EOF and child exit together. Accept at most 16,384 raw bytes, including a
  trailing LF or CRLF. Remove one line ending, preserve other bytes, require nonempty
  UTF-8 with no embedded controls. More than the cap, bad output, timeout, spawn/read/wait
  failures and unsuccessful status give config error/exit 3. Identify server and program,
  report known exit status, and give an action. Child stdout and argument values stay out
  of errors. The helper owns anything it writes to inherited stderr.
- On timeout, excess data or read failure, close stdout, terminate and reap the direct
  child. Guard the direct std child on cancellation. Use nonblocking reads on Unix and
  PeekNamedPipe followed by reads of at most the available bytes on Windows. Poll under
  a monotonic deadline with an async timer when no progress is possible. A descendant keeping
  stdout open cannot prolong the deadline. Helper-owned daemons are outside direct-child
  ownership. Consume the resolved value through existing API-key redaction before HTTP.
- The invocation caches at most one attempted command result, scoped to the selected server,
  URL and argv. A changed selection fails closed. Context clones share the attempt. An
  independent invocation obtains a fresh value. The cache cannot print its secret in Debug.
- Show source kind command and a JSON-escaped argv in the existing display fields.
  Set-server, show, validation, unselected servers, auth login rejection and explicit credential
  replacement do not run the program. Set-keyring and import of a replacement inline key
  clear the command field. Migrate-to-keyring rejects the dynamic source before helper or
  keychain access. Updating a server with set-server retains its existing replacement semantics.
- README, CLI reference and setup guidance cover source selection, with rotation, trust, visible argv, deadlines and examples in the CLI reference.
  Validate using component tests and a real Bugzilla whoami with a local synthetic helper.

## Failure model

- **Actors and deployments.** An operator, automation or CI calls bzr on its supported hosts.
  Password managers may need interaction, fail, or hand output handles to a descendant.
- **Invariants and assets.** Local account authority, the selected Bugzilla key, the
  destination and TLS policy, child lifetime and the CLI’s bounded resource use.
- **Accepted failure classes.** Operators must control the standard config directory,
  helper, search path and environment. The helper may log on inherited stderr or spawn
  its own background processes. OS failure to create/terminate a process surfaces as an
  operation error. Existing platform prompt behavior belongs to the chosen helper.
- **Covered elsewhere.** Existing auth registration, escaping and HTTP transport own
  downstream redaction. Password-manager providers own key retrieval and interactive prompts.

## Threat model

- **Added boundaries.** Standard configuration supplies local executable selection and argv.
  Helper stdout supplies untrusted bytes under a byte cap and deadline. An alternate
  config or a server response cannot provide executable authority.
- **Widened boundaries.** Existing API-key redaction and authentication receive a value
  from another source. Config inspection displays argv by design.
- **Actors.** Treat alternate files, remote response data, and buggy helper output as
  untrusted. The operator controls the standard config and the helper installation.
- **Mitigations and residuals.** Load settings from the trusted path before connecting.
  Shell interpretation is outside the product. Accept one bounded key, reject malformed
  output, keep stdout out of errors, and isolate process state by invocation. A compromised
  operator account or trusted helper already has local execution authority.
