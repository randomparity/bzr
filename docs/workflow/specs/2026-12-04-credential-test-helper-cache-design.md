# Reuse the credential command test helper

## Problem

A fixture compiles the same synthetic Rust helper each time it is created.
Issue #1096 asks for one verified compilation per test process and predictable
cleanup and isolation for the fixtures.

## Scope

Keep the compiler flags and helper source. In the credential command test
binary, use a process-local initialization cell to retain bytes and permissions
after compilation succeeds. The initializer checks that its temporary build
directory closes after reading the executable and before publishing the cache.
Write those bytes and permissions into each
fixture's existing executable path. Fixture directories continue to own their
configuration, markers, and executable files. There is no caller migration.
#1127 changes other parts of the same test file, including Windows teardown.
Its cleanup continues to act on the executable owned by that fixture.

### Failure model

- Actors and deployments. Local and CI runs of the credential command test binary.
- Invariants and assets. Concurrent fixture construction shares one successful
  compilation. Separate executable files let each fixture remove or modify its
  own copy. Neither compiler failure nor failed file reads publish a cache entry.
- Accepted failure classes. Compiler and filesystem failures, including build directory
  cleanup failures, fail the calling test with diagnostics. The cache may retry after a failed initialization.
- Covered elsewhere. #1090 owns helper lookup policy. #1025 owns runtime lifecycle.

## Success

Two fixtures in one test process require one compilation. Each fixture can
remove or modify its executable without changing the other fixture's executable.
Normal fixture teardown removes its private files. The fixture changes
compose with the exact #1127 head and preserve its cleanup paths.

## Validation

- focused-test — Run `cargo test --quiet --test credential_command`. The
  regression asserts one successful build and distinct paths, truncates one
  executable in place, checks its fixture is removed on drop, and runs the
  survivor. Bypass the cache and share file contents in separate negative checks.
- focused-test — Run the same case directly with a private PATH shim that
  counts and forwards compilations to the same Rust compiler. Expect two
  invocations before caching and one afterward. Record matched timings with
  synthetic inputs. Inject a failed first attempt to verify that retry leaves
  the successful-build assertion usable.
- focused-test — Compare `git merge-tree --write-tree` for the parent and
  implemented #1096 commit against pinned #1127. Require no new conflicts and
  check the merged test file for both the cache and #1127's teardown.
- Run the existing CLI integration tests in the same Rust test target and the
  repository's default Bugzilla functional suite.
