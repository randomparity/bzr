# Complete masking in `config show`

## Problem

The config display view can include characters from an inline API key or token. Table,
JSON, and NDJSON consume this same view, which is used by the local `config show` command.
See [#1075](https://github.com/randomparity/bzr/issues/1075).

## Design

`ServerDisplayInfo::from_config` projects both inline credential variants to the existing
`***` marker before the view reaches a renderer. It keeps the `inline` and `token` source
labels, the structured `api_key` field, and the existing labels in table output. Other
credential sources and the `none` representation continue through their existing arms.
Remove the private formatter helper whose only callers are these two projection arms.

The existing projection gives all three renderers the same safe value. Masking at each
renderer would instead duplicate the handling of inline credentials. Config loading and
validation, stored values, and their use in authentication remain under their current owners.

## Failure model

- Actors and deployments — local CLI operators and automation reading terminal or structured output.
- Invariants and assets — inline credentials in credential fields stay private and source
  labels keep their meaning across Table, JSON, and NDJSON.
- Accepted failure classes — none in the display projection. Existing config validation
  handles invalid credential source combinations before display.
- Covered elsewhere — diagnostic and error text (#1076), dispatch redaction lifetime
  (#1077), and formatting allocations (#1093).

### Threat model

- Boundary inventory — existing local configuration reader passes a validated server to
  the display projection, then the renderer sends the display view to stdout.
- Actor model — output recipients may read stdout without access to the config file.
- Controls — the display projection substitutes a fixed marker for both inline variants.
  The renderers get the projected value and source label.
- Other surfaces — request credentials, diagnostic logs, and library redaction context keep
  their current separate ownership.

## Validation

Update projection and command tests to assert the exact display marker for synthetic values.
Exercise the compiled CLI in the config functional phase with a disposable config containing
an inline key, an inline token, and a credentialless server. Assert source labels and display
values in Table, JSON, and NDJSON.
