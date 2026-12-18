# Credential fixture publication

## Authority and problem

Issue #1395; frozen charter q1395-e00a87c3 and operator Decision 79:
[approved scope and design](https://github.com/randomparity/bzr/issues/1395#issuecomment-7844484635).
The integration fixture caches compiled bytes but writes each executable in the test process.
A sibling fork can inherit that writer before close and hold it across another helper launch.
Linux can then reject execution with ETXTBSY. The exact failing CI interleaving is unknown.

## Scope and ownership

Keep compilation, publication, launch callers and cleanup in `tests/credential_command.rs`.
Only this file implements the repair; `tests/fixtures/credential_command_helper.rs` stays unchanged.
No production ownership transition or compatibility path is needed. Production credentials,
authentication and helper lifecycle stay with their maintainers; timing/policy remains #1366 /
PR #1393; scheduling/publication remains #1367. Nothing is narrowed from #1395.
Optional ADR reservation `docs/adr/0221-*.md=0221` remains unused: this choice is local to
one integration-test fixture and introduces no public or persisted contract.

## Design

Preserve `OnceLock<(Vec<u8>, fs::Permissions)>`, the existing compiler flags, build counter
and explicit build-directory cleanup. Replace parent writes with a synchronous child writer.
The current integration-test executable runs exactly one worker test, selected with `--exact`.
Without the private dispatch environment the worker test returns without side effects.
A shared `fixture_root()` creates Unix roots with Builder permissions0700 before dispatch,
retaining Windows native defaults. The dispatch value names that directory, never an arbitrary filename.
The worker checks the directory and uses `create_new` with a fixed helper basename.

Parent sends an eight-byte little-endian payload length on piped stdin. Worker opens the
new executable, emits an explicit readiness line on stdout and copies exactly that length.
After readiness the parent invokes a callback, streams cached bytes, closes its stdin handle,
waits for successful child exit and applies cached native permissions. Normal callers use an
empty callback. The writer exists only in the worker; siblings forked by the test parent cannot
inherit it. The child reads a framed length rather than EOF because held siblings can inherit
the parent's stdin writer. Remaining harness output is bounded and contains no payload bytes.
A child guard kills and reaps on failure. No launch retry, sleep, thread or global spawn lock.

The Linux regression's callback forks while the actual executable writer is open. The child
closes its release writer and polls its release reader for EOF with a bounded fail-safe, then
calls `_exit`. Only async-signal-safe operations run after fork. A parent guard closes the release
writer and reaps the child. Normal completion checks successful EOF release; timeout or poll
error exits nonzero. Drop reaps without panicking during unwind; a shortened-timeout test rejects
false success. Execute the fixture before releasing this guard. Run the regression
first with the existing parent writer plus the same callback: execution must fail with error 26.
After repair it must succeed, produce the synthetic marker and preserve one compilation.

## Success and validation

- Controlled Linux overlap is red before repair and green afterward, without timing assumptions.
- Existing independent-copy test still proves separate executables, one compilation and cleanup.
- Native Linux credential-command tests with explicit `--test-threads=4` and native Windows/macOS jobs retain behavior.
- `make setup`, `make check-commit`, `make lint`, functional tests and push/CI gates pass.
- Mutation back to parent writing fails the controlled test; retain that red proof.
- Under umask022 both root callers work; existing-destination worker failure names operation/path
  and preserves sentinel bytes.

## Failure model

- Actors and deployments: trusted local developers and CI, native Linux/macOS/Windows test binaries.
- Invariants and assets: no inherited executable writers in test-parent forks; independent copies;
  one compilation; native modes; reaped children and removed temporary directories.
- Accepted failure classes: compiler/filesystem/resource failures fail the test; no recovery retries.
  Unresponsive OS calls remain subject to the outer test/job timeout. The held fork has its own
  bounded fail-safe and is EOF-released even when the parent disappears.
- Covered elsewhere: production helper lifecycle/auth by existing credential tests and maintainers;
  runtime policy by #1366; functional server behavior by the existing real-container harness.

## Threat model

Trust the checked-out test executable and cached compiler output. No real credentials or services
are used. The environment selects a private fixture directory; it does not select arbitrary paths.
Fixed basename plus `create_new` prevents overwrite; Unix directory privacy is checked. Framing
bounds the bytes copied. Child errors identify operation/path and fail the test, without printing
binary payload. Untrusted fixture directories and hostile filesystem replacement are outside this
trusted local test deployment; production credential security remains unchanged.
