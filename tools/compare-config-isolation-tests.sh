#!/usr/bin/env bash
# Exercise both real host entrypoints and resource_init without external services.
set -euo pipefail

command -v jq >/dev/null || {
  echo 'ERROR: jq is required for the comparison config isolation regression.' >&2
  echo 'Install it with brew install jq or apt-get install jq, then rerun the test.' >&2
  exit 1
}

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
FIXTURES=$(mktemp -d)
trap 'rm -r "$FIXTURES"' EXIT
: "${BZR_BIN:?Run via make test-one T=comparison_runners_isolate_inherited_config}"
export CALLER_CONFIG="$FIXTURES/caller config.toml"
export CALLER_EXPECTED="$FIXTURES/expected.toml"
printf '# Caller sentinel: preserve exact bytes.\n[servers.caller]\nurl = "http://caller.invalid"\n' \
  >"$CALLER_CONFIG"
cp "$CALLER_CONFIG" "$CALLER_EXPECTED"

RUNNER="$FIXTURES/checkout/tests/functional"
mkdir -p "$RUNNER/compare/rhbz"
git -C "$FIXTURES/checkout" init -q
git -C "$FIXTURES/checkout" -c user.name=Fixture -c user.email=fixture@example.invalid \
  -c core.hooksPath=/dev/null -c commit.gpgsign=false commit --allow-empty -qm fixture
cp "$ROOT/tests/functional/"{run-compare.sh,run-rhbz-compare.sh,lib.sh,container-env.sh} "$RUNNER/"
cp "$ROOT/tests/functional/compare/python-bugzilla-adapter.py" "$RUNNER/compare/"
# Keep real config writes and CLI execution; replace container/proxy boundaries only.
cat >>"$RUNNER/lib.sh" <<'LIB'
container_runtime() { printf 'unused-container-runtime\n'; }
bugzilla_container_name() { printf 'unused-container\n'; }
bugzilla_container_port() { printf '1234\n'; }
pybz_sidecar_start() { :; }
pybz_stage_proxy() { :; }
redhat_shape_stop() { :; }
_tls_cleanup() { :; }
resource_membership_cleanup() { :; }
LIB
# Stop after resource_init, before any comparison operation reaches a server.
# RHBZ provenance is a read-only container boundary before the first phase.
mkdir -p "$FIXTURES/bin"
cat >"$FIXTURES/bin/unused-container-runtime" <<'RUNTIME'
#!/usr/bin/env bash
set -euo pipefail
printf '0000000000000000000000000000000000000000\n'
RUNTIME
chmod +x "$FIXTURES/bin/unused-container-runtime"
cat >"$RUNNER/compare/00-products.sh" <<'PHASE'
# shellcheck shell=bash
cmp "$CALLER_CONFIG" "$CALLER_EXPECTED" || {
    echo 'inherited BZR_CONFIG caller sentinel was changed by resource_init' >&2
    exit 1
}
[[ -f "$FUNC_CONFIG_DIR/bzr/config.toml" ]] || {
    echo 'resource_init did not create the harness config' >&2
    exit 1
}
run_bzr --config "$FUNC_CONFIG_DIR/bzr/config.toml" config show
assert_success && assert_json '.servers["compare-resource"].url' "$BZ_URL" || exit 1
explicit_config="$FUNC_CONFIG_DIR/explicit config.toml"
run_bzr --config "$explicit_config" config set-server explicit --url "$BZ_URL"
assert_success || exit 1
run_bzr --config "$explicit_config" config show
assert_success && assert_json '.servers.explicit.url' "$BZ_URL" || exit 1
cmp "$CALLER_CONFIG" "$CALLER_EXPECTED"
exit 0
PHASE
cp "$RUNNER/compare/00-products.sh" "$RUNNER/compare/rhbz/07-rhbz-smoke.sh"

for entry in run-compare.sh run-rhbz-compare.sh; do
  version=bz53
  [[ $entry != run-rhbz-compare.sh ]] || version=rhbz
  if ! PATH="$FIXTURES/bin:$PATH" BZR_CONFIG="$CALLER_CONFIG" \
    BZR_COMPARE_BIN="$BZR_BIN" BZR_FUNC_PORT=1234 BZR_BZ_VERSION="$version" \
    bash "$RUNNER/$entry" >"$FIXTURES/out" 2>"$FIXTURES/err"; then
    printf '%s config isolation failed:\n' "$entry" >&2
    cat "$FIXTURES/out" "$FIXTURES/err" >&2
    exit 1
  fi
  cmp "$CALLER_CONFIG" "$CALLER_EXPECTED"
  printf '%s config isolation passed (real resource_init and explicit --config).\n' "$entry"
done
