# 0085. Execute named-server credential helpers from the standard configuration

## Status

Accepted for issue #950 on 2026-12-01.

## Context

Operators keep rotating Bugzilla keys in external password managers. An argv stored
in configuration crosses a new boundary from passive data to local program execution.

## Decision

Store the helper as an argv array. Connect using the selected named server and run
its helper only when the effective configuration is the standard bzr file or an alias
of that file. Read the actual standard path after verifying an alias. This binds the
program, server URL and TLS settings to one trusted configuration snapshot. Use the
standard path for subsequent connection metadata and saved-query writes.

Poll the child and a bounded nonblocking stdout pipe under one deadline on the existing
Tokio runtime. Reading only available bytes on Windows avoids a blocking worker at shutdown.
Keep the result within the invocation. The ordinary API-key registration and
transport paths consume it. Local config inspection and credential replacement
consume only the source description. Refuse migration of dynamic command credentials
to the keyring so a migration cannot persist a stale copy.

## Consequences

The standard configuration, helper, its arguments, process environment and PATH
are operator-controlled executable inputs. Keep secrets out of arguments because
config show displays them. A different config selected by --config or BZR_CONFIG can
be inspected but cannot supply an executable credential source. An operator who
owns a wrapper script also owns the background services it starts. Atomic config writes
replace the standard file. A symlink follows the replacement while a hard-link alias
continues to point at the previous file and loses execution authority.

## Considered & rejected

- Keep the manual wrapper. judgment: every caller would need external setup for a named server.
- Trust alternate config files. judgment: choosing a data file is insufficient authority to run code.
- Add a separate allowlist. judgment: the approved standard-file boundary needs no extra state.
- Add a shell-string or vendor-specific backend. judgment: a direct argv suits the requested providers.
