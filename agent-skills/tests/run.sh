#!/bin/sh
# Run all bzr-skill checks. Exit non-zero if anything fails.
set -eu
# shellcheck disable=SC1007  # CDPATH= is intentional: zero it before cd
HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
rc=0

run() {
  printf '\n== %s ==\n' "$1"
  sh "$HERE/$1" || rc=1
}

printf 'run: drift check uses BZR_BIN=%s\n' "${BZR_BIN:-<unset; will try PATH>}"

WORKFLOW="$HERE/../../.github/workflows/agent-skills.yml"
if grep -Fqx '      - "content/skills/**"' "$WORKFLOW"; then
  printf 'run: workflow triggers on content/skills/**\n'
else
  printf 'run: ERROR workflow lacks content/skills/** trigger\n' >&2
  rc=1
fi

# Generated native installer flows
python3 "$HERE/../../tools/generate-skill-replacement.py" --check || rc=1
run "replacement-drift-test.sh"
run "mount-boundary-test.sh"

# Content checks
sh "$HERE/validate-skills.sh" || rc=1
sh "$HERE/drift-check.sh" || rc=1
sh "$HERE/flag-drift-check.sh" || rc=1
sh "$HERE/skills-flag-check.sh" || rc=1
sh "$HERE/version-check.sh" || rc=1
sh "$HERE/package-content-check.sh" || rc=1
bash "$HERE/installed-runtime-test.sh" || rc=1
bash "$HERE/reporting-contract-test.sh" || rc=1
bash "$HERE/reporting-input-test.sh" || rc=1
bash "$HERE/reporting-review-test.sh" || rc=1
bash "$HERE/reporting-fixture-test.sh" || rc=1
sh "$HERE/../../content/skills/bzr-weekly-status/tests/run.sh" || rc=1
sh "$HERE/../../content/skills/bzr-release-readiness/tests/run.sh" || rc=1
sh "$HERE/../../content/skills/bzr-project-manager-reporting/tests/run.sh" || rc=1
bash "$HERE/../../content/skills/bzr-dependency-analysis/tests/skill-contract.sh" || rc=1
python3 -m unittest discover \
  -s "$HERE/../../content/skills/bzr-dependency-analysis/tests" -p 'test_*.py' || rc=1
bash "$HERE/release-readiness-recorder-test.sh" || rc=1

# Self-tests
run "validate-skills-test.sh"
run "drift-check-test.sh"
run "flag-drift-check-test.sh"
run "skills-flag-check-test.sh"
run "version-check-test.sh"
run "post-release-bump-workflow-test.sh"
run "package-content-check-test.sh"
run "installer-test.sh"
run "installer-ps1-test.sh"
run "installer-cli-compat-test.sh"
run "macos-staging-test.sh"
run "linux-staging-test.sh"

# Lint shell sources
printf '\n== shellcheck/shfmt ==\n'
shellcheck "$HERE/../install.sh" "$HERE"/*.sh || rc=1
shfmt -i 2 -d "$HERE/../install.sh" "$HERE"/*.sh || rc=1

exit "$rc"
