# CLAUDE.md

This file provides guidance to programming agents when working with code in
this repository.

## Project goal

See [the project goal](PROJECT_GOAL.md).

## What is bzr?

A Rust CLI for interacting with Bugzilla REST and XML-RPC API servers. Supports
bugs, comments, attachments, and multi-server configuration. Inspired by the
GitHub CLI (`gh`).

## Build & Development Commands

```bash
cargo build                 # Debug build
cargo build --release       # Release build
cargo test --features test-helpers  # CI runs tests with the `test-helpers`
                                    # feature (auto-active for integration
                                    # tests via the self dev-dependency)
make test                   # Run tests (quiet output; failures print details)
make test-verbose           # Run tests with full output (VERBOSE=1 make test)
cargo fmt                   # Format code
cargo clippy -- -D warnings # Lint (warnings are errors)
make lint                   # Format, clippy, and guardrail checks in one step
make setup                  # Full dev environment setup
make functional-test-all   # Run functional tests on real Bugzilla containers
make live-test             # Exercise a locked checkout build against pinned bzr-live
cargo install --path .      # Install locally
```

Git hooks: `make install-hooks` installs a pre-commit hook
(`cargo fmt -- --check`,
`cargo clippy --all-targets --features test-helpers -- -D warnings`,
`make check-test-layout`, and `make check-functional-test-ids`) and a
pre-push hook (`make test`, the quiet suite). Run `make setup` to install
everything, including hooks.

Toolchain: `rust-toolchain.toml` pins local cargo to the 1.89.0 MSRV so
local lint/build match CI — do not bump it without also updating
`rust-version` in Cargo.toml and the pinned version in CI. `fuzz/` is a
separate cargo-fuzz package excluded from the workspace (needs nightly).
The runtime is `#[tokio::main(flavor = "current_thread")]` and the
`make check-no-spawn` guard enforces that assumption — do not add
multi-threaded runtime assumptions or thread spawning.

Functional tests start Bugzilla containers on a runtime-assigned host
port under a name scoped to the checkout's own filesystem path, so
concurrent worktrees or clones running functional tests at the same time
no longer need manual port/name coordination. Two invocations from the
exact same checkout directory at the same time still collide (same
checkout id, same default container name).

Test output selection for agent loops: `make test` runs quiet by default —
a summary line per suite, with failing tests still printing their captured
output and a full failure summary — which is the right default for routine
verification. Use `make test-verbose` (or `VERBOSE=1 make test`) only when
diagnosing a failure that needs the full per-test listing or compilation
detail; only the exact value `VERBOSE=1` enables it. Note that `VERBOSE` is
a generic name: a shell where `VERBOSE=1` is exported for some other tool
will make `make test` verbose unexpectedly, so prefer the unambiguous
`make test-verbose`.

Iteration loop for agent runs: while writing or fixing tests, scope the run —
`make test-one T=<name-substring>` runs only the matching tests, and
`make test-fast` runs unit tests only (`--lib`, skipping the integration
suite). Reserve full `make test` for pre-commit verification. Never invoke
bare `cargo test`: it prints hundreds of per-test lines that pollute agent
context and bypasses the quiet default.

Observed local wall-clock timings (2026-12-16; test sources at `42f47ec3`;
warm build and test artifacts;
Apple M5 Max arm64, 18 logical CPUs, 128 GiB memory, macOS 27.2.1,
Rust/Cargo 1.89.0; `/usr/bin/time -p` `real` value; sequential individual runs):

| Command | Scope | Wall time |
| --- | --- | ---: |
| `cargo test --features test-helpers` | Package tests and doctests | 142.27 s |
| `make test` | Workspace suite, quiet output | 166.17 s |
| `make test-verbose` | Workspace suite, per-test output | 133.62 s |
| `make test-fast` | 3,570 library tests | 89.12 s |
| `make test-one T=bug_list_returns_bugs` | One matching test across package test targets | 0.32 s |

These observations are not fixed budgets; filesystem, CPU and test contention
can change them. Budget above the measured duration for the selected command,
with additional time for cold compilation or contention. A focused `make test-one`
still launches every package test target. If a tool call yields or times out,
wait for the original run to exit before retrying; yielding does not end the run.

## Architecture

Layered CLI pattern: `main.rs` parses args → `lib.rs::dispatch()` matches the
`Commands` enum → delegates to resource modules under `commands/` → those load
`Config`, resolve auth, build `BugzillaClient`, call the API, and format
output.

### Key modules

- **`cli/`** — clap derive structs split into per-resource submodules. `mod.rs`
  defines `Cli`, `Commands`, and re-exports all `*Action` enums. Most resources
  are single files (`comment.rs`, `attachment.rs`, `auth.rs`, `config.rs`,
  `product.rs`, `field.rs`, `user.rs`, `group.rs`, `server.rs`,
  `classification.rs`, `component.rs`, `template.rs`, `query.rs`,
  `skills.rs`) each defining one action enum; `bug/` is a directory whose
  `mod.rs` defines `BugAction` plus shared args, with per-action files
  (`view.rs`, `create.rs`, `clone.rs`, `adjacency.rs`, `history.rs`,
  `links.rs`, `list.rs`, `my.rs`, `search.rs`, `tag.rs`, `update.rs`,
  `external_bug.rs`, `verbs.rs`). `fields.rs` holds the shared
  `ProjectionArgs`.
- **`client/`** — `mod.rs` defines `BugzillaClient`,
  `BugzillaClientConfig`, client construction, shared dispatch helpers, and
  cross-resource helpers. `request.rs`, `response.rs`, and `transport.rs` own
  the shared HTTP request/response pipeline. `resources/` is the REST resource
  layer (`bug.rs`, `bug_adjacency.rs`, `attachment.rs`, `comment.rs`,
  `product.rs`, `user.rs`, `group.rs`, `component.rs`, `classification.rs`,
  `field.rs`, `server.rs`). `auth/` handles auth detection (split into
  `whoami.rs` and `valid_login.rs` probing strategies with `mod.rs` as
  orchestrator). `version.rs` handles version detection and API mode
  determination. Public data types live in the top-level `types/` module,
  not under `client/`.
- **`tls/`** — TLS client construction and trust policy. `mod.rs` builds the
  reqwest clients used by the connection layer, `fingerprint.rs` formats
  SHA-256 pins, `verifier.rs` enforces pin and issuer checks, and `tofu.rs`
  handles first-use pin capture. Config syntax validation stays in
  `validation/`; TLS modules consume already-validated policy.
- **`credentials/`** — Credential-source resolution for inline API keys,
  environment-backed keys, and keyring-backed keys. Command/config code decides
  whether credentials are required; this module turns a `ServerConfig`
  credential source into the secret material used by connection setup.
- **`validation/`** — Shared input validators that are not owned by one command
  or runtime subsystem, including date parsing, sort order construction, and
  TLS pin string parsing. Prefer adding cross-command value-shape validation
  here rather than making persisted config or CLI parsing depend on
  implementation modules.
- **`bugzilla_auth.rs` / `http.rs`** — Low-level transport helpers. Auth header
  and query parameter names, request auth application, API-key redaction, and
  request timeout constants live here so REST, XML-RPC, auth detection, and
  logs do not duplicate security-sensitive strings.
- **`xmlrpc/`** — XML-RPC protocol and resource adapter used by
  `BugzillaClient` when `ApiMode` is `XmlRpc` or Hybrid fallback selects
  XML-RPC. The command layer does not talk to XML-RPC directly; it stays
  behind the client boundary.
- **`config/`** — configuration subsystem for `~/.config/bzr/config.toml`.
  `model.rs` owns the persisted domain model (`Config`, `ServerConfig`,
  credential source types, saved templates, and saved queries). `store.rs`
  owns path resolution (`--config`/`BZR_CONFIG`/XDG default), advisory locking,
  unvalidated reads, validation-on-load, atomic persistence, stale temp
  cleanup, and permissions hardening. Multiple named servers share one
  default; per-server auth/API/TLS detection state is persisted here.
- **`skills/`** — agent-skills payload embedded at build time: `build.rs`
  generates `embedded_skills.rs` from `content/skills/`, so editing a skill
  means regenerating (any `cargo build` does it) and `make skills-test` runs
  the agent-skills package/drift/installer/lint checks.
- **`error.rs`** — `BzrError` enum (thiserror) variants: `Http`,
  `Config`, `Api`, `Io`, `TomlSerialize`, `XmlRpc`, `NotFound`,
  `HttpStatus`, `ResponseTooLarge`, `InputValidation`, `Deserialize`, `Auth`, `DataIntegrity`,
  `BatchPartialFailure`, `Keyring`, `PinMismatch`, `IssuerChanged`,
  `MidAirCollision`, `UnsupportedServerCapability`. `exit_code()` and
  `error_type()` are grouped, not per-variant: `Config`/
  `TomlSerialize` share 3/`config`, `Api`/`XmlRpc` share 4/`api`,
  `Http`/`HttpStatus` share 5/`http`, and `PinMismatch`/`IssuerChanged`
  share 13/`tls`; the rest map individually. `Result<T>` type alias.
- **`output/`** — `mod.rs` is deliberately _not_ a re-export facade: command
  modules import each writer from its owning leaf module so unused facade
  exports don't accumulate as output formats change. `formatting.rs` holds
  formatting primitives (`write_formatted`, `write_json_family`, field
  helpers). `result_types.rs` holds shared mutation types (`ActionResult`,
  `ResourceKind`, and `DryRunResult`) and the shared
  `write_result`/`write_saved`/`write_count` helpers. `writers.rs` defines
  the `Writers` stdout/stderr bundle. Resource-specific result types and writers live under
  `output/resources/` (`bug.rs`, `comment.rs`, `attachment.rs`, `product.rs`,
  `classification.rs`, `component.rs`, `user.rs`, `group.rs`, `field.rs`,
  `server.rs`, `config.rs`, `template.rs`, `query.rs`, `skills.rs`), each
  handling one domain type. Uses `tabled` for tables, `colored` for status
  colors.
- **`commands/`** — Resource command submodules expose async
  `execute(action, &CommandContext, &mut Writers)` entry points (where
  `Writers` bundles stdout/stderr). `lib.rs::dispatch()` builds one
  `CommandContext` for the invocation and passes it across command
  boundaries; the context carries server, output format, API mode, dry-run,
  confirmation, inline-server, config-path, timeout, and retry settings.
  Network commands follow the
  pattern: load config → resolve auth → connect client → call API → print
  output. Larger resources are directories with one file per action
  (`bug/`, `config/`, `user/`, `template/`, `query/`, `product/`, `group/`,
  `component/`, `comment/`, `attachment/`); the rest are flat files
  (`field.rs`, `classification.rs`, `server.rs`, `auth.rs`, `completion.rs`,
  `skills.rs`, `schema.rs`, `whoami.rs`). Local-only commands under
  `commands/config/` use
  the same context boundary but do local I/O, while `whoami.rs` has no action
  enum. Cross-cutting command infrastructure lives under `commands/runtime/`:
  `runtime::invocation` owns per-command state, capability policy, and inline
  server configuration; `runtime::input` owns payload loading, Bugzilla URL
  import, attachment input, and flag parsing; `runtime::interaction` owns
  confirmation prompts and `$EDITOR`; `runtime::search` owns query execution,
  field projection, and paging; `runtime::shared` owns connection and
  body-source helpers; and `runtime::mutation` owns the shared admin
  create/update driver. See `src/commands/mod.rs` for the complete list of
  command modules.

### Conventions

- User-facing CLI output should go through `Writers` (`w.out`/`w.err`) and the
  output helpers, which ultimately use `writeln!(io::stdout(), …)` /
  `writeln!(io::stderr(), …)` rather than `println!`/`eprintln!`. This keeps
  command output testable with `test_helpers::CapturedIo`, which owns
  `Vec<u8>` stdout/stderr buffers and borrows them through a `Writers`
  constructor (`out_str()`/`err_str()` for assertions); `println!` goes
  through cargo test's per-test stdout capture and bypasses fd 1. Discard the
  `Result` with `let _ = writeln!(…)` if the function isn't already in a
  context that allows `.expect()`.
- Direct `println!`/`eprintln!` is reserved for non-CLI process integration:
  Cargo directives in `build.rs` and `xtask` status output. Do not add
  `#[expect(clippy::print_stdout)]` or `#[expect(clippy::print_stderr)]` in
  `src/`; use `Writers` for user output and `tracing` for diagnostics.
- Logging uses `tracing` (not println). Verbosity: `-v`=info, `-vv`=debug,
  `-vvv`=trace. `RUST_LOG` env var overrides.
- URLs are sanitized via `safe_url()` in debug logs to avoid leaking API keys
  in query params.
- Tests use `wiremock` for HTTP mocking. Unit tests live in sibling
  `<name>_tests.rs` files linked from each source file via
  `#[cfg(test)] #[path = "<name>_tests.rs"] mod tests;` — inline
  `mod tests { ... }` blocks are **not permitted** in `src/` and
  `make check-test-layout` enforces this in CI. The reasons are twofold:
  (1) SonarCloud's CPD scanner is configured to exclude `**/*_tests.rs`
  (see `sonar-project.properties`), so test-fixture boilerplate stays out
  of the duplication metric without forcing bad abstractions; (2) it keeps
  production source files focused. There is no size threshold — even tiny
  test mods get their own sibling. Test-helpers modules used only by tests
  follow the same separation (e.g. `src/client/test_helpers.rs`). Sibling
  files start with the appropriate file-level inner attribute
  (`#![expect(clippy::unwrap_used)]`, or whatever the original outer
  attribute was — including combined forms like
  `#![expect(clippy::unwrap_used, clippy::panic)]`); siblings whose tests
  don't trigger the lint omit it. Integration tests live in
  `tests/integration.rs` and functional tests in `tests/functional/`. All API
  tests require `#[tokio::test]` (the runtime is tokio). See
  `docs/superpowers/specs/2026-05-05-test-sibling-migration-design.md` for
  full rationale.
- **Functional tests are mandatory, not optional.** The harness under
  `tests/functional/` runs the real `bzr` binary against real Bugzilla
  containers (Docker or podman, auto-detected) and is the mandatory tier
  that catches REST response-shape and server-behavior mismatches that
  `wiremock` fixtures cannot — fixtures only prove "given this shape, we
  parse it right", never that the shape matches a live server. The following requirements apply,
  with the narrow exemption below:

  - **Runtime estimate** — `make functional-test-all` runs every supported
    Bugzilla version sequentially and took about 20 minutes with warm current-source
    Podman images and a prebuilt release binary in an 8 GiB no-swap guest
    (observed 2026-12-18); `make functional-test` runs one of those versions.
    Allow additional time for container image builds or slower hosts.
    The images serve Bugzilla through mod_perl; an image built
    before that change still serves plain CGI and runs several times slower
    until rebuilt (`BZR_BZ_VERSION=<version> make functional-build`).
  - **Any user-facing change** — a new or changed command, subcommand, flag,
    output shape, exit code, or published schema — **must add or extend a phase
    script** under `tests/functional/phases/` exercising it against a real
    container (cover the credentialless path too, when the command supports
    it). A feature without a functional test is incomplete; do not open the
    PR.
  - **Inert-change exemption** — a change confined to Markdown, `.gitignore`,
    comments or rustdoc may omit functional runs only when they change neither
    compiled behavior (apart from the automatic checkout SHA embedded by
    `build.rs`) nor functional-harness behavior. Changes to the embedded
    skills payload or functional harness are not exempt, regardless of file
    extension. Inspect the diff's effect; a Markdown extension alone is not proof.
  - **Other non-exempt changes** — refactors, internal-only changes, dependency bumps —
    **must get a full functional run green before the PR is opened**:
    `make functional-test-all` (all supported Bugzilla versions) or, at
    minimum, `make functional-test` (default version). If Docker/podman is
    genuinely unavailable in your environment, say so explicitly in the PR
    body and state which tier you could not run — never silently skip it. CI
    does not gate these on PRs (they need containers; a scheduled workflow
    runs them daily), so the discipline is on the author, not the pipeline.
- `make live-test` supplements the mandatory Bugzilla 5.0, 5.2 and 5.3 matrix.
  Follow [the live smoke guide](tests/functional/README.md#live-smoke-with-bzr-live).
  Obtain operator approval before filing a defect and link the bzr-live finding.
  Add a focused CLI regression test for each confirmed defect and keep the
  realistic trigger where useful.
- Clippy pedantic is enabled with strict rules (see `[lints.clippy]` in
  Cargo.toml). `unwrap_used` is denied, `expect_used` and `allow_attributes`
  are warned.
- CLI reference documentation lives in `docs/bzr-cli.md`. When adding a new
  command, update that file.
- `CHANGELOG.md` is **generated from conventional commits at release time**
  (`git cliff` via `cliff.toml` + `tools/generate-changelog-section.sh`; do not
  hand-edit release sections). The contract: an entry documents a change to the
  compiled `bzr` artifact — commands, flags, output shapes, exit codes,
  config/TLS/auth semantics, or the embedded skills payload. Repo plumbing
  (website, CI, README, dev tooling) never qualifies. To land in the notes, at
  least one commit in the PR must carry a conventional type of `feat`, `fix`,
  `perf`, or `refactor` with an explicit non-infra scope (infra scopes:
  `site`, `release`, `ci`, `adr`, `plan`, `spec`, `changelog`, `build`,
  `test`, `docs`, `deps`). Unscoped product commits are excluded by design —
  scope them. Commit bodies are ignored; put anything the notes must say into
  the subject line.
- System package dependencies (e.g. `libdbus-1-dev` for the `keyring` default
  feature) must be installed in **every** place the crate is built, not just
  one workflow. When adding or changing a native dependency, audit all of:
  - `.github/workflows/ci.yml` (native host jobs)
  - `.github/workflows/release.yml` (native host jobs, including the
    `crates-io` publish job, **and** the QEMU container for `powerpc64le`)
  - `Cross.toml` `pre-build` hooks for every `cross`-driven target (adds the
    target-arch dev package via Debian multiarch:
    `apt-get install libdbus-1-dev:$CROSS_DEB_ARCH`)

  Do **not** work around a missing system dep by disabling default features
  on exotic targets — that silently ships a degraded binary. Make the build
  environment correct on every target instead.
