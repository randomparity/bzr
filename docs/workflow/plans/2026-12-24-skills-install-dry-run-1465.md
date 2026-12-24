# Plan: preview of skills install (#1465)

Goal: `bzr skills install --dry-run` reports the planned actions and writes nothing.

Architecture: the installer's read-only checks are split from their callers and reused by a
`preview` function. The command layer shares scope resolution and branches on `ctx.dry_run()`.
Spec: `docs/workflow/specs/2026-12-24-skills-install-dry-run-1465-design.md`; ADR 0263.

Tech stack: Rust 1.89.0 (MSRV), clap, serde; no new dependency.

Expected implementation size: 650–900 changed lines (M) — about 230 production lines, 100 schema
lines, 40 version pins, 80 documentation lines, the rest tests and the phase script

## Global Constraints

- Tests live in sibling `*_tests.rs` files; `unwrap_used` is denied outside them.
- Functional phase scripts run on Bash 3.2: no empty-array expansion under `set -u`.
- `SCHEMA_VERSION` is exactly 4.0.15 in each 4.0.14 pin of README, the CLI guide,
  `src/output/mod.rs`, `src/commands/schema_tests.rs`, bzr-reference and phases 08, 08e, 18a,
  18c and 18d. Older specs and ADRs keep their text.
- The real install keeps its order of checks, messages and output.
- Before each commit: `cargo fmt -- --check`, `cargo clippy --all-targets --features test-helpers
  -- -D warnings` and the focused tests. Before the PR: `make lint`, `make test`,
  `make skills-test`, `make functional-test-all`.
- Rollback for each task is `git revert` of its commit; no task leaves state behind.

## Task 1: Report and installer preview

Files: `src/output/resources/skills.rs`, `skills_tests.rs`; `src/skills/installer.rs`,
`installer_tests.rs`. Ownership: `installer.rs` keeps every check; callers
`preflight_destination` and `recover_or_refuse_existing_lock` move to the split helpers.

Interfaces, consumed by Task 2:

```rust
// output/resources/skills.rs, all Serialize
pub(crate) enum PreviewAction { Create, Use, Replace, Refuse }      // lowercase
pub(crate) enum UnverifiedCheck { WriteAccess, Lock, StagingPermissions }  // kebab-case
pub(crate) struct UnverifiedItem { pub check: UnverifiedCheck, pub detail: String }
pub(crate) struct SkillPreview { pub name: String, pub action: PreviewAction, pub reason: Option<String> }
pub(crate) struct DestinationPreview { pub layout: String, pub path: String,
    pub action: PreviewAction, pub reason: Option<String>, pub skills: Vec<SkillPreview>,
    pub unverified: Vec<UnverifiedItem> }
pub(crate) struct SkillsInstallPreview { pub resource: ResourceKind, pub action: ActionKind,
    pub agent: AgentTarget, pub scope: String, pub project: Option<String>, pub refused: bool,
    pub destinations: Vec<DestinationPreview> }
pub(crate) fn write_skills_install_preview<W: Write + ?Sized>(
    preview: &SkillsInstallPreview, format: OutputFormat, table_width: Option<usize>, out: &mut W)
// skills/installer.rs
pub(crate) struct PreviewOutcome { pub(crate) destinations: Vec<DestinationPreview>,
    pub(crate) warnings: Vec<String>, pub(crate) refusal: Option<BzrError> }
pub(crate) fn preview(request: InstallRequest) -> Result<PreviewOutcome>
fn preview_with_ops(request: InstallRequest, ops: &mut impl FileOperations) -> Result<PreviewOutcome>
fn preflight_target(target: &Path, skill: &str, ops: &mut impl FileOperations) -> Result<bool>
fn inspect_existing_lock(lock_path: &Path) -> Result<PathBuf>   // returns the PID path
```

Verification:

- Contract: each state of the spec table gives its action; without a `lock` item its error,
  less the suffix, equals the install's on the same tree; names, bytes, modes and modification
  times are unchanged (a new snapshot helper adds the last two). Mode: focused-test, `preview_*` in
  `installer_tests.rs`; mount and Windows ACL rows use `preview_with_ops` with `TestOps`.
  Red: `preview` does not exist. Green: `make test-one T=preview_`.
- Contract: the three formats, table notes and terminal escaping. Mode: focused-test,
  `preview_*` in `skills_tests.rs`. Red and green as above.
- Contract: the install is unchanged by the split. Mode: focused-test, the existing installer
  tests stay green (`make test-one T=skills::installer`); a controlled fault that drops the
  mount check from `preflight_target` must fail the preview mount test.

Steps: add failing tests; split the two helpers and commit them as `refactor(skills): share the
installer's read-only checks`; implement the preview in the install's three phases (targets, ACL
and macOS probe, locks), keeping the first error with `Option::get_or_insert`; implement the
writer. The preview has no caller before Task 2, so clippy accepts it only in Task 2's commit.

## Task 2: Command, dispatch and schema

Files: `src/commands/skills.rs`, `skills_tests.rs`; `src/commands/runtime/invocation/
capabilities.rs`; `src/lib.rs`, `lib_tests.rs`; `src/cli/mod.rs`, `src/cli/skills.rs`;
`schemas/skills-install-preview.json`; `src/commands/schema.rs`, `schema_tests.rs`; the version
pins; `tests/integration.rs`.

The global `--dry-run` help and guide line 56 say "Exits 0 on a valid request"; both gain the
refused preview.

Interfaces: consumes Task 1. Produces `CommandCapabilities::SKILLS_INSTALL` (dry run, no
credential) and the schema name `skills-install-preview`.

Verification:

- Contract: a refused preview prints its report and then fails with the install's exit code; the
  installer closure is not called; guidance examples keep `--dry-run`. Mode: focused-test,
  `skills_install_preview_*` in `src/commands/skills_tests.rs`. Red: the install runs. Green:
  `make test-one T=skills_install_preview`.
- Contract: only `skills install` gains the capability; help and refusal list it. Mode:
  focused-test, `make test-one T=dry_run_inventory`. Red: the new fixture is refused.
- Contract: the report conforms to the closed schema, and a refusal without a reason does not.
  Mode: focused-test, `make test-one T=mutation_schema_skills`. Red: unknown schema name.
- Contract: the binary previews offline with a malformed configuration. Mode: focused-test,
  `skills_install_preview_binary` in `tests/integration.rs`. Red: exit 7.

Steps: add failing tests; let the capability macro take several local commands; branch in the
handler; add the schema and the pins; run the checks; commit
`feat(skills): preview skills install with --dry-run`.

## Task 3: Functional phase and documentation

Files: `tests/functional/phases/18c-skills-install.sh`, `18-completion-schema.sh`;
`docs/bzr-cli.md`; `content/skills/bzr-dry-run-confirm/SKILL.md`,
`content/skills/bzr-reference/SKILL.md`, `reference/commands.md`.

Verification:

- Contract: the real binary previews a new, a managed and a foreign tree without changing it,
  and the install agrees. Mode: focused-test, `skills-install-preview-*` in phase 18c. Red: exit
  7 with the binary of `main`. Green: `make functional-test-all`.
- Contract: documentation prose. Mode: task-test-not-applicable; the changed text has no
  executable consumer beyond the existing skill and flag checks of `make skills-test`.

The guide's "stdout carries success payloads only" and the skill's description of the payload as
a `DryRunResult` with `ids` and `changes` gain this exception.

Steps: extend the phase, write the documentation, run `make lint` and `make skills-test`, commit
`test(functional): …` and `docs(cli): …`. Remove this plan before the PR.
