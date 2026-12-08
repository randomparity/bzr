# Manpage generation ownership

Manpage rendering belongs to the unpublished `xtask` workspace package.
The root `bzr` package owns the clap command tree. `xtask` reads
`<bzr::cli::Cli as CommandFactory>::command()` and passes it to
`clap_mangen::generate_to`; it has no separate command descriptions.
[ADR-0001](../adr/0001-cli-types-are-crate-internal.md) keeps `Cli` public
for this consumer while treating the action and argument types as internal.

## Current callers and consumers

Run generation from the checkout root. The default output is `man/man1`;
`--out DIR` selects another directory and creates it if needed.

| Caller | Role |
| --- | --- |
| [Makefile](../../Makefile), `man` target | Local generation with `--quiet` |
| [CI](../../.github/workflows/ci.yml), `manpages` job | Locked generation; checks pages |
| [Release](../../.github/workflows/release.yml), `manpages` job | Same locked generation |
| Release `build` job | Downloads `bzr-manpages` for archives, Debian and RPM packages |
| [Homebrew][formula], Intel macOS source install | Generates and installs pages locally |
| [Advisory triage](../release-advisory-triage.md) | Separate Linux x86_64 `xtask` graph probe |

`make man` runs this command (CI and release replace `--quiet` with `--locked`):

```sh
cargo run -p xtask --no-default-features --release --quiet -- man --out man/man1
```

The release generation job uploads `man/man1/*.1` as `bzr-manpages`.
The build job copies those pages into archive staging; Debian and RPM tools
read the downloaded `man/man1/bzr.1` and `bzr-*.1` directly through the
[Cargo asset mappings](../../Cargo.toml), installing to `usr/share/man/man1`.

The published [Homebrew template][formula] runs generation on Intel macOS
after installing from source. Its invocation omits both `--quiet` and
`--locked`, and passes the absolute `<buildpath>/man/man1` to `--out`, then
installs the resulting pages. Its other platform branches install prebuilt
archive pages without running the generator.

[formula]: ../../homebrew/bzr.rb.template

`xtask/Cargo.toml` disables default features on its `bzr` dependency, so
manpage generation does not require the keyring backends. Its rendering and
error-reporting dependencies (`clap_mangen` and `anyhow`), and the
record hashing and staging dependencies (`sha2` and `tempfile`), belong to this
separate package rather than the root package's production dependencies.
The workspace still shares one lockfile.

## Output ownership

Generation reconciles each output directory against a reserved record,
`.bzr-manpages-v1`, written beside the pages
([ADR 0144](../adr/0144-manpage-output-ownership-manifest.md)). It lists every
page the generator installed, by exact basename, with the SHA-256 of the
installed bytes. A page belongs to the generator only while that basename is
spelled exactly so in the directory and its bytes still match the record.

Each run renders into a private `.bzr-manpages-stage-*` directory inside the
output directory, then checks before changing anything:

- A page about to be written may be created when absent, or replaced when it
  is a regular file matching its record. Anything else there -- an unrecorded
  page (even a byte-identical one), an edited page, a link, a directory, or a
  name that only resolves through a differently cased entry -- is a collision.
  The run lists every collision and exits without changing any file.
- A recorded page that is no longer generated is removed only when it is a
  regular file matching its record. Otherwise it is left in place, reported as
  `kept stale <name>`, and dropped from the record. Later runs ignore it
  unless a command of that name is generated again, which makes it a collision.
- A malformed, unreadable, linked, or non-regular record halts the run.
- Files that are neither recorded nor generated are never inspected.

Pages are then renamed into place, proven stale pages removed, and the new
record renamed into place last. The output directory belongs to whoever runs
the generator: run one generation at a time, and do not edit the record.
Ownership proves matching content at a recorded name, not who wrote it.

### First run on an existing directory

A directory written before the record existed has no record, so its pages are
collisions. Move the whole old directory aside (`mv man man.old`) or pass a
fresh `--out`, then rerun. Stale pages that were never recorded are not removed
automatically, so for a clean distribution from an existing checkout, generate
into a fresh directory.

### Interrupted runs

There is no multi-file transaction. Until the final record rename the previous
record (or its absence) stays authoritative, and a run that fails part-way
names the operation and path. Rerun the same command:

- If only stale pages had been removed, the rerun completes.
- If a new or replaced page had already been installed, the rerun reports it
  as a collision. Move the named pages aside, or generate into a fresh
  directory, and rerun.
- A killed run can leave a `.bzr-manpages-stage-*` directory; no run deletes
  it. Remove it by hand. Package and release globs select only `*.1` files, so
  neither it nor the record is shipped.

## Ownership comparison and decision

[Issue #1067](https://github.com/randomparity/bzr/issues/1067) evaluated the
single-command package raised by #1009. Retain `xtask` and these callers.
The comparison favors the existing development tool boundary:

- **Keep `xtask`:** preserves the caller contract, accepted public `Cli` seam
  and separately selected advisory root; costs one small package and parser.
- **Root binary behind a non-default feature:** removes the package and can
  replace `anyhow` with standard errors, but adds a root feature/bin interface
  and optional rendering dependency. Generation callers and advisory probes
  would need migration.
- **Root development example:** removes the package and keeps rendering tools
  in development dependencies, but requires caller migration and reassessing
  dependency-root probes.
- **Hidden product subcommand:** shares product dispatch but adds build-tool
  behavior to the shipped command tree or requires feature gating; callers
  would also need migration.

This decision records a maintenance judgment; no alternative was implemented
or benchmarked. The existing package already consumes the root-owned CLI
directly, so consolidation removes no duplicated command policy.
No caller migration or dependency change follows from this assessment.
Stale output reconciliation is tracked separately by
[issue #1066](https://github.com/randomparity/bzr/issues/1066).
