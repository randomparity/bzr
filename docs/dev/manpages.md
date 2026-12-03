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
error-reporting dependencies (`clap_mangen` and `anyhow`) belong to this
separate package rather than the root package's production dependencies.
The workspace still shares one lockfile.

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
