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

- focused-test — Run `cargo test --quiet --test credential_command`. Add an
  isolation test that modifies one executable, drops its fixture, and executes
  the helper in the surviving fixture. Assert that the dropped fixture's path
  is gone. Deliberately share an executable to
  verify that the test detects lost isolation.
- focused-test — Run that isolation case directly from the test binary with a
  private PATH shim that counts and forwards helper compilations to the same
  Rust compiler. Expect the assertion of one invocation to fail before caching
  and pass afterward. Record matched timings with the same synthetic inputs.
- focused-test — Use `git merge-tree --write-tree HEAD <#1127 head>` to
  verify automatic composition and inspect the merged test file for both
  fixture installation and #1127's test-owned cleanup.
- Compare `git merge-tree --write-tree` for the parent and implemented #1096
  commit against pinned #1127. Require no new conflicts and verify the merged
  credential command test has both the cache and #1127's teardown.
- Run the existing CLI integration tests in the same Rust test target and the
  repository's default Bugzilla functional suite.
