# Consistent shell checks for #1252

## Problem

An early grep match can close a pipe before its producer finishes writing.
With pipefail this can turn a match into a failure. Different lint versions
also let CI miss local diagnostics and disagree about heredoc formatting.

## Scope

For C1 keep predicates in their scripts. Drain text with ordinary grep and
discard its output, preserving pipefail and avoiding buffering in variables.
This covers both config reads and the server table in keyring-test.sh,
the RHBZ phase range in pybz/container-tests.sh and inspection in setup-bugzilla.sh.

For C2 move Linux tool installation from ci.yml and agent-skills.yml into one
Makefile recipe. Replace the inline downloads and apt/Go lint installs.
Both jobs put verified executables first on PATH for later steps.
Both agent workflow path filters follow Makefile. Local checks retain PATH discovery. No exclusions.

### Failure model

- Actors and deployments include contributors running Bash on macOS, Linux or Git Bash
  and the two Ubuntu x86-64 lint jobs on GitHub Actions.
- Invariants include quiet matching, producer failure propagation in pipelines
  and integrity of the binaries used for lint.
- Accepted failures include different diagnostics with other local versions,
  since contributors can select the documented versions.
- Existing functional tests cover Bugzilla responses separately.

### Threat model

- Existing boundary covers upstream downloads. The agent job switches to
  release binaries. No new caller or broader permissions.
- Trust the reviewed pins and hosted runner. Treat downloaded bytes as untrusted.
- Require successful downloads and SHA-256 matches before extraction or use.
  Fail the job on error. Keep config matches out of logs.
- A compromised repository changing its own pins needs code review beyond this check.

## Success

C1 passes ShellCheck 0.11.0 and 0.12.0 without the five races.
C2 uses ShellCheck 0.12.0 and shfmt 3.14.1 in both jobs and documents local parity.

## Validation

- C1, Mode: focused-test. Run `make check-shell` with each ShellCheck version.
  Version 0.12.0 first flags five SC2337 sites. Confirm matching, nonmatching
  and failing producers with an early match followed by megabytes of text.
- C2, Mode: focused-test. Run `make ci-shell-tools` with temporary RUNNER_TEMP
  and GITHUB_PATH on Linux. Initially the recipe is missing. Check both versions
  in a fresh shell using the recorded PATH entry. Reject corrupt downloads.
- C2, Mode: focused-test. Check the missing installer and step order in Bash with
  `grep -nE "ci-shell-tools|check-shell|tests/run.sh|Makefile" .github/workflows/*.yml`.
  Require installation before lint in separate steps of installer-lint and validate,
  plus Makefile in both agent filters. Run actionlint and zizmor.
- C2, Mode: task-test-not-applicable. CONTRIBUTING.md has no executable reader.
  Compare its instructions manually with the installed versions.
