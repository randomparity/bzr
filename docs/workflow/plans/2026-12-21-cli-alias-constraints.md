# Implement CLI aliases and parser constraints (#1373)

Goal: compatible names and predictable parser rejection for #1373.
Architecture: existing src/cli clap declarations own names and relationships.
Commands/runtime, configuration storage and wire payloads retain their owners.
Stack: Rust clap derive; sibling Rust parser tests; Bash functional phases.
Expected implementation size: 180–350 changed lines across declarations,
parser tests, three functional phases and CLI reference (design excluded).

## Global Constraints

Rust/Cargo 1.89.0; no dependency or toolchain changes.
Retain the current-thread runtime and declared release targets.
Established spellings and stored template keys remain supported.
File/stdin/privacy belongs to #1374; env/precedence belongs to #1375.
Stored template key migration stays with maintainers under ADR 0034.

## File map

- src/cli/user.rs and template.rs: add visible aliases to existing argument owners.
- src/cli/mod.rs: correct the User example.
- src/cli/bug/create.rs, update.rs, mod.rs: declare requires/conflicts at existing owners.
- src/cli/config.rs: symmetric existing key-source conflicts.
- Sibling *_tests.rs under src/cli/: parser values, help and constraint matrix.
- docs/bzr-cli.md: aliases and explicit sort requirement at existing documentation.
- tests/functional/phases/06-users.sh: synthetic user aliases and value verification.
- tests/functional/phases/13-templates.sh: template spellings, stored keys, application.
- tests/functional/phases/17b-arg-validation.sh: invalid/valid combinations and defaults.
No ownership migration, caller rewrite, obsolete path or new dependency is needed.
Retained established spellings are the compatibility contract, not a shim.
Reserved ADR0228 may record the public compatibility decision if warranted;
the campaign owns the uncoupled ADR index.

## Task: coherent parser contract

1. Extend sibling tests using Cli::try_parse_from. Check aliases map to identical
   fields, appear in help, reject duplicate canonical/alias values, and that the
   corrected User example parses. Run make test-one T=cli_alias_constraints;
   retain the first real failure.
2. Cover missing attachment, reset plus assignee, explicit order without sort,
   and all three credential pairs in both orders. Cover valid alternatives,
   excess-description parser acceptance, and omitted asc defaults on bug
   list/search/my plus query save/update/run. Parse fixtures use synthetic
   credential arguments only; do not execute helpers or access keychains.
3. Add visible_alias declarations and relationships, repair the help example.
   Re-run focused tests and confirm the failing-first tests now pass. Existing
   count validation remains the owner of excess-description errors.
4. Update help and the CLI reference alongside aliases and ordering. Document
   missing attachments as exit 2, excess descriptions with files as exit 7,
   and reset/assignee exclusion, without changing
   template --clear names or persisted schema.
5. Extend the three authorized phases. On every version use credentialless
   --server-url plus --dry-run for both user aliases, asserting changes.full_name
   on create and changes.real_name on update. Use synthetic container users;
   real-name update may require an API mode supported by the running Bugzilla.
   Preserve the existing Bugzilla 5.0 capability limitation rather than add
   adapter changes. Local template cases use private temporary configuration,
   then apply a platform-valued template to a real container bug.
   Invalid invocations also run credentialless; assert usage exit 2 and retain
   the established exit-7 excess-description path. Use existing harness cleanup.
6. Run make check-commit and make lint. Request the exclusive campaign VM,
   then run the required functional target with private images. Commit logical
   work after green checks; do not update the base without coordination.

## Contract inventory

- Names/help/example: focused-test = cli_alias_constraints names/help parser tests;
  functional = 06-users and 13-templates.
- Attachment requirement/count distinction: focused-test = cli_alias_constraints
  attachment matrix; functional = 17b-arg-validation, including excess count exit 7.
- Reset/assignee: focused-test = cli_alias_constraints conflict/valid matrix;
  functional = 17b-arg-validation.
- Explicit order/defaults, six consumers: focused-test = cli_alias_constraints
  order matrix; functional = 17b-arg-validation for parser plus valid/default runs.
- Key sources: focused-test = cli_alias_constraints pair/order matrix;
  functional = 17b-arg-validation with synthetic sources and no helper execution.
- Stored rep_platform: focused-test = template alias value/to_template assertions;
  functional = 13-templates save/update/show and template application.
- Documentation prose: task-test-not-applicable = human-readable wording;
  inspect against declarations and executable help assertions.

## Workflow and rollback

Branch feat/cli-alias-constraints-1373; BASE_BRANCH main at dbac710.
Frozen charter: #1373 comment 7910859692, q1373-cd522d08.
Full-spec, M=250, iterating review. No deferrals or open findings.
Fresh baseline make setup then make check-commit and make lint in detached worktree.
Final full local suite is make check-commit, with pre-push make test covering the
published candidate. Independent exact-HEAD branch review precedes publication.
If a gate fails, retain the artifact and diagnose before further mutation.
Rollback is a conventional revert; there is no persisted migration.
Leave feature branch/worktree for the merge operator at author handoff.
