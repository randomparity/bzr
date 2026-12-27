# Resource JSON contexts (#1542)

Goal: Remove repeated JSON setup without weakening resource command tests.
Architecture: Keep each test's call and writers in place. Reuse the existing
isolated context helper for the second argument.
Stack: Rust, Tokio, Wiremock, ast-grep, cargo-llvm-cov.

Expected implementation size: 700–1250 changed lines (L) — 152 calls with 2–6 setup lines, rustfmt reflow and 34 import groups.

## Global Constraints

Keep Rust 1.89.0, existing dependencies, production behavior, platform gates,
test names, CI policy and functional coverage unchanged (#1540, #1542).

## File map

Task 1 modifies these test callers only. They retain ownership of cases,
fixtures and assertions. Remove only redundant context construction (C1–C2).

- src/commands/attachment/download_tests.rs
- src/commands/attachment/list_tests.rs
- src/commands/attachment/update_tests.rs
- src/commands/attachment/view_tests.rs
- src/commands/classification_tests.rs
- src/commands/comment/add_tests.rs
- src/commands/comment/list_tests.rs
- src/commands/comment/search_tags_tests.rs
- src/commands/comment/tag_tests.rs
- src/commands/component/create_tests.rs
- src/commands/component/list_tests.rs
- src/commands/component/update_tests.rs
- src/commands/component/view_tests.rs
- src/commands/field_tests.rs
- src/commands/group/add_user_tests.rs
- src/commands/group/create_tests.rs
- src/commands/group/list_users_tests.rs
- src/commands/group/remove_user_tests.rs
- src/commands/group/update_tests.rs
- src/commands/group/view_tests.rs
- src/commands/product/create_tests.rs
- src/commands/product/list_tests.rs
- src/commands/product/update_tests.rs
- src/commands/product/view_tests.rs
- src/commands/server_tests.rs
- src/commands/template/delete_tests.rs
- src/commands/template/list_tests.rs
- src/commands/template/save_tests.rs
- src/commands/template/show_tests.rs
- src/commands/template/update_tests.rs
- src/commands/user/create_tests.rs
- src/commands/user/search_tests.rs
- src/commands/user/update_tests.rs
- src/commands/whoami_tests.rs

## Task 1 — Replace the isolated default JSON contexts

### Interfaces

Consume existing `src/test_helpers.rs` function
`pub(crate) fn json_context(config_path: &std::path::Path) -> CommandContext`.
No other tasks or new interfaces.

### Verification

- Mode: focused-test. For isolated context and case preservation, compare the
  file map's original calls and candidate by file, function and ordinal. A
  wrong path, changed action, writer or missing case must fail comparison.
  Run `make test-one T=commands::` and require zero failures.
- Mode: focused-test. For JSON output run `make test-one T="--lib -- $cases"` using
  the following space-separated filters. Expect 11 schema version assertion
  failures with the fault below, then 11 successes when restored.

```text
attachment_list_json_fields_projects_to_named_keys
classification_list_json_fields_projects_to_named_keys
comment_list_json_fields_projects_to_named_keys
component_list_json_fields_projects_to_named_keys
field_list_json_fields_projects_to_named_keys
group_list_users_json_fields_projects_to_named_keys
product_list_json_fields_projects_to_named_keys
server_info_returns_version_and_extensions
template_delete_json_matches_domain_mutation_output
user_search_json_fields_projects_to_named_keys
commands::whoami::tests::whoami_returns_user_info
```

### Steps

1. On clean base ef2440ff, record `cargo llvm-cov --locked --workspace
   --all-features --lcov --output-path ../base.lcov`. Require success.
   Save stray raw profiles outside the checkout. Use the same Linux ARM64
   runner, Rust 1.89.0 and cargo-llvm-cov 0.9.4 for the candidate (C3).
2. Run the output filters green. In `src/output/formatting.rs` change only
   the envelope initializer to `schema_version: "wrong",`. Run the filters
   red as specified, restore original bytes even on failure and repeat green.
   Record exact failing names and reasons (C4).
3. In the mapped files, match the second argument to three-argument
   `execute` calls using ast-grep with this Rust pattern:

   ```rust
   &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
       .with_config_path_override(Some($PATH))
   ```

   Import `use crate::test_helpers::json_context;`, combining nearby imports.
   Replace this argument with `&json_context(&config_path)` for `config_path`
   or its clone, `&json_context(&config)` for `config`, and
   `&json_context(config_path)` for `config_path.to_path_buf()`.
   Remove unused imports and run `cargo fmt`. Preserve dry-run and other
   options, entry points, temp directory lifetimes, mocks, counts, output,
   error assertions, names and gates.
4. Verify 152 replacements against base including the template update helper.
   Compare call syntax after expanding the helper to the original arguments
   and ignoring formatting. Inspect `git diff -- src/commands` for unchanged
   surrounding logic. Report cases and `git diff --numstat ef2440ff -- src`.
   Run both focused verifications above and require identical detections.
5. Repeat step 1 with `../head.lcov`. Require no lost positive DA records
   by production source path and line, excluding tests and test support.
   Require green `make lint` and `make test`. Commit only the mapped Rust
   changes and remove this transient plan. Require green `make functional-test`
   on the release build of the committed head before opening the PR (C5).
