# Verify the command and installed skill inventories

## Problem

The skill command manifest omits `auth` and `skills`. The drift check probes
only groups the manifest lists, so missing groups escape the check. The agent
skills README lists eight skills. The binary bundles twelve, and the
standalone scripts target six.

## Scope

Extend the existing POSIX drift check to derive top-level commands and direct
verbs from the built binary's help. Compare those paths with the existing
manifest, preserving entries for standalone commands and excluding generated
`help`. Add the missing reference entries. Extend the installer compatibility
test to compare each fresh installation with its inventory in the README and
verify the installed command manifest. Mark the six standalone skills in the
table of twelve bundled skills. The CLI and installers retain ownership of
their inventories. Expanding standalone delivery deserves a separate decision
under #1022. The wrapper implementation and reporting payload work belong to
#1044, #1045, and #1065.

### Failure model

- Covered — omitted or invented groups and direct verbs, failed help probes,
  unavailable explicit binaries, and README-to-install inventory mismatch.
  Every line of the README Skills section that contains a pipe must be the
  table header, its separator, or a row holding one backticked skill name and
  a `Yes` or `—` standalone marker, so a malformed row fails rather than
  dropping out of the comparison.
- Accepted — the check inventories visible help one level below the top level.
  Flags and deeper commands have separate checks and reference coverage.
- Detection — a named diagnostic and nonzero status for inventory drift or
  probe failures. An unset binary with no executable on PATH retains its skip.
- Recovery — consult the built binary's help or the installed skill folders
  and correct the corresponding reference inventory.

## Success

The drift check exits successfully when the CLI and manifest inventories agree.
Either direction of group or verb drift fails. The README identifies the
complete bundled inventory and the standalone subset, and the installed
`bzr-reference` carries the checked manifest.

## Validation

- focused-test — `drift-check-test.sh` covers group and verb drift in both
  directions, standalone commands, generated help, and failed probes.
- focused-test — `make skills-test` checks real binary help and runs the
  README-to-install comparison for each fresh installer and verifies the
  reference manifest after replacement.
- focused-test — `make functional-test` runs the existing skill installation
  phase in the real Bugzilla harness.
