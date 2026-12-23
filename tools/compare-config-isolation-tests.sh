#!/usr/bin/env bash
# Exercise both real host entrypoints and resource_init without external services.
# SC2030/SC2031: the ordinary-launch fixture selects a synthetic binary locally;
# subsequent runner fixtures deliberately retain the real outer binary.
# shellcheck disable=SC2030,SC2031
set -euo pipefail

command -v jq >/dev/null || {
  echo 'ERROR: jq is required for the comparison config isolation regression.' >&2
  echo 'Install it with brew install jq or apt-get install jq, then rerun the test.' >&2
  exit 1
}

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
# shellcheck source=tests/functional/compare-sha256.sh
source "$ROOT/tests/functional/compare-sha256.sh"

# All fixture tool names have fixed basenames. A relative PATH result belongs
# to the discovery directory, even when a wrapper or symlink uses it later.
fixture_tool_path() {
  local resolved
  resolved=$(command -v -- "$1") || return 1
  if [[ $resolved != /* && $(type -t -- "$1") == file ]]; then
    resolved="$PWD/$resolved"
  fi
  printf '%s\n' "$resolved"
}

CHECKSUM_TOOL=$(comparison_sha256_tool)
export CHECKSUM_NATIVE
CHECKSUM_NATIVE=$(fixture_tool_path "$CHECKSUM_TOOL")
FIXTURES=$(mktemp -d)
trap 'rm -r "$FIXTURES"' EXIT
# Exercise the complete runners with a provider found through a relative PATH.
provider_name=${CHECKSUM_NATIVE##*/}
provider_directory=$'native tools\n"quoted"'
mkdir "$FIXTURES/$provider_directory"
# Invoke the native tool at its original path so wrappers can find sibling files.
printf '#!/bin/bash\nexec %q "$@"\n' "$CHECKSUM_NATIVE" >"$FIXTURES/$provider_directory/$provider_name"
chmod +x "$FIXTURES/$provider_directory/$provider_name"
CHECKSUM_NATIVE=$(
  cd "$FIXTURES"
  provider=$(PATH="$provider_directory" comparison_sha256_tool)
  fixture_tool_path "$provider"
)
export FIXTURE_CAPTURE_DIR="$FIXTURES/captures"
mkdir -p "$FIXTURE_CAPTURE_DIR/physical temp"
ln -s "$FIXTURE_CAPTURE_DIR/physical temp" "$FIXTURE_CAPTURE_DIR/logical temp"
: "${BZR_BIN:?Run via make test-one T=comparison_runners_isolate_inherited_config}"
ln -s "$BZR_BIN" "$FIXTURES/selected\binary"
BZR_BIN="$FIXTURES/selected\binary"
export CALLER_CONFIG="$FIXTURES/caller config.toml"
export CALLER_EXPECTED="$FIXTURES/expected.toml"
printf '# Caller sentinel: preserve exact bytes.\n[servers.caller]\nurl = "http://caller.invalid"\n' \
  >"$CALLER_CONFIG"
cp "$CALLER_CONFIG" "$CALLER_EXPECTED"

# Ordinary launches must not adopt an inherited comparison selector.
cat >"$FIXTURES/environment-binary" <<'ENV_BINARY'
#!/bin/bash
jq -n --arg xdg "${XDG_CONFIG_HOME-unset}" --arg config "${BZR_CONFIG-unset}" \
    '{xdg:$xdg,config:$config}'
ENV_BINARY
chmod +x "$FIXTURES/environment-binary"
check_ordinary_environment() (
  local BZR_BIN
  for state in unset empty value; do
    case "$state" in
    unset) unset XDG_CONFIG_HOME BZR_CONFIG ;;
    empty) export XDG_CONFIG_HOME='' BZR_CONFIG='' ;;
    value) export XDG_CONFIG_HOME=/fixture-xdg BZR_CONFIG=/fixture-config ;;
    esac
    expected_xdg=${XDG_CONFIG_HOME-unset}
    expected_config=${BZR_CONFIG-unset}
    export BZR_HOST_CONFIG_DIR=/inherited-comparison-selector
    # shellcheck disable=SC1091 # Real library is exercised in an isolated fixture.
    source "$ROOT/tests/functional/lib.sh"
    BZR_BIN="$FIXTURES/environment-binary"
    for launch in run_bzr run_bzr_raw; do
      "$launch"
      [[ $BZR_EXIT == 0 ]]
      jq -e --arg xdg "$expected_xdg" --arg config "$expected_config" \
        '.xdg == $xdg and .config == $config' "$BZR_STDOUT" >/dev/null
    done
    _cleanup_tmpfiles
  done
)
check_ordinary_environment

RUNNER="$FIXTURES/checkout/tests/functional"
mkdir -p "$RUNNER/compare/rhbz" "$RUNNER/pybz"
cp "$ROOT/tests/functional/pybz/comparison_artifacts.py" "$RUNNER/pybz/"
for file in run-compare.sh run-rhbz-compare.sh compare-sha256.sh compare-executable.sh \
  lib.sh compare-lib.sh container-env.sh test-ids.sh; do
  cp "$ROOT/tests/functional/$file" "$RUNNER/"
done
cp "$ROOT/tests/functional/compare/python-bugzilla-adapter.py" "$RUNNER/compare/"
# Keep real config writes and CLI execution; replace container/proxy boundaries only.
cat >>"$RUNNER/lib.sh" <<'LIB'
# Remember only fixture input state, before runner directory setup.
export FIXTURE_RUNTIME_HOME="${HOME-}" FIXTURE_RUNTIME_HOME_SET="${HOME+x}"
export FIXTURE_RUNTIME_XDG="${XDG_CONFIG_HOME-}" FIXTURE_RUNTIME_XDG_SET="${XDG_CONFIG_HOME+x}"
export FIXTURE_RUNTIME_CONFIG="${BZR_CONFIG-}" FIXTURE_RUNTIME_CONFIG_SET="${BZR_CONFIG+x}"
fixture_runtime_check() {
    [[ ${HOME+x} == "$FIXTURE_RUNTIME_HOME_SET" && ${HOME-} == "$FIXTURE_RUNTIME_HOME" &&
        ${XDG_CONFIG_HOME+x} == "$FIXTURE_RUNTIME_XDG_SET" &&
        ${XDG_CONFIG_HOME-} == "$FIXTURE_RUNTIME_XDG" &&
        ${BZR_CONFIG+x} == "$FIXTURE_RUNTIME_CONFIG_SET" &&
        ${BZR_CONFIG-} == "$FIXTURE_RUNTIME_CONFIG" ]] || {
        echo 'comparison changed the runtime environment' >&2
        return 1
    }
}
export -f fixture_runtime_check
export FUNC_HOME_ORIG_SET=x FUNC_HOME_ORIG=/stale-home
export FUNC_XDG_ORIG_SET=x FUNC_XDG_ORIG=/stale-xdg
mktemp() {
    case "$*" in
    '-d /tmp/bzr-compare-config.XXXXXX' | \
    '-d /tmp/bzr-rhbz-compare-config.XXXXXX' | \
    '-d /tmp/bzr-compare-pair.XXXXXX')
        command mktemp -d "$FIXTURE_CAPTURE_DIR/logical temp/root.XXXXXX" ;;
    *) command mktemp "$@" ;;
    esac
}
# Rehome real CLI captures so the outer fixture owns cleanup on every exit.
_cleanup_tmpfiles
BZR_STDOUT="$FIXTURE_CAPTURE_DIR/stdout"
BZR_STDOUT_RAW="$FIXTURE_CAPTURE_DIR/stdout-raw"
BZR_STDERR="$FIXTURE_CAPTURE_DIR/stderr"
container_runtime() { printf 'unused-container-runtime\n'; }
bugzilla_container_name() { printf 'unused-container\n'; }
bugzilla_container_port() { printf '1234\n'; }
rm() {
    if [[ ${FIXTURE_REMOVE_FAILURE:-0} -eq 1 && $* == "-rf $COMPARE_ROOT" ]]; then
        command rm "$@"
        return 1
    fi
    if [[ ${FIXTURE_CAPTURE_FAILURE:-0} == 1 && ${2:-} == "$BZR_STDOUT" ]]; then
        return 1
    fi
    command rm "$@"
}
redhat_shape_stop() { :; }
_tls_cleanup() { :; }
if [[ ${FIXTURE_STAGE_FAILURE:-0} == 1 ]]; then
    mktemp() {
        if [[ $* == '-d /tmp/bzr-rhbz-compare-config.XXXXXX' ]]; then
            mkdir "$FIXTURE_CAPTURE_DIR/staging"
            printf '%s\n' "$FIXTURE_CAPTURE_DIR/staging"
        else
            command mktemp "$@"
        fi
    }
    cp() {
        if [[ $1 == */python-bugzilla-adapter.py && $2 == "$COMPARE_EXCHANGE_DIR/" ]]; then
            return 42
        fi
        command cp "$@"
    }
fi
LIB
# compare-lib.sh is sourced after lib.sh, so its stubs must follow its definitions.
cat >>"$RUNNER/compare-lib.sh" <<'COMPARE_LIB'
pybz_sidecar_start() {
    fixture_runtime_check || return 1
    [[ ${FIXTURE_FOREIGN_SIDECAR:-0} == 0 ]] || return 1
    PYBZ_RUNTIME=unused-container-runtime
}
pybz_sidecar_stop() { fixture_runtime_check || return 1; return "${FIXTURE_CLEANUP_FAILURE:-0}"; }
pybz_stage_proxy() { :; }
resource_membership_cleanup() { :; }
COMPARE_LIB
# Record each container stop with the runtime configuration it was given.
cat >"$RUNNER/setup-bugzilla.sh" <<'LIFECYCLE'
#!/bin/bash
fixture_runtime_check || exit 1
printf '%s %s %s\n' "$BZR_BZ_VERSION" "$1" "${XDG_CONFIG_HOME-unset}" \
  >>"$FIXTURE_CAPTURE_DIR/lifecycle"
exit "${FIXTURE_STOP_FAILURE:-0}"
LIFECYCLE
chmod +x "$RUNNER/setup-bugzilla.sh"
# Stop after resource_init, before any comparison operation reaches a server.
# RHBZ provenance reads container and source-control metadata before the first phase.
mkdir -p "$FIXTURES/bin"
ln -s "$(python3 -c 'import sys; print(sys.executable)')" "$FIXTURES/bin/python3"
cat >"$FIXTURES/bin/unused-container-runtime" <<'RUNTIME'
#!/usr/bin/env bash
set -euo pipefail
fixture_runtime_check
# The sidecar receives executable bytes and the probe on stdin, never a host path.
if [[ ${1:-} == exec && ${2:-} == -i && ${4:-} == sh ]]; then
  cat >"$FIXTURE_CAPTURE_DIR/sidecar-bzr"
  chmod 700 "$FIXTURE_CAPTURE_DIR/sidecar-bzr"
  exit 0
fi
if [[ ${1:-} == exec && ${2:-} == -i && ${4:-} == python ]]; then
  cat >/dev/null
  version=$("$FIXTURE_CAPTURE_DIR/sidecar-bzr" --version)
  jq -nc --arg version "$version" '["version", $version]'
  exit 0
fi
if [[ $1 == container && ${FIXTURE_FOREIGN_SIDECAR:-0} == 1 ]]; then
  printf 'true\n'
  exit 0
fi
printf '0000000000000000000000000000000000000000\n'
RUNTIME
cp "$FIXTURES/bin/unused-container-runtime" "$FIXTURES/bin/git"
# Restrict PATH so neither real runner can accidentally use host sha256sum.
for tool in bash dirname mkdir mktemp cp chmod rm jq cksum cut cat grep sed awk cmp tr; do
  ln -s "$(fixture_tool_path "$tool")" "$FIXTURES/bin/$tool"
done
if [[ ${CHECKSUM_NATIVE##*/} == shasum ]]; then
  EXPECTED_CHECKSUM=$("$CHECKSUM_NATIVE" -a 256 <"$BZR_BIN")
else
  EXPECTED_CHECKSUM=$("$CHECKSUM_NATIVE" <"$BZR_BIN")
fi
EXPECTED_CHECKSUM=${EXPECTED_CHECKSUM%% *}
cat >"$FIXTURES/bin/shasum" <<'CHECKSUM'
#!/bin/bash
set -euo pipefail
[[ $* == '-a 256' ]]
if [[ ${CHECKSUM_FAILURE:-0} -eq 1 ]]; then
  printf '%064d  -\n' 0
  exit 42
fi
if [[ ${CHECKSUM_NATIVE##*/} == shasum ]]; then
  exec "$CHECKSUM_NATIVE" -a 256
fi
exec "$CHECKSUM_NATIVE"
CHECKSUM
chmod +x "$FIXTURES/bin/"{unused-container-runtime,git,shasum}
cat >"$RUNNER/compare/00-products.sh" <<'PHASE'
# shellcheck shell=bash
test_begin "config-isolation" "isolates configuration"
: >"$FIXTURE_CAPTURE_DIR/phase-ran"
printf '%s\n' "$BZR_BIN" >"$FIXTURE_CAPTURE_DIR/bound-binary"
cp "$BZR_BIN" "$FIXTURE_CAPTURE_DIR/phase-bytes"
case "$BZR_BIN" in
"$FUNC_CONFIG_DIR"/*)
    echo 'host executable is staged inside the sidecar-writable configuration mount' >&2
    exit 1
    ;;
esac
cmp "$CALLER_CONFIG" "$CALLER_EXPECTED" || {
    echo 'inherited BZR_CONFIG caller sentinel was changed by resource_init' >&2
    exit 1
}
printf 'SELECT 1;\n' >"$COMPARE_EXCHANGE_DIR/runtime.sql"
run_bugzilla_sql_file "$COMPARE_EXCHANGE_DIR/runtime.sql" >/dev/null
if [[ -n ${_pair_stage:-} ]]; then
    [[ $_pair_stage == "$(cd "$_pair_stage" && pwd -P)" ]] || exit 1
fi
physical=$(cd "$COMPARE_ROOT" && pwd -P)
[[ $BZR_HOST_CONFIG_DIR == "$physical/host" && $FUNC_CONFIG_DIR == "$physical/work" &&
    $COMPARE_EXCHANGE_DIR == "$physical/work/compare" ]] || exit 1
if [[ $BZR_HOST_CONFIG_DIR == "$FUNC_CONFIG_DIR" ||
    $BZR_HOST_CONFIG_DIR == "$FUNC_CONFIG_DIR/"* ]]; then
    echo 'host config is inside the sidecar mount' >&2
    exit 1
fi
[[ -f "$BZR_HOST_CONFIG_DIR/bzr/config.toml" ]] || {
    echo 'resource_init did not create the harness config' >&2
    exit 1
}
run_bzr_raw --json config show
assert_success && assert_json '.servers["compare-resource"].url' "$BZ_URL" || exit 1
run_bzr --config "$BZR_HOST_CONFIG_DIR/bzr/config.toml" config show
assert_success && assert_json '.servers["compare-resource"].url' "$BZ_URL" || exit 1
cp "$BZR_HOST_CONFIG_DIR/bzr/config.toml" "$BZR_HOST_CONFIG_DIR/harness-before.toml"
explicit_config="$BZR_HOST_CONFIG_DIR/explicit config.toml"
run_bzr --config "$explicit_config" config set-server explicit --url "$BZ_URL"
assert_success || exit 1
[[ -f "$explicit_config" ]] || {
    echo 'explicit --config did not create the requested disposable file' >&2
    exit 1
}
cmp "$BZR_HOST_CONFIG_DIR/bzr/config.toml" "$BZR_HOST_CONFIG_DIR/harness-before.toml"
run_bzr --config "$explicit_config" config show
assert_success && assert_json '.servers.explicit.url' "$BZ_URL" || exit 1
cmp "$CALLER_CONFIG" "$CALLER_EXPECTED"
exit 0
PHASE
cp "$RUNNER/compare/00-products.sh" "$RUNNER/compare/rhbz/07-rhbz-smoke.sh"

for capture in stdout stdout-raw stderr; do
  : >"$FIXTURE_CAPTURE_DIR/$capture"
done
status=0
PATH="$FIXTURES/bin" FIXTURE_STAGE_FAILURE=1 BZR_COMPARE_BIN="$BZR_BIN" \
  BZR_BZ_VERSION=rhbz bash "$RUNNER/run-rhbz-compare.sh" || status=$?
[[ $status == 42 && ! -e $FIXTURE_CAPTURE_DIR/staging ]] || {
  echo 'RHBZ adapter staging failure lost its status or left the root behind' >&2
  exit 1
}
for capture in stdout stdout-raw stderr; do
  [[ ! -e $FIXTURE_CAPTURE_DIR/$capture ]] || {
    echo "RHBZ adapter staging failure left the $capture capture behind" >&2
    exit 1
  }
done

status=0
PATH="$FIXTURES/bin" FIXTURE_STAGE_FAILURE=1 FIXTURE_CAPTURE_FAILURE=1 \
  BZR_COMPARE_BIN="$BZR_BIN" BZR_BZ_VERSION=rhbz bash "$RUNNER/run-rhbz-compare.sh" \
  2>"$FIXTURES/err" || status=$?
[[ $status == 42 ]]
grep -Fq 'could not release functional capture files' "$FIXTURES/err"

for entry in run-compare.sh run-rhbz-compare.sh; do
  version=bz53
  [[ $entry != run-rhbz-compare.sh ]] || version=rhbz
  if ! PATH="$FIXTURES/bin" BZR_CONFIG="$CALLER_CONFIG" \
    BZR_COMPARE_BIN="$BZR_BIN" BZR_FUNC_PORT=1234 BZR_BZ_VERSION="$version" \
    bash "$RUNNER/$entry" >"$FIXTURES/out" 2>"$FIXTURES/err"; then
    printf '%s config isolation failed:\n' "$entry" >&2
    cat "$FIXTURES/out" "$FIXTURES/err" >&2
    exit 1
  fi
  cmp "$CALLER_CONFIG" "$CALLER_EXPECTED"
  phase=00-products
  if [[ $version == rhbz ]]; then
    phase=07-rhbz-smoke
    grep -Fq "RHBZ binary SHA-256: $EXPECTED_CHECKSUM" "$FIXTURES/out"
  fi
  grep -Fq "[compare/$phase/config-isolation] isolates configuration" "$FIXTURES/out"
  printf '%s config isolation passed (real resource_init and explicit --config).\n' "$entry"
done

mkdir -p "$FIXTURES/identity-cwd" "$FIXTURES/identity-path"
ln -s "$BZR_BIN" "$FIXTURES/identity-cwd/bzr"
export FIXTURE_REAL_BZR="$BZR_BIN"
cat >"$FIXTURES/identity-path/bzr" <<'EXECUTABLE'
#!/bin/bash
set -euo pipefail
printf '%s\n' "$0" >"$FIXTURE_CAPTURE_DIR/executed-binary"
exec "$FIXTURE_REAL_BZR" "$@"
EXECUTABLE
chmod +x "$FIXTURES/identity-path/bzr"
if [[ ${CHECKSUM_NATIVE##*/} == shasum ]]; then
  identity_checksum=$("$CHECKSUM_NATIVE" -a 256 <"$FIXTURES/identity-path/bzr")
else
  identity_checksum=$("$CHECKSUM_NATIVE" <"$FIXTURES/identity-path/bzr")
fi
identity_checksum=${identity_checksum%% *}
[[ $identity_checksum != "$EXPECTED_CHECKSUM" ]]
for entry in run-compare.sh run-rhbz-compare.sh; do
  version=bz53
  [[ $entry != run-rhbz-compare.sh ]] || version=rhbz
  (
    cd "$FIXTURES/identity-cwd"
    PATH="$FIXTURES/identity-path:$FIXTURES/bin" BZR_CONFIG="$CALLER_CONFIG" \
      BZR_COMPARE_BIN=bzr BZR_FUNC_PORT=1234 BZR_BZ_VERSION="$version" \
      bash "$RUNNER/$entry"
  ) >"$FIXTURES/out" 2>"$FIXTURES/err"
  cmp "$FIXTURE_CAPTURE_DIR/executed-binary" "$FIXTURE_CAPTURE_DIR/bound-binary"
  cmp "$FIXTURES/identity-path/bzr" "$FIXTURE_CAPTURE_DIR/phase-bytes"
  if [[ $version == rhbz ]]; then
    [[ $(<"$FIXTURE_CAPTURE_DIR/bound-binary") == "$FIXTURES/identity-path/bzr" ]]
    grep -Fq "RHBZ binary SHA-256: $identity_checksum" "$FIXTURES/out"
  fi
done
printf 'PATH executable is bound once for invocation and provenance.\n'
newline_name=$'bzr\n'
newline_binary="$FIXTURES/identity-path/$newline_name"
cp "$FIXTURES/identity-path/bzr" "$newline_binary"
printf '# Distinct newline-suffixed executable.\n' >>"$newline_binary"
printf '%s\n' "$newline_binary" >"$FIXTURES/expected-newline-binary"
if [[ ${CHECKSUM_NATIVE##*/} == shasum ]]; then
  newline_checksum=$("$CHECKSUM_NATIVE" -a 256 <"$newline_binary")
else
  newline_checksum=$("$CHECKSUM_NATIVE" <"$newline_binary")
fi
newline_checksum=${newline_checksum%% *}
for entry in run-compare.sh run-rhbz-compare.sh; do
  version=bz53
  [[ $entry != run-rhbz-compare.sh ]] || version=rhbz
  (
    cd "$FIXTURES/identity-cwd"
    PATH="$FIXTURES/identity-path:$FIXTURES/bin" BZR_CONFIG="$CALLER_CONFIG" \
      BZR_COMPARE_BIN="$newline_name" BZR_FUNC_PORT=1234 BZR_BZ_VERSION="$version" \
      bash "$RUNNER/$entry"
  ) >"$FIXTURES/out" 2>"$FIXTURES/err"
  cmp "$FIXTURE_CAPTURE_DIR/executed-binary" "$FIXTURE_CAPTURE_DIR/bound-binary"
  cmp "$newline_binary" "$FIXTURE_CAPTURE_DIR/phase-bytes"
  if [[ $version == rhbz ]]; then
    cmp "$FIXTURES/expected-newline-binary" "$FIXTURE_CAPTURE_DIR/bound-binary"
    grep -Fq "RHBZ binary SHA-256: $newline_checksum" "$FIXTURES/out"
  fi
done
printf 'Newline-suffixed executable names retain their full identity.\n'
for entry in run-compare.sh run-rhbz-compare.sh; do
  status=0
  version=bz53
  [[ $entry != run-rhbz-compare.sh ]] || version=rhbz
  PATH="$FIXTURES/bin" BZR_COMPARE_BIN=missing-comparison-executable BZR_FUNC_PORT=1234 \
    BZR_BZ_VERSION="$version" \
    bash "$RUNNER/$entry" >"$FIXTURES/out" 2>"$FIXTURES/err" || status=$?
  [[ $status -eq 1 ]]
  grep -Fq 'executable not found on PATH: missing-comparison-executable' "$FIXTURES/err"
  grep -Fq 'Use an executable pathname or put it on PATH.' "$FIXTURES/err"
done

rm "$FIXTURE_CAPTURE_DIR/phase-ran"
status=0
PATH="$FIXTURES/bin" CHECKSUM_FAILURE=1 BZR_CONFIG="$CALLER_CONFIG" \
  BZR_COMPARE_BIN="$BZR_BIN" BZR_FUNC_PORT=1234 BZR_BZ_VERSION=rhbz \
  bash "$RUNNER/run-rhbz-compare.sh" >"$FIXTURES/out" 2>"$FIXTURES/err" || status=$?
[[ $status -eq 42 && ! -e $FIXTURE_CAPTURE_DIR/phase-ran ]]
if grep -Fq 'RHBZ binary SHA-256:' "$FIXTURES/out"; then
  printf 'RHBZ provenance accepted a failed checksum command\n' >&2
  exit 1
fi
printf 'RHBZ shasum-only provenance and checksum failure passed.\n'

status=0
PATH="$FIXTURES/bin" CHECKSUM_FAILURE=1 FIXTURE_CLEANUP_FAILURE=1 \
  BZR_COMPARE_BIN="$BZR_BIN" BZR_FUNC_PORT=1234 BZR_BZ_VERSION=rhbz \
  bash "$RUNNER/run-rhbz-compare.sh" >"$FIXTURES/out" 2>"$FIXTURES/err" || status=$?
[[ $status -eq 42 && ! -e $FIXTURE_CAPTURE_DIR/phase-ran ]] || {
  printf 'RHBZ cleanup replaced primary checksum status: %s\n' "$status" >&2
  exit 1
}
printf 'RHBZ primary checksum status survives a cleanup failure.\n'

status=0
PATH="$FIXTURES/bin" FIXTURE_CLEANUP_FAILURE=1 \
  BZR_COMPARE_BIN="$BZR_BIN" BZR_FUNC_PORT=1234 BZR_BZ_VERSION=rhbz \
  bash "$RUNNER/run-rhbz-compare.sh" >"$FIXTURES/out" 2>"$FIXTURES/err" || status=$?
[[ $status -eq 1 && -e $FIXTURE_CAPTURE_DIR/phase-ran ]]
printf 'RHBZ cleanup failure after successful hashing remains a failure.\n'

status=0
PATH="$FIXTURES/bin" CHECKSUM_FAILURE=1 FIXTURE_REMOVE_FAILURE=1 \
  BZR_COMPARE_BIN="$BZR_BIN" BZR_FUNC_PORT=1234 BZR_BZ_VERSION=rhbz \
  bash "$RUNNER/run-rhbz-compare.sh" >"$FIXTURES/out" 2>"$FIXTURES/err" || status=$?
[[ $status -eq 42 ]] || {
  printf 'RHBZ removal replaced primary checksum status: %s\n' "$status" >&2
  exit 1
}
status=0
PATH="$FIXTURES/bin" FIXTURE_REMOVE_FAILURE=1 \
  BZR_COMPARE_BIN="$BZR_BIN" BZR_FUNC_PORT=1234 BZR_BZ_VERSION=rhbz \
  bash "$RUNNER/run-rhbz-compare.sh" >"$FIXTURES/out" 2>"$FIXTURES/err" || status=$?
[[ $status -eq 1 ]]
printf 'RHBZ removal failure preserves a primary error and fails a successful run.\n'

# run-compare.sh reclaims its container on every exit it owns (ADR 0246).
expect_stock() { # LABEL STATUS STOPS [NAME=VALUE...]
  local label=$1 expected=$2 stops=$3 status=0
  shift 3
  : >"$FIXTURE_CAPTURE_DIR/lifecycle"
  env PATH="$FIXTURES/bin" XDG_CONFIG_HOME="$FIXTURES/caller-xdg" \
    BZR_CONFIG="$CALLER_CONFIG" BZR_COMPARE_BIN="$BZR_BIN" BZR_FUNC_PORT=1234 \
    BZR_BZ_VERSION=bz53 "$@" \
    bash "$RUNNER/run-compare.sh" >"$FIXTURES/out" 2>"$FIXTURES/err" || status=$?
  if [[ $stops == 1 ]]; then
    printf 'bz53 stop %s\n' "$FIXTURES/caller-xdg" >"$FIXTURES/expected-lifecycle"
  else
    : >"$FIXTURES/expected-lifecycle"
  fi
  if [[ $status != "$expected" ]] ||
    ! cmp "$FIXTURES/expected-lifecycle" "$FIXTURE_CAPTURE_DIR/lifecycle"; then
    printf 'container reclaim: %s: expected status %s, got %s\n' "$label" "$expected" "$status" >&2
    cat "$FIXTURES/out" "$FIXTURES/err" >&2
    exit 1
  fi
}
mkdir "$FIXTURES/caller-xdg" "$FIXTURES/caller-directory"
expect_stock 'passing run' 0 1
expect_stock 'kept container' 0 0 BZR_FUNC_KEEP=1
expect_stock 'missing executable' 1 1 BZR_COMPARE_BIN=missing-comparison-executable \
  COMPARE_ROOT="$FIXTURES/caller-directory" _compare_private_stage="$FIXTURES/caller-directory"
[[ -d $FIXTURES/caller-directory ]] || {
  echo 'an early exit deleted a directory named by the caller' >&2
  exit 1
}
expect_stock 'missing executable, kept container' 1 0 \
  BZR_COMPARE_BIN=missing-comparison-executable BZR_FUNC_KEEP=1
expect_stock 'another comparison is active' 1 0 FIXTURE_FOREIGN_SIDECAR=1
expect_stock 'refused stop fails a passing run' 1 1 FIXTURE_STOP_FAILURE=7
expect_stock 'sidecar cleanup failure still stops the container' 1 1 FIXTURE_CLEANUP_FAILURE=1
cp "$RUNNER/compare/00-products.sh" "$FIXTURES/passing-phase"
printf 'exit 42\n' >"$RUNNER/compare/00-products.sh"
expect_stock 'failing run' 42 1
expect_stock 'refused stop keeps the first failure' 42 1 FIXTURE_STOP_FAILURE=7
cp "$FIXTURES/passing-phase" "$RUNNER/compare/00-products.sh"
printf 'Stock comparison reclaims its container after success and failure.\n'
