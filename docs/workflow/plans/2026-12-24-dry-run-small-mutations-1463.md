# Plan: dry-run previews for comment, bug tag and group membership changes (#1463)

Goal: five commands gain an offline `--dry-run` preview. Architecture: each handler validates,
then returns a `DryRunResult` before connecting; one macro list supplies the capability and the
advertised names. Tech stack: Rust 1.89.0, clap, serde, tokio current-thread, wiremock, Bash.

Expected implementation size: 550–850 changed lines (M) — about 130 production lines, the rest
tests, functional phases and documentation, counted from the file map below.

Spec: `docs/workflow/specs/2026-12-24-dry-run-small-mutations-1463-design.md`; contract: ADR 0261.

## Global constraints

- Toolchain 1.89.0; no new dependency; no thread spawning; no `SCHEMA_VERSION` or schema change.
- Tests live in sibling `*_tests.rs` files; user output goes through `Writers`.
- Functions stay under 100 lines; clippy pedantic with warnings as errors.
- Guardrails: `make lint`, `make test`, `make skills-test`, `make functional-test`.
- At least one commit is `feat(<non-infra scope>)`.

## File map

| File | Change |
|---|---|
| `src/commands/runtime/invocation/capabilities.rs` | five entries |
| `src/commands/{bug,comment,group}/mod.rs` | use the entries; group also gets `preview_membership` |
| `src/commands/bug/tag.rs`, `src/commands/comment/{add,tag}.rs`, `src/commands/group/{add_user,remove_user}.rs` | validate, preview |
| `src/commands/runtime/shared/{mod,tag_changes,tag_changes_tests}.rs` | shared table wording |
| `src/client/resources/bug.rs`, `src/xmlrpc/mod.rs`, `src/xmlrpc/resources/mod.rs` | `validate_bug_tag_id` over `xmlrpc_id` |
| `src/lib.rs`, `src/lib_tests.rs`, `src/commands/{comment,group,bug}/mod_tests.rs`, `src/commands/schema_tests.rs`, handler tests | comment example, inventory, schema, behavior |
| `tests/integration.rs`, `tests/integration/small_mutation_previews.rs` | process tests for bodies and exit codes |
| `tests/functional/phases/{07-groups,08-bugs,15-comments,17b-arg-validation}.sh` | live and credentialless coverage |
| `src/cli/{mod,comment,group}.rs`, `src/cli/bug/tag.rs`, `docs/bzr-cli.md`, `content/skills/{bzr-dry-run-confirm,bzr-reference,bzr-triage-bug}/` | documentation |

## Task 1: previews in the five handlers

Interfaces produced:

- `CommandCapabilities::{BUG_TAG, COMMENT_ADD, COMMENT_TAG, GROUP_ADD_USER, GROUP_REMOVE_USER}`
- `shared::describe_tag_changes(add: &[String], remove: &[String]) -> String`
- `BugzillaClient::validate_bug_tag_id(id: u64) -> Result<()>` (associated function)
- `group::preview_membership(operation: Membership, user: &str, group: &str, ctx, w)`

Existing names used: `DryRunResult::new(ResourceKind, &[u64], &P)`, `write_result`,
`CommandContext::dry_run`, `crate::server_url::encode_rest_identifier(&str, &str) -> Result<String>`,
`xmlrpc_id(u64, &str) -> Result<Value>`, `crate::output::escape_terminal_controls`.

Verification:

- `Mode: focused-test` — exact `changes`, `ids` and table lines. Handler tests named `*_dry_run_*`.
  Red: the preview tries to connect and errors. Green: `make test-one T=dry_run`.
- `Mode: focused-test` — invalid IDs and users give the input error in both modes, with no server
  configured. Same files; assert the message or `error.field`, since the refusal also exits 7.
  Red: the refusal message or a configuration error.
- `Mode: focused-test` — capability, help and refusal lists. `lib_tests.rs`
  `dry_run_inventory_matches_dispatch_help_and_refusal`. Red: the five fixtures are refused.
- `Mode: focused-test` — schema conformance. `schema_tests.rs` `small_mutation_previews_conform`.
  Red: dispatch exits 7. Green: `make test-one T=small_mutation_previews_conform`.
- `Mode: focused-test` — file, stdin and `--no-input` bodies, second bug ID.
  `tests/integration/small_mutation_previews.rs`. Red: exit 7 from the refusal.
  Green: `make test-one T=small_mutation_previews`.

Steps:

1. Write the tests above and see them fail.
2. Add to `dry_run_capabilities!`: `BUG_TAG = "bug tag"`, `COMMENT_ADD = "comment add"`,
   `COMMENT_TAG = "comment tag"`, `GROUP_ADD_USER = "group add-user"`,
   `GROUP_REMOVE_USER = "group remove-user"`; use them in the three `capabilities` functions.
3. `tag_changes.rs`:

   ```rust
   pub(crate) fn describe_tag_changes(add: &[String], remove: &[String]) -> String {
       [("add", add), ("remove", remove)]
           .into_iter()
           .filter(|(_, tags)| !tags.is_empty())
           .map(|(verb, tags)| {
               let tags: Vec<_> = tags.iter().map(|tag| escape_terminal_controls(tag)).collect();
               format!("{verb} {}", tags.join(", "))
           })
           .collect::<Vec<_>>()
           .join("; ")
   }
   ```

4. `bug/tag.rs`, after the empty check, with a private `BugTagChanges<'a> { add, remove }` that
   skips empty lists:

   ```rust
   BugzillaClient::validate_bug_tag_id(args.id)?;
   if ctx.dry_run() {
       let changes = BugTagChanges { add: &args.add, remove: &args.remove };
       write_result(
           &DryRunResult::new(ResourceKind::Bug, &[args.id], &changes),
           &format!("Would update tags on bug #{}: {}", args.id,
               describe_tag_changes(&args.add, &args.remove)),
           ctx.format(), w.out,
       );
       return Ok(());
   }
   ```

5. `comment/tag.rs`: the same shape with `ResourceKind::Comment`, `&[comment_id]` and the
   existing `UpdateCommentTagsParams`.
6. `comment/add.rs`: a private `NewComment<'a> { bug_id: u64, #[serde(flatten)] params:
   &'a AddCommentParams }`, `ResourceKind::Comment`, `&[]`, and the two table lines of the spec.
7. `group/mod.rs`: `enum Membership { Add, Remove }` serialized in lowercase, a private
   `MembershipChanges<'a> { operation, user, group }`, and `preview_membership`. Each handler
   first calls `encode_rest_identifier(user, "user")?`.
8. Update the example in the `ensure_dry_run_supported` comment in `src/lib.rs` to
   `attachment upload`, which still refuses the flag, and retarget
   `dispatch_rejects_dry_run_on_group_membership_mutation` to it.
9. `make test-fast`, `make lint`; commit `feat(cli): preview comment, tag and membership changes`.

Rollback: revert the commit; nothing is persisted.

## Task 2: functional coverage

Verification: `Mode: focused-test` — phase scripts against a live container. Red on `main`: exit 7.
Green: `make functional-test`.

1. `17b`: extend the external-bug helper into one that takes the command words, and check the
   five previews in JSON and NDJSON against `http://127.0.0.1:1` with no credential; check exit 7
   and the specific message for an oversized bug ID, a `.` user, an empty body and
   `--no-input` with no body.
2. `08`, `15`, `07`: run each preview against the live server, then read the bug tags, the comment
   list, the comment tags and the group members back to show that nothing changed. `15` also
   previews through a real `$EDITOR` at a pseudo-terminal.
3. `make check-functional-test-ids`, `make check-shell`; commit
   `test(functional): cover comment, tag and membership previews`.

## Task 3: documentation

Verification:

- `Mode: focused-test` — command and flag names in skills: `make skills-test`.
- `Mode: task-test-not-applicable` — explanatory prose in the guide, help text and skills: no
  consumer parses its wording, and the generated command list is covered by Task 1.

1. CLI guide: the `--dry-run` row says previews do not predict server-side refusals; each command
   section shows its preview; the schema table gains one row; the identifier section says the check
   comes first.
2. Help text: one paragraph per command. Skills: the mutation surface, the meaning of `ids` and
   `changes`, the body rule, and attachments as the remaining gap.
3. `make skills-test`, `make lint`; commit `docs(cli): describe the new previews`.

This plan is removed in the last commit before review.
