# 0185: Machine-readable bug read output

## Status
Accepted (2026-12-17).

## Context
Issue #1329 identifies a second JSON envelope after saved search results and bare URLs from
web view. Operator Decisions 16–18 and 60 select the contracts below.

## Decision
Search URL-import saves omit successful save confirmations in JSON and NDJSON, retaining
persistence and errors. Table confirmations stay unchanged.
Web view returns ordered `{id,url}` records in JSON and NDJSON without opening a browser.
IDs are original strings, including aliases. JSON data is an array, including one record;
NDJSON writes one record per line. The existing envelope supplies the active schema version.
Table browser opening and fallback, and quiet suppression, retain their current behavior.

## Consequences
Scripts can parse one search result and deterministic web records. Scripts that consumed
bare machine-mode URLs must select `.data[].url` in JSON or `.url` in NDJSON.
The additive `bug-web-url` schema documents each record. No persisted data changes.

## Considered & rejected
- Send save confirmation to stderr. judgment: omission keeps successful machine streams focused.
- Open a browser in machine modes when interactive. judgment: terminal-dependent side effects
  make the selected machine-readable contract unpredictable.
- Return URL strings without IDs. judgment: explicit IDs retain alias correspondence.
- Leave the paths unchanged. verified: issue #1329 documents invalid double-envelope stdout
  and bare URL lines, contrary to its expected machine-readable output.
