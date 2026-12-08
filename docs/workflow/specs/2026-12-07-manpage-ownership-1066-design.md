# Generator-owned manpage reconciliation

Issue [#1066](https://github.com/randomparity/bzr/issues/1066) (parent #1009). Decision:
[ADR 0144](../../adr/0144-manpage-output-ownership-manifest.md). This spec implements the
operator-approved #1066 design contract; it does not reopen its choices.

## Problem

`xtask/src/main.rs` `generate_man` calls `clap_mangen::generate_to(cmd, out)` into an existing
directory. Pages for removed or renamed commands survive and are shipped by the `bzr-*.1`
release and package globs. Nothing records which files the generator wrote.

## Scope

1. `xtask/src/manifest.rs` (new): the `.bzr-manpages-v1` record — `MANIFEST_NAME`,
   `is_page_name`, `sha256_hex`, `Manifest::{parse, render}` per ADR 0144.
2. `xtask/src/manpages.rs` (new): `generate(cmd: clap::Command, out: &Path) -> Result<Summary>`
   performing staging, preflight and apply as below. `main.rs` `generate_man` calls it with
   `bzr::cli::Cli::command()`; the CLI (`man --out`, default `man/man1`) is unchanged.
3. `xtask/Cargo.toml`: `sha2 = "=0.10.9"`, `tempfile = "=3.27.0"` (versions the workspace
   lockfile already resolves; no new resolved package).
4. `docs/dev/manpages.md`: ownership, bootstrap, exclusive-writer assumption, recovery.
   `README.md`: one note beside the `make man` example.

Algorithm (`generate`):

1. `create_dir_all(out)`; index the literal names of `read_dir(out)` once.
2. Load the old manifest with `symlink_metadata`: `NotFound` → none; present but not literally
   indexed → alias error; not a regular file, unreadable, or `parse` error → error naming the
   path.
3. Stage: `tempfile::Builder::new().prefix(".bzr-manpages-stage-").tempdir_in(out)`; render
   with `clap_mangen::generate_to`; every staged entry must be a regular file whose name passes
   `is_page_name`, else fail before mutation.
4. Preflight every active name (staged) and every stale name (recorded, not staged):
   - active, absent → create; present but not literally indexed → alias collision; not a
     regular file, unrecorded, or hash ≠ record → collision; hash = desired → unchanged,
     else replace.
   - stale, absent (`NotFound`) → retire; present but not literally indexed → keep (never
     opened); not a regular file or hash ≠ record → keep; hash = record → remove. Every kept
     stale page is reported on stderr with its reason; its record is retired.
   - any metadata/read error other than `NotFound` fails the run. All collisions are reported
     together, then the run fails with no page or manifest mutation.
5. Apply: `rename` staged pages for create/replace; `remove_file` proven stale pages; write
   the new manifest (active set and hashes) into staging and `rename` it to
   `out/.bzr-manpages-v1` last. The staging `TempDir` is dropped on every return path.

Names neither recorded nor generated are never inspected. No ownership transition: `xtask`
keeps rendering; the new modules are an extension of it.

Excluded: generator interface (#1067, closed); xtask CLI, page bytes, packaging globs and clap
definitions stay unchanged (#1009).

## Failure model

1. Actors and deployments
   - A local operator running `make man` / `xtask man` on macOS or Linux.
   - CI and release `manpages` jobs and the Homebrew Intel source build, each into a fresh
     `man/man1`.
2. Invariants and assets at stake
   - A file the generator cannot prove it wrote (recorded literal name + matching bytes) is
     never removed or overwritten.
   - A collision or invalid manifest mutates nothing.
   - Installed page bytes equal `clap_mangen::generate_to` output.
3. Accepted failure classes
   - Concurrent writers or a forged manifest: outside the exclusive-writer contract (ADR 0144).
   - Interruption between first rename and manifest rename: next run reports collisions; the
     operator moves named files aside (documented recovery).
   - Killed run leaves a `.bzr-manpages-stage-*` directory: bounded, not matched by `*.1`.
   - No power-loss durability (no fsync).
4. Covered elsewhere
   - Package and release globs: unchanged, covered by the CI `manpages` job.

## Success

- Regenerating with a tree that dropped or renamed a command removes the old page; an
  unrelated user file and an edited stale page survive.
- Each collision class above fails with the offending path and leaves every page and the
  manifest byte-identical.
- Two `xtask man` runs into one fresh directory succeed and match direct `clap_mangen` bytes.

## Validation

Focused tests in `xtask/src/manifest_tests.rs` and `xtask/src/manpages_tests.rs`, run with
`cargo test -p xtask`; real-binary check per the plan. The `README.md`/`docs/dev` text is
`task-test-not-applicable`: human-readable prose with no executable consumer.
