# RHBZ fixture logging configuration

## Problem and evidence

Issue [#1448](https://github.com/randomparity/bzr/issues/1448) reports a Log4perl
warning immediately after API readiness. At Bugzilla source
`167ccca1b256f9462cb4aebcb1edbced7e4663d5`, `Bugzilla.pm:287–293` passes the
multiline `log4perl_config` parameter as a filename, catches the failed open,
then initializes the default configuration by reference. Log4perl 1.58 reports
the failed open at `Config/BaseConfigurator.pm:51`.

A disposable pinned-image reproduction confirmed the exact post-ready helper
exits successfully, persists `useqacontact=1`, and appends to `data/bz.log`.
Both root and apache can append through the fallback logger. The failure is
configuration interpretation; no logging-permission failure was established.

## Authority and outcome

The [approved scope](https://github.com/randomparity/bzr/issues/1448#issuecomment-8015345156)
records: “Use a fixture-owned Log4perl configuration file and verify real appends”.
The approved refinement places that file outside tracked sources inside the
disposable image. Correct the fixture configuration and prove initialization,
real appends, and stock/RHBZ comparisons without filtering diagnostics.

## Global Constraints

- Preserve Bugzilla source pin `167ccca1b256f9462cb4aebcb1edbced7e4663d5`.
- Preserve the existing DEBUG default configuration and `data/bz.log` destination.
- Preserve the QA setting, existing file permissions, and diagnostic visibility.
- Keep stock fixtures, production logging, CLI behavior, and dependencies unchanged.
- Keep ADR 0246 resource lifetime and ADR 0158 sidecar configuration isolation.
- Use Rust/Cargo 1.89.0 and the existing Bash/Perl/container toolchain.
- Run containers and image builds under private names; reclaim only owned resources.

## Design

The RHBZ entrypoint remains the configuration owner. After its final checksetup
pass, write `Bugzilla::Constants::LOG4PERL_DEFAULT_CONFIG` into
`/etc/bzr-rhbz-log4perl.conf`, owned by root:apache with mode 0640. Set the
existing `log4perl_config` parameter to that filename in the existing JSON
parameter update. The default contents preserve the logger level, layout,
append mode, and destination currently used by fallback. No tracked Bugzilla
configuration file is overwritten and no upstream Perl source is patched.

The existing post-ready helper in `setup-bugzilla.sh` stays unchanged. Its
normal logger initialization now opens the fixture-owned configuration file.
Nonzero creation, ownership, mode, or JSON-update exits stop the entrypoint
under its existing `set -euo pipefail`; errors retain ordinary diagnostics.

Extend the RHBZ smoke phase with a logging check that runs fresh Perl processes
as root and apache. First observe the persisted QA setting; the root process
then repeats the post-ready helper's QA update. Each process verifies
initialization and `data/bz.log`,
emits a unique marker through the configured appender, and reads that marker
back from a file whose size increased. Reject a nonzero exit, stderr output,
or a missing success token. Preserve stderr for failed-check diagnostics.

Extend the existing smoke-phase fixtures with a fake container-runtime boundary.
Exercise success and root/apache controls for a failed command, a warning on
stderr, and a missing success token. Existing smoke checks keep their controls.

## Ownership and files

No ownership transition, caller migration, compatibility path, or obsolete path
is required. The entrypoint owns fixture initialization, the RHBZ smoke phase
owns its real-server regression, and `pybz/container-tests.sh` owns the phase's
offline runtime-boundary controls. `setup-bugzilla.sh` and the Containerfile
need no changes. ADR 0255 remains an unused assigned slot: this local fixture
configuration choice introduces no architectural contract.

The README explains the explicit rebuild for an older cached RHBZ image with
the same image selection. A failed logging smoke check includes that command
while replaying its original stderr diagnostics.

## Success and validation

- The new real-server check fails on the unchanged pinned fixture because the
  post-ready/helper import emits the reported warning, then passes with the fix.
- Root and apache initialize without the fallback warning, read the dedicated
  configuration, and prove actual appends to `data/bz.log`; root preserves QA.
- Offline controls reject command failure, stderr, and absent success output.
- `make check-commit`, `make lint`, the RHBZ comparison, the stock comparison,
  and sequential stock bz50/bz52/bz53 suites pass on the committed candidate.
- Verify the supplied stock image IDs and exact owned-container absence after
  each live run; keep shared images, tags, and caches unchanged.

## Failure model

1. Actors and deployments: trusted local developers and CI running disposable
   pinned RHBZ/stock fixtures with synthetic accounts under Docker or Podman.
2. Invariants and assets: readable root/apache configuration; existing logger
   semantics, QA initialization and file permissions; visible diagnostics;
   checkout-private resources and host configuration isolation.
3. Accepted failure classes: an unavailable runtime or image service blocks
   live verification and is reported; it does not establish a passing result.
   Behavior on production deployments is outside this fixture-only change.
4. Covered elsewhere: Podman environment/mount behavior belongs to #1447;
   resource lifetime belongs to ADR 0246; host/sidecar isolation to ADR 0158.

## Threat model

- Boundary inventory: the entrypoint writes a constant configuration into its
  disposable container filesystem; root/apache Perl processes read that file.
  No external input boundary or network exposure is added or widened.
- Actor model: fixture operators and image contents are trusted; synthetic
  test accounts are not host users and receive no host configuration mount.
- Controls: a literal absolute configuration pathname, root:apache ownership,
  mode 0640, existing fail-fast setup, and real root/apache checks govern the
  new file. Existing data/log permissions and sidecar mounts stay unchanged.
- Out of scope: a malicious container image or privileged host operator can
  alter the fixture and is outside this disposable-fixture trust model.

## Alternatives

- Patch the pinned fork's logging initialization: broader upstream semantic
  surface than supplying the file expected by its existing API.
- Overwrite the tracked `extensions/RedHat/info.log`: conflicts with the
  approved fixture-owned file boundary.
- Keep only the diagnosis: leaves the known warning on fresh helper imports.
- Filter stderr or disable logging: conflicts with diagnostic/appending criteria.
