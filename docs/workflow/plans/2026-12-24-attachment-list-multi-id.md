# Multi-bug attachment list plan (#1446)

Goal: `bzr attachment list` reads several bugs and attributes every record.
Architecture: a list-only client call checks identity; `comment list` and `attachment list`
share one per-bug loop. Stack: Rust 1.89 (edition 2021), wiremock, Bash functional phases.

    Expected implementation size: 650–900 changed lines (M) — about 150 production, 400 unit test, 150 functional and proxy, 60 documentation, from the file map below

## Global Constraints

- Rust 1.89.0, no new dependency, no thread spawning. Tests live in sibling `_tests.rs` files.
- `attachment download` behavior and successful single-ID output do not change.
- `SCHEMA_VERSION` stays 4.0.13. Do not touch `docs/adr/README.md`.
- Every changed line uses `Writers`, never `println!`. New errors carry only integers.
- Guardrails: `make lint`, `make test`, `make skills-test`, `make functional-test`.
- Run commands from the worktree root with the pinned shell tools first on `PATH`.

## File map

| File | Now | After |
|---|---|---|
| `src/commands/runtime/shared/multi_bug.rs` | permissive rules | plus `retain_bug_id`, `list_per_bug` |
| `src/commands/comment/list.rs` | own loop and retention | calls the shared ones; private copy removed |
| `src/client/resources/attachment.rs` | unchecked read | plus `list_attachments` |
| `src/xmlrpc/resources/attachment.rs` | missing entry reads as empty | plus `find_attachments` |
| `src/cli/attachment.rs`, `src/commands/attachment/{mod,list}.rs` | one ID | several IDs |

`get_attachments` stays for its remaining caller, `attachment download --bug` (excluded).

## Task 1: Share the per-bug list loop

Files: `multi_bug.rs`, `multi_bug_tests.rs`, `shared/mod.rs`, `comment/list.rs`,
`src/validation/fields.rs` (the `retain_key` comment names its callers).
Produces, for Task 3:

```rust
pub(crate) fn retain_bug_id(
    projection: &mut FieldProjection, bug_ids: &[u64], noun: &str, err: &mut dyn Write,
);
pub(crate) async fn list_per_bug<T>(
    (bug_ids, permissive): (&[u64], bool), format: OutputFormat, w: &mut Writers<'_>,
    fetch: impl AsyncFn(u64) -> Result<Vec<T>>, write: impl Fn(&[T], &mut dyn Write),
) -> Result<()>;
```

Verification:
- `comment list` output, order, skips and exits unchanged. Mode: focused-test. The existing
  `src/commands/comment/list_tests.rs` is the oracle; it is not edited. This is a move, so
  red is shown by a temporary fault (skip the header), then reverted.
  Green: `make test-one T=comment::list`.
- `retain_bug_id` acts only for several IDs and only when needed. Mode: focused-test.
  `retain_bug_id_is_multi_only` in `multi_bug_tests.rs`; red: the function does not exist.
  Green: `make test-one T=retain_bug_id`.

Steps: write the retention test; move the two blocks from `comment/list.rs` verbatim,
replacing `write_comments` with `write` and "comment" with `noun`; reduce the handler to:

```rust
retain_bug_id(&mut projection, bug_ids, "comment", w.err);
// date validation and connect stay here
list_per_bug(
    (bug_ids, permissive), ctx.format(), w,
    async |bug_id| client.get_comments_since(bug_id, canonical_since.as_deref()).await,
    |comments, out| write_comments(comments, ctx.format(), &projection, out),
)
.await
```

Commit: `refactor(comment): share the per-bug list loop`.

## Task 2: Check attachment identity for lists

Files: both `resources/attachment.rs` files, their tests, `tools/http-diagnostics/policy.tsv`,
and `src/commands/attachment/list.rs`, whose one-ID call becomes `list_attachments` here so the
new method has a production caller and this commit is the single-ID fix.
Produces: `BugzillaClient::list_attachments(&self, bug_id: u64) -> Result<Vec<Attachment>>`,
`pub(crate)`. Consumes the existing `dispatch_xmlrpc_first`, `get_json_query`,
`try_envelopes`, `lookup_bug_entry`.

REST: before `try_envelopes`, narrow the answer in place. `get_attachments_rest` splits so
both calls share the request and the envelope parsing.

```rust
/// Drop entries for other bugs, so the envelope readers can only see the requested one.
fn retain_requested_bug(value: &mut serde_json::Value, bug_id: u64) -> Result<()> {
    let flat = value.get("attachments").is_some_and(serde_json::Value::is_array);
    let Some(bugs) = value.get_mut("bugs").and_then(serde_json::Value::as_object_mut) else {
        return Ok(());
    };
    if bugs.is_empty() && flat {
        return Ok(());
    }
    let key = bug_id.to_string();
    bugs.retain(|id, _| *id == key);
    if bugs.is_empty() {
        return Err(BzrError::NotFound { resource: "bug", id: key });
    }
    Ok(())
}
```

XML-RPC: `find_attachments` holds today's request and returns
`Result<Option<Vec<Attachment>>>`; `get_attachments` is `find_attachments` with
`unwrap_or_default()`; `list_attachments` maps `None` to the same `NotFound`.
After dispatch, `list_attachments` clears `data` and returns
`DataIntegrity("server returned an attachment of bug {id} when bug {bug_id} was requested")`
for the first record with `Some(id) != bug_id`.

Verification, all Mode: focused-test, red because `list_attachments` does not exist, green
`make test-one T=list_attachments`:
- REST answers (table-driven): other key only, and empty map with `{}` or no flat list, give
  exit 2; two keys select the requested one; empty map plus flat array, and flat only, are
  read; requested key with `[]` is empty; malformed entry exits 8.
- Another bug's `bug_id`, keyed and flat, gives exit 10; an absent one stays `None`.
- XML-RPC: missing key and missing `bugs` give exit 2; another `bug_id` gives exit 10.
- Download reads unchanged: `get_attachments` still returns another key's REST entry and an
  empty list for a missing XML-RPC entry. These pass before and after, by design.
- Diagnostics policy rows. Red: `make lint` names the new sites. Green: `make lint`.

Commit: `fix(client): check which bug listed attachments belong to`.

## Task 3: Accept several bugs

Files: `src/cli/attachment.rs`, `src/cli/mod.rs` (group help example),
`src/commands/attachment/{mod,list}.rs`, their tests, `src/cli/mod_tests.rs`,
`docs/bzr-cli.md`, `README.md`,
`content/skills/bzr-reference/reference/{commands,json-recipes}.md`,
`tests/functional/phases/{16-attachments,08e-bugs-restricted-access}.sh`,
`tests/functional/redhat-shape-proxy.py`.

`List` becomes `{ bug_ids: Vec<u64>, permissive: bool, projection }` with
`#[arg(required = true, num_args = 1..)]` and the `--permissive` help of `comment list`.
The handler validates, projects, calls `retain_bug_id(.., "attachment", ..)`, connects, then:

```rust
let multi = bug_ids.len() > 1;
list_per_bug(
    (bug_ids, permissive), ctx.format(), w,
    async |bug_id| {
        let mut attachments = client.list_attachments(bug_id).await?;
        if multi {
            for attachment in &mut attachments {
                attachment.bug_id.get_or_insert(bug_id);
            }
        }
        Ok(attachments)
    },
    |attachments, out| write_attachments(attachments, ctx.format(), &projection, out),
)
.await
```

Verification:
- Parsing. Mode: focused-test. `src/cli/attachment_tests.rs`: order, duplicates, flag, zero
  IDs rejected. Red: field missing. Green: `make test-one T=cli::attachment`.
- Command behavior. Mode: focused-test. `list_tests.rs`: order and duplicates; NDJSON; table
  headers with an empty bug; both projection flags keep `bug_id` with one stderr line;
  single-ID projection and `null` unchanged; filled `bug_id`; skips and count; all skipped in
  three formats; abort leaves JSON stdout empty; exits 7 and 10; HTTP 500 aborts under
  `--permissive`; XML-RPC missing entry is skipped. Red: one-ID arguments.
  Green: `make test-one T=attachment::list`.
- Proxy modes `attachment-list-no-entry` (empties `bugs`) and `attachment-list-other-bug`
  (raises each `bug_id` by one), only on `GET /rest/bug/<id>/attachment`. Mode: focused-test
  in the proxy's `ShapeTests`. Green:
  `no_proxy=127.0.0.1 python3 tests/functional/redhat-shape-proxy.py --self-test`.
- Live contract. Mode: focused-test. New cases in phases 16 and 08e, listed in the spec's
  Testing section. Red: run the phases against a base-commit binary. Green:
  `make functional-test`.
- Embedded skill examples. Mode: focused-test. Green: `make skills-test`.
- CLI reference and README wording. Mode: task-test-not-applicable: explanatory prose that no
  program reads.

Commits: `feat(attachment): list attachments for multiple bugs`, then
`test(functional): cover multi-bug attachment lists`. Remove this plan before the PR.
