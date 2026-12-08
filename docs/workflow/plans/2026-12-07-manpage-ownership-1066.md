# Generator-owned manpage reconciliation (#1066) implementation plan

Goal: make `xtask man` remove pages it provably generated for commands that no longer exist,
per the [spec](../specs/2026-12-07-manpage-ownership-1066-design.md) and
[ADR 0144](../../adr/0144-manpage-output-ownership-manifest.md).

Architecture: `xtask/src/manifest.rs` owns the record format; `xtask/src/manpages.rs` owns
staging, preflight and apply; `xtask/src/main.rs` keeps the CLI and calls
`manpages::generate`.

Tech stack: Rust 1.89 (MSRV), clap 4.5/4.6, clap_mangen 0.3, sha2 0.10.9, tempfile 3.27.0,
anyhow.

Expected implementation size: 900–1000 changed lines (M) — corrected after the build from the
actual task diff, because the case-alias and unix test matrix was underestimated: manifest.rs
~100, manifest_tests.rs ~100, manpages.rs ~270, manpages_tests.rs ~420, main.rs and
main_tests.rs ~100, Cargo.toml ~2, docs ~60. Tests dominate; production is ~400 lines.

## Global Constraints

- MSRV 1.89; only `sha2 = "=0.10.9"` and `tempfile = "=3.27.0"` added, both already resolved in
  `Cargo.lock`; `cargo tree -p xtask` must show no new resolved package.
- Tests in sibling `*_tests.rs` files linked by `#[cfg(test)] #[path = "..."] mod tests;`.
- 100-line functions, complexity 8, 100-column lines; clippy pedantic `-D warnings`.
- No change to the xtask CLI, page bytes, packaging globs or clap definitions.
- Never bare `cargo test` on the workspace; `make test*` runs with `< /dev/null`.

## File map

| File | Change |
| --- | --- |
| `xtask/Cargo.toml` | add `sha2`, `tempfile` |
| `xtask/src/manifest.rs` (+`_tests.rs`) | new: record format and basename grammar |
| `xtask/src/manpages.rs` (+`_tests.rs`) | new: `generate` reconciliation |
| `xtask/src/main.rs`, `main_tests.rs` | call `manpages::generate`; real-tree test uses tempfile |
| `docs/dev/manpages.md`, `README.md` | ownership, bootstrap, recovery notes |

## Task 1 — manifest record

Interfaces (later tasks rely on):

```rust
pub const MANIFEST_NAME: &str = ".bzr-manpages-v1";
pub fn is_page_name(name: &str) -> bool;
pub fn sha256_hex(bytes: &[u8]) -> String; // 64 lowercase hex
pub struct Manifest { pub entries: BTreeMap<String, String> } // basename -> hash
impl Manifest {
    pub fn parse(bytes: &[u8]) -> Result<Self, String>; // reason on error
    pub fn render(&self) -> String;
}
```

Grammar: `is_page_name` accepts `bzr.1`, or `bzr-` + one or more `[a-z0-9]+` segments joined by
single `-` + `.1`. `parse` requires ASCII, every line LF-terminated, first line
`BZR-MANPAGES 1`, each later line exactly `<64 [0-9a-f]>\t<name>` with `is_page_name(name)`, and
no duplicate names. `render` emits the header and entries in `BTreeMap` (lexical) order.

Verification — Mode: focused-test. `manifest_tests.rs`: grammar accepts `bzr.1`,
`bzr-bug.1`, `bzr-bug-view.1`; rejects `bzr-.1`, `bzr--x.1`, `bzr-X.1`, `../bzr.1`,
`bzr-a.1.1`, `bzr.2`. `parse(render(m)) == m`; header-only parses empty. Rejects unknown
header, missing trailing LF, uppercase hex, 63-hex, space instead of tab, traversal name,
duplicate name, non-ASCII. Red: tests fail to compile before the module exists. Green:
`cargo test -p xtask manifest` passes.

## Task 2 — reconciliation

Interfaces: consumes Task 1. Provides

```rust
pub struct Summary { pub written: usize, pub unchanged: usize, pub removed: usize,
                    pub kept: Vec<(String, &'static str)> } // stale name, reason
pub fn generate(cmd: clap::Command, out: &Path) -> anyhow::Result<Summary>;
```

Steps, in `manpages.rs`, each helper under the function limits:

1. `index_names(out) -> Result<BTreeSet<OsString>>` from one `read_dir`.
2. `stage(cmd, out) -> Result<(TempDir, BTreeMap<String, String>)>`: tempdir prefix
   `.bzr-manpages-stage-` in `out`; `clap_mangen::generate_to`; reject a staged entry that is not
   a regular file or fails `is_page_name`; map name → `sha256_hex(bytes)`.
3. `load_manifest(out, &index) -> Result<Manifest>`: missing → empty; alias, nonregular,
   unreadable or invalid → `bail!` naming the path.
4. `inspect(path) -> Result<Option<Metadata>>`: `symlink_metadata`, `NotFound` → `None`, other
   errors fail with the path.
5. `preflight(out, &index, &old, &staged) -> Result<Plan>` with `Plan { replace: Vec<String>,
   unchanged: usize, remove: Vec<String> }`, applying spec Scope step 4; collisions are
   gathered and returned in one error: `"<path>: <reason>"` lines plus the hint "move the
   listed files aside or choose a fresh --out directory (docs/dev/manpages.md)".
6. `apply(out, stage_dir, &plan, &new_manifest)`: rename each `replace` name; `remove_file`
   each `remove` name; write `render()` to `stage/.bzr-manpages-v1`, rename to
   `out/.bzr-manpages-v1`. Errors name the operation, path, and "the previous manifest remains
   authoritative; see docs/dev/manpages.md".

`main.rs` `generate_man` calls `manpages::generate(Cli::command(), out)` and prints
`wrote N, unchanged M, removed K manpages in DIR` to stderr, then one
`kept stale <name>: <reason>; no longer tracked` line per `kept` entry.

Verification — Mode: focused-test, `manpages_tests.rs`, synthetic trees A (`alpha`, `beta`)
and B (`alpha` with changed `about`, `gamma`; `beta` removed), each case a fresh
`tempfile::tempdir()`:

| Case | Expectation |
| --- | --- |
| A then B | `bzr-beta.1` removed; alpha/gamma equal direct B render; manifest = B set; `notes.txt` and unrecorded `bzr-user.1` untouched |
| edited stale | edited `bzr-beta.1` survives; B manifest has no beta; `kept` names it |
| unrecorded identical active | fresh dir with A pages and no manifest → error names every page; all bytes unchanged |
| edited recorded active | error; manifest and pages unchanged |
| active / stale / manifest symlink (unix) | collision / stale kept (link intact) / error |
| manifest is a directory; unreadable (unix, skipped when readable as root); malformed | error naming the manifest |
| hardlink sibling of `bzr-alpha.1` | sibling keeps A bytes after B |
| partial: stale already removed | B succeeds |
| partial: B alpha or B gamma pre-installed | collision; old manifest bytes and pages unchanged |
| partial: manifest deleted after A | rerun A → collision |
| case-only rename of stale, active, manifest | probe: create `probe` in the tempdir, case-insensitive iff `symlink_metadata("PROBE")` succeeds; insensitive: stale kept, active/manifest alias error; sensitive: renamed file ignored, run succeeds; both branches assert, none skip |
| staged name violates grammar | tree with subcommand `Bad_Name` → error, no mutation |

Red: compile failure before `manpages.rs`. Green: `cargo test -p xtask` passes, and
`cargo clippy -p xtask --all-targets -- -D warnings` is clean.

## Task 3 — docs and end-to-end

`docs/dev/manpages.md` gains "Output ownership" (manifest, exact ownership, exclusive writer,
bootstrap via fresh `--out` or moving `man/` aside, recovery for each interruption class).
`README.md` adds one sentence beside `make man`. Verification — Mode:
task-test-not-applicable: human-readable prose with no executable consumer.

`main_tests.rs` also gains `generate_man_twice_installs_direct_clap_mangen_bytes`, the
in-process form of the check below. End-to-end: run `cargo run -p xtask --no-default-features --release --locked
-- man --out "$T"` twice into one fresh temp dir; second run reports `unchanged` for every page;
`diff -r` against `origin/main`'s xtask output (direct `clap_mangen`) in another fresh dir, excluding the manifest, is empty; `ls "$T"/*.1` excludes the
manifest; `groff -man -Tutf8` renders `bzr.1` where installed. Then `make lint`,
`make test < /dev/null`, `make functional-test-all`.
