# Comparison helper library (#1050)

## Problem

Every functional runner sources `tests/functional/lib.sh`, which also owns the
python-bugzilla comparison sidecar and other comparison-only helpers.

## Scope

Owner change: from `lib.sh` to a new root-level `tests/functional/compare-lib.sh`, sourced
after `lib.sh` only by comparison consumers. Function bodies move byte-for-byte.

- Moves: `PYBZ_RUNTIME` initialization, `run_bzr_in_pybz`, every `pybz_*` and
  `_pybz_*` helper, `_run_pybz_command`, `run_pybz`, `run_pybz_adapter`,
  `pybz_write_api_key_identity_request`, the `RESOURCE_*` state and every `resource_*`
  helper (including the resource gap helpers), and `seed_comparison_attachment_flag_type`.
- Stays in `lib.sh`: test lifecycle and `expect_gap` (it mutates the shared counters the
  common summary renders), capture and envelope projection, `observe_bzr_transport`,
  test IDs, SQL, and the host TLS and Red Hat shape proxies.
- Caller migration: `run-compare.sh`, `run-rhbz-compare.sh`, `pybz/container-tests.sh`
  and the functional-tests workflow's fallback sidecar stop step source `compare-lib.sh`.
  `tools/compare-config-isolation-tests.sh` copies it into its synthetic checkout and moves
  the `pybz_sidecar_start`, `pybz_sidecar_stop`, `pybz_stage_proxy` and
  `resource_membership_cleanup` stubs onto that copy, so they still win.
  `pybz/comparison_artifacts.py` updates its comment reference. `make check-shell` lists
  the new file for `shellcheck` and `bash -n`.
- No compatibility path: `lib.sh` keeps no forwarding shims. No `compare/*.sh` phase is
  added. Ports (#1048), phase isolation (#1049), projection and build work (#1098) and
  executable selection and staging (#1142) are excluded and preserved.

### Failure model

- A runner that misses the new `source` fails with `command not found` at its first
  sidecar call. The CI stop step masks that with `|| true`, so it is checked by running
  its body locally (Validation).
- `compare-lib.sh` must be sourced after `lib.sh`; no new guard is added, so an
  out-of-order source fails at its first call, as a missing `lib.sh` does today.
- Accepted: out-of-tree scripts sourcing `lib.sh` for sidecar helpers break; none exist.

## Success

`lib.sh` defines none of the moved names; `compare-lib.sh` defines all of them; comparison
and ordinary functional per-version pass/fail/skip/gap counts and exit statuses equal a
baseline run of the same commands on `main` 4e74e81c.

## Validation

- focused-test: new `run_comparison_library_boundary_fixture` in `pybz/container-tests.sh`
  sources `lib.sh` alone and asserts no moved name is defined, then sources
  `compare-lib.sh` and asserts all are. It fails on the current tree.
- focused-test: `make test-one T=comparison_runners_isolate_inherited_config` exercises
  the synthetic checkout copy list and stub order.
- focused-test: `make functional-compare-all` runs the pybz fixture suite, the comparison
  Python suite and every comparison phase on all versions; `make functional-test-all`
  proves ordinary phases do not need the moved helpers; `make functional-compare-rhbz`
  covers the RHBZ runner.
- focused-test: the workflow stop step's `bash -c` body, run locally against a live
  sidecar, removes it; `actionlint` checks the workflow.
- focused-test: `make check-shell` covers the new file.
