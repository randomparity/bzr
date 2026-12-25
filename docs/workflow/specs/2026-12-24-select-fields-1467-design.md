# Field selection on whoami, server and field alias reads (#1467)

Governing decision: [ADR 0010](../../adr/0010-uniform-fields-projection.md) (selection by top-level
JSON key, strict validation, no effect on tables). It settles every contract below, so there is no
new ADR. The pattern is the one of
[#1466](2026-12-24-select-fields-1466-design.md).

## Interface

```text
bzr whoami               [--fields <F>] [--exclude-fields <F>]
bzr server info          [--fields <F>] [--exclude-fields <F>]
bzr server capabilities  [--fields <F>] [--exclude-fields <F>]
bzr field aliases        [--fields <F>] [--exclude-fields <F>]
```

| Command | Field names |
|---|---|
| `whoami` | `id`, `name`, `real_name`, `login`, `server_name`, `auth_mode` |
| `server info` | `version`, `extensions` |
| `server capabilities` | `version`, `api_modes`, `auth_modes`, `max_attachment_size`, `status_transitions`, `flag_types`, `custom_fields`, `supports_comments`, `supports_attachments`, `supports_history`, `supports_flag_requests` |
| `field aliases` | `alias`, `api_name` |

- An unknown name or an empty selection exits 7 before any request, and before the credential check
  of `whoami`. Table output prints the existing warning once and is otherwise unchanged.
- Without the flags, output is unchanged byte for byte. The projected writer serializes through
  `serde_json::Value`, which keeps the declared key order (`preserve_order`).
- `extensions`, `status_transitions` and `custom_fields` are kept or dropped whole. The help of both
  server commands says that names inside them cannot be selected.
- Selection does not change what a command fetches.

## Components

- `src/cli/`: the shared `ProjectionArgs` on the four variants, which become struct variants, and
  help text. The exit-code lists in the help of `whoami` and the `server` commands gain 7. Patterns
  in `src/lib.rs` and `src/error/recovery.rs` follow.
- Key lists, each beside its serialized type, with a test against the serialized keys:
  `WHOAMI_FIELDS` in `src/types/user.rs` (the identity is flattened, so the test serializes
  `WhoamiOutput`), `SERVER_CAPABILITIES_FIELDS` in `src/types/capabilities.rs`,
  `SERVER_INFO_FIELDS` in `src/output/resources/server.rs` and `FIELD_ALIAS_FIELDS` in
  `src/output/resources/field.rs`.
- `src/commands/`: the handlers resolve the selection, then connect. `server` still connects in one
  place; `field aliases` does not connect.
- `src/output/`: the four writers take the projection and use `write_formatted_projected`.
- Documentation: CLI reference, help, the `bzr-reference` skill. No schema change.

## Failure model

1. **Actors and deployments** — an operator, script or agent running `bzr` against the supported
   Bugzilla servers, with or without credentials.
2. **Invariants at stake** — default output; no value printed that the default output leaves out.
3. **Accepted failure classes**
   - Unknown names are not rejected in table output: the flags have no effect there (ADR 0010).
   - `server capabilities` makes the same requests whatever is selected. Output is right; the cost
     is the one of today.
   - `--exclude-fields` can reorder the remaining keys, as on the sibling verbs.
4. **Covered elsewhere** — nested selection and table columns: ADR 0010; `bug adjacency`: ADR 0024;
   `comment search-tags`: #1382; config, template and query reads: #1468.

### Threat model

No boundary is added or widened. The flag values come from the local caller and are compared with
fixed lists. Selection only removes keys from the value that the command would print, so it cannot
add one.

## Testing

Unit and wiremock tests cover, for the four commands: JSON, NDJSON, the table warning, an unknown
field and an empty selection without any request, and exact default bytes. Functional phases 02 and
05 repeat the main cases live, with credentialless runs of `server info`, `server capabilities` and
`field aliases`. `whoami` needs a credential; its credentialless case is a rejected selection.
