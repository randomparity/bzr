# Windows library-test portability

## Problem

Issue #1130 reports that native Windows cannot compile the library test target
because editor fixtures import Unix permission APIs without platform guards.

## Scope

Keep fixture ownership in `create_tests.rs` and `interaction/editor_tests.rs`.
Use platform-specific fixture scripts: POSIX shell on Unix, command scripts on
Windows. Guard Unix permission imports and assertions, while keeping content,
cleanup, launch errors, editor failure, invalid UTF-8, and parsed bug composition
checks active on both platforms. Preserve Unix private-directory fixture setup,
exact draft-path records, and successful replacement by rename. Windows records
use the controlled ASCII filename; Rust rejoins the same `temp_dir` root used by
`create_tempfile`. This relies on its current direct-child draft placement.
No production caller migration or compatibility layer is needed.

Extend the existing Windows CI job with a native library-test compilation step
and focused execution of these portable editor tests using pinned Rust 1.89.
Production editor, credential, Git, and #1044 installer changes are excluded,
per the operator-approved campaign scope. No dependencies or toolchain changes.

### Failure model

- Actors and deployments: Unix development hosts and native Windows CI runners
  compiling/running Rust 1.89 library tests.
- Invariants and assets: portable editor checks execute; Unix draft mode remains
  private; cleanup assertions inspect the exact recorded path, including spaces.
- Accepted failure classes: unrelated Windows library tests need not run in this
  slice; the compile gate still covers the complete library test target.
- Covered elsewhere: production editor and credential behavior belongs to #1025,
  Git behavior to #1104, and installed-skill validation to #1044.

## Success

The library test target compiles on native Windows with Rust 1.89. Portable
editor checks remain active on Unix and Windows, and private Unix draft mode
coverage remains active on Unix. CI detects future test-target compilation
regressions without changing the existing ARM64 production check.

## Validation

- Fixture content, cleanup, launch/error, invalid UTF-8, and bug parsing:
  focused-test: `make test-one T=editor` on Unix, with targeted native Windows
  library test filters in CI, with an expected-name check against `--list`. Verify tests bite by breaking a fixture result
  locally, observe its assertion failure, then restore it.
- Unix draft mode: focused-test: the tempfile content/cleanup test retains its
  Unix-only mode assertion; run the interaction editor module locally.
- Windows compile gate: focused-test: CI runs
  `cargo test --locked --features test-helpers --lib --no-run` on Windows.
- CI configuration: task-test-not-applicable: workflow YAML has no runtime unit
  boundary; validate it with actionlint and zizmor, then observe hosted CI.
- Assembled branch: `make lint`, full `make test` through the mandatory push
  hook, and `make functional-test` against the real default Bugzilla container.
