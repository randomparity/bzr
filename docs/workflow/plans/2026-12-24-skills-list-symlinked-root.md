# Plan: list installed skills below a linked root

Goal: `skills list` finds what `skills install` placed when the selected root is a link.

Architecture: `inventory_for` inspects destinations derived from the canonicalized root and
reports destinations derived from the selected root. Stack: Rust 1.89.0, Bash phase scripts.

Expected implementation size: 110–150 changed lines (S) — file map below, mostly tests

## Global Constraints

No new dependency, schema change or `SCHEMA_VERSION` bump. Links below the root are never
followed. Unit tests stay in `_tests.rs` siblings. Guardrails: `make lint`, `make test`,
`make skills-test`, `make functional-test`. Spec: `../specs/2026-12-24-skills-list-symlinked-root-design.md`.

## Files

- `src/skills/inventory.rs`: resolve the root in `inventory_for` (owner stays the same).
- `src/skills/inventory_tests.rs`, `src/skills/reader_tests.rs`: Unix and Windows cases.
- `tests/functional/phases/18c-skills-install.sh`: real-binary case.
- `docs/bzr-cli.md`, `README.md`, `src/cli/skills.rs`,
  `content/skills/bzr-reference/reference/commands.md`: wording.

## Task 1: resolve the selected root

Interfaces consumed, all existing: `installer::destinations_for(AgentTarget, &InstallScope,
Option<&Path>) -> Result<Vec<ResolvedDestination>>`, `installer::install(InstallRequest)`,
`InstallScope::Project(PathBuf)`. No signature changes.

Verification:

- S1, S2, S3 (Unix). Mode: focused-test. `src/skills/inventory_tests.rs`, cases
  `installed_inventory_finds_installation_below_linked_roots` (red: `Foreign` instead of
  `Installed`) and `installed_inventory_link_below_root_and_unresolvable_roots_keep_status`
  (pins current behavior, so it passes before the change; red by controlled fault:
  canonicalize `inspected.path` instead of the root and expect `Installed`). Green: `make test-one T=installed_inventory`.
- Windows junction root. Mode: focused-test. `src/skills/reader_tests.rs`, case
  `reader_windows_linked_root_matches_direct_inventory`; red and green observable only on the
  Windows CI job.
- Real binary. Mode: focused-test. Phase 18c, case `skills-list-linked-roots`; red with the
  base binary: 12 `foreign`; green: `make functional-test`.
- Wording. Mode: task-test-not-applicable. Help and Markdown sentences have no executable
  consumer that reads their meaning.

Steps:

1. Write the tests. Case one installs for Claude into `base/parent/root`, links `base/parent`
   and that root, and lists `Project(link)`, `Project(parent-link/root)` and `Global` with
   the link as home; each record is `Installed` with a path below the selected root. Case two
   replaces `.claude` with a link to a moved copy and lists through the real and the linked
   root (`Foreign`), then lists an absent root (`Missing`), a dangling and a looping link
   and an absent folder below a link (`Foreign`). Run the green command; expect case one to fail on `Foreign`.
2. In `inventory_for`, after the absolute check:

   ```rust
   // The root is the user's choice, so links in it are resolved, as install does. A root that
   // cannot be resolved is inspected as given.
   let resolved = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
   let inspected = installer::destinations_for(agent, &InstallScope::Project(resolved), None)?;
   ```

   Loop over `destinations.iter().zip(&inspected)`, keep `path` from the first and pass
   `inspected.path.join(&record.name)` to `inspect`.
3. Run the green command; expect all cases to pass.
4. Extend phase 18c and update the wording. Run the guardrails and commit.

Acceptance: S1 to S4 hold, and tests that pin current behavior pass unmodified. Rollback is
`git revert`. Remove this plan before hand-off, as the repository does for finished plans.
