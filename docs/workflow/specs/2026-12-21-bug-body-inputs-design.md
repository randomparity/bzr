# Create comment inputs and clone description files

Scope: [#1374](https://github.com/randomparity/bzr/issues/1374), token
`q1374-3cbaf4bd`; approved scope comment 7914000936. D171 preserves literal dash;
D172 approves this design and its test/documentation surface. D173 reserves the
privacy-preview key and approves schema 4.0.6; D174 includes the batch input fix.
Current scope comment: 7914319108. No exclusions or
narrowing. See [ADR 0229](../../adr/0229-explicit-body-inputs-for-create-and-clone.md).

## Problem and architecture

Create currently reads follow-up comments directly from disk, fixes their privacy
to public, and can consume description stdin before finding a competing source.
Clone only accepts an inline description. Reuse runtime shared body materialization
for files/stdin, retaining CLI parsing in `cli/bug` and request construction in
`commands/bug`. No owner migration, dependency, persistent model or new public
Rust API is needed. Keep stdin-consumer validation local to create: it owns the
implicit description/editor policy. Existing extra-field callers remain unchanged.

## Behavior and success

- Create accepts `--with-comment-file PATH|-`. Inline `--with-comment -` remains
  a literal dash. Whitespace-only comments fail with exit 7 before a network write;
  file errors identify `--with-comment-file` and do not echo file contents.
- `--with-comment-private` requires one comment source (parser exit 2 otherwise),
  conflicts with JSON mode, and sets `AddCommentParams.is_private`. Public remains
  the default. A private dry run includes `changes.comment_private: true`, retaining
  the existing `changes.comment` string. Public previews retain their current shape.
- With a follow-up comment present, flag/JSON create rejects arbitrary extra bug
  key `comment_private` after input parsing and before preview or writes (exit 7,
  field `--field`). Its diagnostic explains the reserved privacy metadata key.
  JSON output version becomes 4.0.6; update pinned tests and live examples.
- Clone accepts `--description-file PATH|-`, conflicting with `--description`
  (parser exit 2). `--description -` remains literal. Files/stdin materialize before
  fetching the source bug. Explicit empty text is an override; omission fetches
  source comment #0. Dry runs read the source but issue no mutation.
- Before materialization, flag-form create rejects competing explicit consumers:
  `--from-json -`, `--description -`, `--description-file -`,
  `--with-comment-file -`, `--field-json -`. It also rejects an implicit non-TTY
  description competing with comment-file or field-json stdin. Count implicit
  description only without explicit description, JSON mode or `--no-input`.
  Cross-source errors identify the consumers and a file/explicit-description remedy;
  they have no single structured field. On TTY, omission keeps the editor flow.
- JSON create materializes an explicit CLI description once per invocation before
  per-entry overlay. Stdin and file overrides apply uniformly to a batch; explicit
  empty overrides remain distinct from omitted overrides.
- Existing `--no-input` permits explicit stdin and fails missing description before
  ambient reading. Existing create/clone partial-failure result and exit 11 remain.
- Help, CLI reference and embedded command/file-bug guidance explain these sources.
  File, stdin, empty/whitespace, unreadable/non-UTF8, conflict and dry-run branches
  receive focused tests. Functional tests verify private visibility for admin and
  absence for public synthetic fixture credentials, plus observable no-write errors.

## Failure model

- Actors and deployments: terminal operators and subprocess/CI callers on supported
  CLI hosts; real Bugzilla containers using synthetic admin/public fixtures.
- Invariants and assets: at most one competing input selector including implicit
  description; one materialization of CLI description for JSON batches;
  no bug filed on invalid local input;
  requested follow-up privacy reaches the server; successful IDs survive follow-up
  failure; omitted versus empty clone descriptions stay distinct.
- Accepted failure classes: explicit stdin may wait for EOF (caller-selected input);
  this change introduces no input-size ceiling. Server authorization failure after
  create uses the existing recoverable exit-11 result, not rollback.
- Covered elsewhere: Bugzilla enforces comment visibility and permissions; shared
  transport owns auth/TLS; #1332 owns no-input; #1368 owns partial-write reporting;
  #1371 owns structured field attribution. Existing guards protect those contracts.

## Threat model

- Boundary inventory: new clone file/stdin description input; widened follow-up
  comment file/stdin input and privacy intent sent to Bugzilla.
- Actor model: local callers control paths and body bytes; Bugzilla is the permission
  authority. Tests use only synthetic fixtures and mock credentials.
- Controls: parser exclusivity and comment-source requirement; pre-read stdin
  validation; shared UTF-8 file handling; nonempty follow-up validation; privacy
  forwarding through existing comment APIs; dry-run short circuit before mutation.
  Local read errors name the source; empty-comment errors carry structured source
  attribution. Local diagnostics do not copy body contents. Existing handling of
  server-originated errors stays unchanged.
- Explicitly out of scope: changing server authorization, credential sources, TLS,
  atomic create+comment semantics, size limits or stdin timeouts; existing owners
  above cover authorization/transport, while explicit EOF waits are accepted.

## Validation

Focused parser and command tests cover the new arguments, privacy payload/preview,
literal dash/empty clone behavior and local failures. Subprocess tests supply stdin
without touching process-global environment and assert request counts/zero writes.
Functional phases 08c and 10 cover real file/stdin writes, private visibility and
dry-run/error no-write markers. Required gates: `make check-commit`, `make lint`,
`make skills-test`, and `make functional-test` (all versions when available).
