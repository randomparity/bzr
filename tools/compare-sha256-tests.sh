#!/usr/bin/env bash
# Isolate comparison checksum availability and execution from the host PATH.
set -euo pipefail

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

NATIVE_TOOL=$(comparison_sha256_tool)
NATIVE=$(fixture_tool_path "$NATIVE_TOOL")
MAKE=$(fixture_tool_path make)
FIXTURES=$(mktemp -d)
trap 'rm -r "$FIXTURES"' EXIT
EXPECTED=ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad
printf abc >"$FIXTURES/input file"
printf abcd >"$FIXTURES/different"

write_tool() {
  local directory=$1 tool=$2
  mkdir -p "$directory"
  [[ -e $directory/tr ]] || ln -s "$(fixture_tool_path tr)" "$directory/tr"
  {
    printf '#!/bin/bash\nset -euo pipefail\n'
    if [[ $tool == shasum ]]; then
      printf '[[ $* == "-a 256" ]] || exit 99\n'
    else
      printf '[[ $# -eq 0 ]] || exit 99\n'
    fi
    printf 'exec %q' "$NATIVE"
    [[ ${NATIVE##*/} != shasum ]] || printf ' -a 256'
    printf '\n'
  } >"$directory/$tool"
  chmod +x "$directory/$tool"
}

expect_failure() {
  local directory=$1 expected=$2 status=0
  PATH="$directory" comparison_sha256 "$FIXTURES/input file" \
    >"$FIXTURES/out" 2>"$FIXTURES/err" || status=$?
  [[ $status -eq $expected && ! -s $FIXTURES/out && -s $FIXTURES/err ]] || {
    printf 'expected checksum failure %s, got %s\n' "$expected" "$status" >&2
    return 1
  }
}

for tool in sha256sum shasum; do
  directory="$FIXTURES/$tool"
  write_tool "$directory" "$tool"
  actual=$(PATH="$directory" comparison_sha256 "$FIXTURES/input file")
  [[ $actual == "$EXPECTED" ]]
  different=$(PATH="$directory" comparison_sha256 "$FIXTURES/different")
  [[ $actual != "$different" ]]
  ln -s /bin/bash "$directory/bash"
  PATH="$directory" "$MAKE" -s -C "$ROOT" ensure-checksum-prereq
  printf '#!/bin/bash\nprintf "%%064d  -\\n" 0\nexit 42\n' >"$directory/$tool"
  expect_failure "$directory" 42
  printf '#!/bin/bash\nprintf "invalid  -\\n"\n' >"$directory/$tool"
  expect_failure "$directory" 1
  printf '#!/bin/bash\nexit 0\n' >"$directory/$tool"
  expect_failure "$directory" 1
  printf '#!/bin/bash\nprintf "%%064d  -\\n\\0" 0\n' >"$directory/$tool"
  expect_failure "$directory" 1
  printf 'checksum %s-only: digest, unequal bytes, setup, failures passed\n' "$tool"
done

# Use the same tr through relative and absolute PATH entries. Each write_tool
# call installs a fresh link that the checksum filter uses from a different cwd.
for mode in relative absolute; do
  (
    cd "$FIXTURES"
    lookup=sha256sum
    [[ $mode == relative ]] || lookup="$FIXTURES/$lookup"
    directory="$FIXTURES/$mode-tr"
    PATH="$lookup:/usr/bin:/bin" write_tool "$directory" sha256sum
    cd "$ROOT"
    [[ $(PATH="$directory" comparison_sha256 "$FIXTURES/input file") == "$EXPECTED" ]]
  )
done

# A function is a callable name, even when the current directory has a file
# with the same name. Preserve that lookup result for make and symlink setup.
(
  cd "$FIXTURES/sha256sum"
  # shellcheck disable=SC2329 # Lookup inspects this function without calling it.
  tr() { :; }
  export -f tr
  [[ $(fixture_tool_path tr) == tr ]]
)
write_tool "$FIXTURES/both" sha256sum
printf '#!/bin/bash\nexit 99\n' >"$FIXTURES/both/shasum"
chmod +x "$FIXTURES/both/shasum"
[[ $(PATH="$FIXTURES/both" comparison_sha256 "$FIXTURES/input file") == "$EXPECTED" ]]
printf '#!/bin/bash\nexit 42\n' >"$FIXTURES/both/sha256sum"
write_tool "$FIXTURES/both" shasum
expect_failure "$FIXTURES/both" 42
(
  set +o pipefail
  expect_failure "$FIXTURES/both" 42
)
mkdir -p "$FIXTURES/filter-failure"
printf '#!/bin/bash\n/bin/cat >/dev/null\nexit 43\n' >"$FIXTURES/filter-failure/tr"
chmod +x "$FIXTURES/filter-failure/tr"
write_tool "$FIXTURES/filter-failure" sha256sum
expect_failure "$FIXTURES/filter-failure" 43
printf '#!/bin/bash\nexit 42\n' >"$FIXTURES/filter-failure/sha256sum"
expect_failure "$FIXTURES/filter-failure" 42
mkdir -p "$FIXTURES/neither"
ln -s /bin/bash "$FIXTURES/neither/bash"
# Exported stale wrappers must be ignored rather than invoked by discovery.
# shellcheck disable=SC2329
sha256sum() { return 0; }
# shellcheck disable=SC2329
shasum() { return 0; }
export -f sha256sum shasum
if PATH="$FIXTURES/neither" comparison_sha256_tool >"$FIXTURES/out" 2>"$FIXTURES/err"; then
  printf 'checksum functions satisfied the executable prerequisite\n' >&2
  exit 1
fi
expect_failure "$FIXTURES/neither" 1
grep -Fq sha256sum "$FIXTURES/err"
grep -Fq shasum "$FIXTURES/err"
if PATH="$FIXTURES/neither" "$MAKE" -s -C "$ROOT" ensure-checksum-prereq \
  >"$FIXTURES/out" 2>"$FIXTURES/err"; then
  printf 'setup accepted missing checksum tools\n' >&2
  exit 1
fi
grep -Fq sha256sum "$FIXTURES/err"
grep -Fq shasum "$FIXTURES/err"
write_tool "$FIXTURES/function-shadow" shasum
[[ $(PATH="$FIXTURES/function-shadow" comparison_sha256 "$FIXTURES/input file") == "$EXPECTED" ]]
unset -f sha256sum shasum
status=0
PATH="$FIXTURES/both" comparison_sha256 "$FIXTURES/missing" \
  >"$FIXTURES/out" 2>"$FIXTURES/err" || status=$?
[[ $status -ne 0 && ! -s $FIXTURES/out ]]
grep -Fq "$FIXTURES/missing" "$FIXTURES/err"
mkdir -p "$FIXTURES/non-executable"
printf '#!/bin/bash\nexit 0\n' >"$FIXTURES/non-executable/sha256sum"
chmod 644 "$FIXTURES/non-executable/sha256sum"
expect_failure "$FIXTURES/non-executable" 1
write_tool "$FIXTURES/non-executable" shasum
[[ $(PATH="$FIXTURES/non-executable" comparison_sha256 "$FIXTURES/input file") == "$EXPECTED" ]]
ln -s "$(fixture_tool_path dirname)" "$FIXTURES/neither/dirname"
printf '#!/bin/bash\nexit 0\n' >"$FIXTURES/neither/jq"
chmod +x "$FIXTURES/neither/jq"
for fixture in compare-sha256-tests.sh compare-config-isolation-tests.sh; do
  if PATH="$FIXTURES/neither" /bin/bash "$ROOT/tools/$fixture" \
    >"$FIXTURES/out" 2>"$FIXTURES/err"; then
    printf '%s accepted missing checksum tools\n' "$fixture" >&2
    exit 1
  fi
  grep -Fq sha256sum "$FIXTURES/err"
  grep -Fq shasum "$FIXTURES/err"
done
mkdir -p "$FIXTURES/directory-tool"
ln -s "$(fixture_tool_path tr)" "$FIXTURES/directory-tool/tr"
printf '#!/bin/bash\nprintf "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  -\\n"\n' \
  >"$FIXTURES/directory-tool/shasum"
chmod +x "$FIXTURES/directory-tool/shasum"
status=0
PATH="$FIXTURES/directory-tool" comparison_sha256 "$FIXTURES" \
  >"$FIXTURES/out" 2>"$FIXTURES/err" || status=$?
[[ $status -ne 0 && ! -s $FIXTURES/out ]] || {
  printf 'directory input was accepted as a digest\n' >&2
  exit 1
}
grep -Fq "$FIXTURES" "$FIXTURES/err"
for tool in sha256sum shasum; do
  directory="$FIXTURES/multiple-$tool"
  mkdir -p "$directory"
  [[ -e $directory/tr ]] || ln -s "$(fixture_tool_path tr)" "$directory/tr"
  {
    printf '#!/bin/bash\nset -euo pipefail\n'
    printf '%q' "$NATIVE"
    [[ ${NATIVE##*/} != shasum ]] || printf ' -a 256'
    printf ' </dev/null\nexec %q' "$NATIVE"
    [[ ${NATIVE##*/} != shasum ]] || printf ' -a 256'
    printf '\n'
  } >"$directory/$tool"
  chmod +x "$directory/$tool"
  expect_failure "$directory" 1
done
ln -s /bin/bash "$FIXTURES/non-executable/bash"
quoted_checkout="$FIXTURES"'/checkout "quoted"'
mkdir -p "$quoted_checkout/tests/functional"
cp "$ROOT/Makefile" "$quoted_checkout/"
cp "$ROOT/tests/functional/compare-sha256.sh" "$quoted_checkout/tests/functional/"
PATH="$FIXTURES/non-executable" "$MAKE" -s -C "$quoted_checkout" ensure-checksum-prereq
printf 'Comparison SHA-256 matrix passed.\n'
