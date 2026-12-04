#!/usr/bin/env bash
# Run the actual config fixtures through the runner with a disposable caller config.
set -euo pipefail

command -v jq >/dev/null || {
  echo 'ERROR: jq is required for the config isolation regression.' >&2
  echo 'Install it with brew install jq or apt-get install jq, then rerun the test.' >&2
  exit 1
}

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
FIXTURES=$(mktemp -d)
CALLER_DIR=$(mktemp -d)
trap 'rm -r "$FIXTURES" "$CALLER_DIR"' EXIT

# Cargo integration tests provide the freshly built CLI, including for direct cargo test.
: "${BZR_BIN:?Run via make test-one T=functional_runner_isolates_inherited_config}"
export BZR_BIN
export CALLER_CONFIG="$CALLER_DIR/caller config.toml"
export CALLER_EXPECTED="$CALLER_DIR/expected.toml"
printf '# Caller sentinel: preserve exact bytes.\n[servers.caller]\nurl = "http://caller.invalid"\n' \
  >"$CALLER_CONFIG"
cp "$CALLER_CONFIG" "$CALLER_EXPECTED"

RUNNER="$FIXTURES/checkout/tests/functional"
mkdir -p "$RUNNER/phases"
cp "$ROOT/tests/functional/test-ids.sh" "$RUNNER/"
cp "$ROOT/tests/functional/"{run-tests.sh,lib.sh,container-env.sh} "$RUNNER/"
for phase in "$ROOT"/tests/functional/phases/*.sh; do
  printf ':\n' >"$RUNNER/phases/${phase##*/}"
done
cp "$ROOT/tests/functional/phases/01-config.sh" "$RUNNER/phases/"
# No build or live server is needed for the real, local-only config phase.
cat >"$RUNNER/phases/02-server-auth.sh" <<'PHASE'
# shellcheck shell=bash
if ! cmp -s "$CALLER_CONFIG" "$CALLER_EXPECTED"; then
    echo 'inherited BZR_CONFIG caller sentinel was changed by fixture setup' >&2
    exit 1
fi
if [[ ! -f "$FUNC_CONFIG_DIR/bzr/config.toml" ]]; then
    echo 'fixture setup did not create the harness config' >&2
    exit 1
fi
run_bzr --config "$FUNC_CONFIG_DIR/bzr/config.toml" config show
if ! assert_success || ! assert_json '.servers.test.url' "$BZ_URL"; then
    echo 'fixture profile is missing from the harness config' >&2
    exit 1
fi
# Includes the config phase's existing explicit disposable --config cases.
PHASE

if ! BZR_CONFIG="$CALLER_CONFIG" BZR_FUNC_PORT=1234 BZR_FUNC_KEEP=1 \
  bash "$RUNNER/run-tests.sh" >"$FIXTURES/out" 2>"$FIXTURES/err"; then
  cat "$FIXTURES/out" "$FIXTURES/err" >&2
  exit 1
fi
cmp "$CALLER_CONFIG" "$CALLER_EXPECTED"
printf 'Functional config isolation checks passed (real config fixtures and caller sentinel).\n'
