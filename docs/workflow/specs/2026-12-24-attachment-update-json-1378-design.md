# JSON input for attachment update (#1378)

Decision record: [ADR 0257](../../adr/0257-attachment-update-json-input.md) (target, keys,
overrides, empty update).

## Behavior

`bzr attachment update [<ATTACHMENT_ID>] --from-json <PATH|->` reads one JSON object from a file,
or from stdin with `-`, merges the command-line options over it, and then previews or sends the
update. Output, requests and flag-only use stay as they are, except that the message for an update
without changes also names `--from-json`.

```json
{"id": 9876, "summary": "Patch v2", "is_obsolete": false, "flags": ["review?(qa@example.com)"]}
```

| JSON key | Type | Option that replaces it |
|---|---|---|
| `id` | non-negative integer or null | none; an ID in both places is an error |
| `summary`, `file_name`, `content_type` | string or null | `--summary`, `--file-name`, `--content-type` |
| `is_obsolete`, `is_patch`, `is_private` | boolean or null | the `--x` / `--no-x` pair |
| `flags` | list of strings, not null | `--flag` (the whole list) |

### Validation

These checks run before the configuration is read, with and without `--dry-run`.

| Input | Result |
|---|---|
| File that cannot be read; invalid JSON; array or scalar; unknown key; wrong type | exit 7 |
| ID in both places; ID in neither place with `--from-json` | exit 7 |
| Bad flag syntax in the effective flag list | exit 7, requestee redacted |
| No change after merging | exit 7 |
| No ID and no `--from-json` | exit 2 (usage error, unchanged) |

Stdin that is not UTF-8 exits 6, as for the other `--from-json` commands.

## Components

- `src/cli/attachment.rs`: `UpdateArgs` gains `from_json`; `id` becomes optional and is required
  unless `--from-json` is present.
- `src/commands/runtime/input/from_json.rs`: `resolve_string_target` becomes the generic
  `resolve_target`, so the numeric ID and the three string callers (`group`, `product`, `user`)
  share one conflict rule. Their messages and behavior do not change.
- `src/commands/attachment/update.rs`: a private `JsonUpdateAttachment` (unknown keys denied);
  `build_update_params` merges it with the options. The empty-update check moves here from
  `validate_action`, because it must see the merged values; `update_has_changes` is deleted.
- `schemas/attachment-update-input.json`, registered in `src/commands/schema.rs`;
  `SCHEMA_VERSION` 4.0.14 wherever 4.0.13 is pinned. The dependency-analysis skill's own 4.0.12
  stays: it compares only the major version.
- CLI guide, help text, and the `bzr-reference` and `bzr-dry-run-confirm` skills.

## Failure model

1. **Actors and deployments** — an operator, script or agent running `bzr` on Linux, macOS or
   Windows against a configured or inline server; previews also run without one.
2. **Invariants at stake** — the update reaches the attachment that was named once; an omitted
   value is not sent and `false` is; private is not turned public by an omitted key; invalid
   input sends nothing; a flag-syntax error redacts the requestee.
3. **Accepted failure classes**
   - Empty strings are sent as given, as with the options.
   - A duplicate JSON key keeps its last value, and a type error can quote the wrong value; both
     come from the shared reader and apply to its other commands. So `flags` given as one string
     instead of a list is quoted in the error, requestee included.
   - A bad JSON flag that `--flag` replaces is not reported, as in `bug update`.
   - The whole input is read into memory, without a limit, as in the other commands.
   - The server may still refuse the update; the exit code is the existing one.
4. **Covered elsewhere** — field selection: #1376; arrays, several IDs, file content and upload
   JSON: operator; the preview's shape: ADR 0261.

### Threat model

- **Boundary** — widened: local JSON, possibly written by another tool, can now choose the
  attachment and its new metadata. No boundary is added; server and credentials do not come from
  the JSON.
- **Actors** — the local operator is trusted; the author of the JSON may not be.
- **Controls** — one object, typed values and known keys only; one source for the target; the ID
  is a number in the request path; table output escapes control characters.
- **Out of scope** — a payload that is valid but unwanted: `--dry-run` shows it first.

## Success

1. A file and stdin each update the attachment on a live server, including metadata, a flag, and
   `is_private` in both directions.
2. For each row of the key table, a test shows the JSON value in the request body, and the
   option replacing it. Omitted keys, and null ones other than `flags`, are absent from the body;
   `false` is present.
3. Each row of the validation table gives its exit code and sends no request.
4. A preview of JSON input matches the request body, with an unreachable server and no credential.
5. `bzr schema` lists `attachment-update-input`; its keys equal the parser's, and its examples
   pass both the schema and the parser.
6. The three other callers of the target helper keep their tests unchanged.
