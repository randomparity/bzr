# Plan: immutable comparison build inputs (#1142, attempt 2)

Spec: `docs/workflow/specs/2026-12-03-comparison-sidecar-executable-design.md`.
Scope: WORK:SCOPE q1142-ddcdcb53. Design denominator 250 changed lines (M).
Execution: Cast. The tasks share `comparison_artifacts.py` and its test file, so they are
too tightly coupled to hand out separately.

Focused command for every Python entry:
`python3 tests/functional/pybz/test_comparison_artifacts.py -v`, with each named
test red before its change and green after it.

## Task 1: literal environment pathname at the Make entry points

Files: `Makefile`, `tests/functional/pybz/test_comparison_artifacts.py`.
Convert an environment-origin `BZR_COMPARE_BIN` to a simple variable holding
`$(value BZR_COMPARE_BIN)` before the comparison rules use it, for the release
prerequisite test and the export.

Verification:
- focused-test `CargoArtifactTests.test_environment_pathname_with_dollar_is_literal`:
  an environment `BZR_COMPARE_BIN` naming an executable whose path contains `$x` reaches
  the stub runner unchanged through `functional-compare` and `functional-compare-all`,
  and selects no release prerequisite. Red: Make expands `$x`.

## Task 2: private host staging and sidecar-private delivery

Files: `comparison_artifacts.py`, `run-compare.sh`, `lib.sh`,
`tools/compare-config-isolation-tests.sh`, tests.
The standalone runner stages in its own `mktemp -d` directory, removed in `cleanup`.
`prepare` refuses a staging directory that is a link, not owned by the user, or not mode
0700, and creates every staged file with `O_CREAT|O_EXCL|O_NOFOLLOW`. `sidecar_probe`
streams the executable into `/tmp/bzr-compare/bzr` inside the sidecar over `exec -i` and
runs the probe with `python - probe` from standard input. `run_bzr_in_pybz` runs that
path. The exchange directory argument goes away.

Verification:
- focused-test `StagingTests.test_stage_must_be_private`: a mode-0755 or linked stage is
  refused before any probe. Red: accepted.
- focused-test `StagingTests.test_existing_staged_link_is_not_followed`: a pre-created
  `selected-bzr` link to an outside file stops preparation and leaves the target unchanged.
  Red: the copy follows it.
- focused-test `StagingTests.test_sidecar_receives_bytes_not_paths`: with a fake runtime,
  the executable and probe reach the sidecar on standard input and nothing is written to
  the exchange directory. Red: files appear in the exchange.
- focused-test (shell) `tools/compare-config-isolation-tests.sh`: the phase's bound
  `BZR_BIN` lies outside `XDG_CONFIG_HOME`, and the fake runtime records the delivered
  bytes. Red: the bound path is inside the configuration directory.

## Task 3: one snapshot for both builds

Files: `comparison_artifacts.py`, tests.
`snapshot(root, revision, destination)` copies the allowlisted inputs, writes the synthetic
`.git/HEAD`, and returns the snapshot digest. `prepare` checks HEAD and digests around the
capture, then passes the snapshot to `native_release` (persistent target
`<root>/target/bzr-compare-native`, or a per-run reference target) and to `linux_release`.
The post-build live-tree check is removed.

Verification:
- focused-test `SnapshotTests.test_allowlist`: an untracked `src` file and tracked `.cargo`
  file are copied; an untracked `.cargo/config.toml`, an ignored `src` file and an
  unrelated file are not. Red: no snapshot function.
- focused-test `SnapshotTests.test_synthetic_head`: `git rev-parse HEAD` in the snapshot
  prints the full revision and the snapshot holds no objects or config. Red: absent.
- focused-test `SnapshotTests.test_escaping_link_and_special_file_refused`. Red: absent.
- focused-test `SelectionTests.test_builds_share_one_snapshot`: both builders receive the
  same snapshot path, never the checkout. Red: they receive the checkout.
- focused-test `SelectionTests.test_edit_during_capture_fails` and
  `test_edit_after_capture_reaches_neither_build`. Red: absent.

## Task 4: builder identity

Files: `comparison_artifacts.py`, tests.
`builder_image` resolves the tag to a local image ID for the sidecar platform, pulling
with `--platform` only when missing or mismatched. `linux_release` runs that ID, mounts only
the snapshot read-only at `/src` and the two volumes, and derives the cache name from the
checkout path, image ID, toolchain and platform. The build script arrives on standard
input; `emit_linux_release` marks `/src` safe and verifies HEAD.

Verification:
- focused-test `BuilderTests.test_cache_names_follow_image_id`: two image IDs under one tag
  give different volume names. Red: the tag names the cache.
- focused-test `BuilderTests.test_platform_mismatch_pulls_then_requires_match`. Red: absent.
- focused-test `BuilderTests.test_builder_mounts_only_snapshot`: the run arguments carry
  one read-only bind mount (the snapshot) and run the image ID. Red: the checkout and Git
  directories are mounted.

## Task 5: documentation

Files: `tests/functional/README.md`. Describe the snapshot, its allowlist, the native
target directory, private staging, and how to reclaim the native target and per-image
volumes.

Verification: task-test-not-applicable — prose only; no executable consumer validates it.

## Integration

`make lint`, `make test < /dev/null`, the focused Python suite, the isolation fixture,
the real macOS `make functional-compare-all` matrix, a Linux arm (direct reuse), and
`make functional-test-all`.
