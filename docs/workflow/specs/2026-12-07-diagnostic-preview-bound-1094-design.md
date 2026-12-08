# Bound diagnostic preview work (#1094)

## Problem

REST failure diagnostics in `src/client/response.rs` embed a 512-byte redacted body preview,
but build it with unbounded work on bodies of up to 64 MiB: `parse_json` and
`parse_body_to_value` run `body.chars().count().min(512)` over the whole body, and
`try_envelopes` serializes the entire parsed `Value` with `serde_json::to_string` (one
full-payload allocation) and then counts its characters, only to keep a 512-byte prefix. It
also allocates a `HashSet` of top-level keys on every call, success included.

## Scope

- Char label: replace `body.chars().count().min(MAX)` with `body.chars().take(MAX).count()`.
  Same value, at most `MAX` chars scanned.
- `try_envelopes` presence test: `value.as_object().is_some_and(|m| m.contains_key(key))`;
  no `HashSet`. Candidate order and first-error choice unchanged.
- `try_envelopes` preview: serialize into a capped `io::Write` that keeps the first
  `limit` bytes and then returns an error, stopping `serde_json::to_writer` from walking the
  tree. Trim the capture to its valid UTF-8 prefix and feed it to the existing
  `format_body_preview` and char label. `limit = max(4 * MAX, MAX + lookahead)`:
  `4 * MAX` bytes hold `MAX` chars (label) even less a trimmed partial char, and
  `MAX + lookahead` bytes are all `safe_api_key_preview_boundary` reads (cut); a trimmed
  char starts after any key or marker ending inside the limit, so no slack.
- `src/bugzilla_auth.rs` gains `api_key_preview_lookahead()`: the longest marker lookahead
  or the active key length, whichever is larger, read from the same thread-local the cut
  uses. `safe_api_key_preview_boundary` uses the same marker constant, so they cannot drift.
- No ownership transition; no CLI, output, schema, or exit-code change.

### Failure model

- A capture shorter than the lookahead would let a key straddling the cut survive as a
  prefix. Covered by deriving `limit` from the live lookahead and by a straddling-key test with a
  key longer than fixed margins.
- The writer sets a `full` flag and errors only on a byte past `limit`; an error with the flag
  unset keeps the old `<value not serializable>` fallback.
- Accepted: the body read and `Value` parse are the request's own cost, out of scope.

## Success

1. For every body, the preview text and char label from the bounded paths equal the unbounded
   formulas byte-for-byte.
2. The preview source is one buffer pre-sized to `limit` that accepts at most `limit` bytes,
   independent of payload size. Before/after timing is reported in the PR, not gated.
3. Existing redaction and preview tests stay green.

## Validation

- focused-test: char label equals `chars().count().min(MAX)` for ASCII, multibyte, and short
  bodies.
- focused-test: proptest — bounded preview and label equal the full serialization's for
  generated strings with multibyte chars, lengths spanning `limit`, and a straddling key.
- focused-test: a multi-MiB value keeps `limit` bytes less any trimmed partial char.
- focused-test: an active key longer than `4 * MAX` straddling the cut is not partially
  retained in the `try_envelopes` error.
- focused-test: `api_key_preview_lookahead` returns the marker margin without a key, the key
  length for a long key, and ignores keys shorter than the bare-key minimum (bugzilla_auth_tests).
- task-test-not-applicable: `HashSet` removal — behavior covered by existing envelope-order
  tests; no observable change.
