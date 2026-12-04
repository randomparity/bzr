#!/bin/bash
# Sourced by both runners. Preserve each caller’s shell options.

comparison_select_executable() {
  local path_record
  BZR_BIN="${BZR_COMPARE_BIN:-$1/target/release/bzr}"
  if [[ $BZR_BIN != */* ]]; then
    if ! path_record=$(type -P -- "$BZR_BIN" && printf .); then
      printf 'ERROR: bzr comparison executable not found on PATH: %s\n' "$BZR_BIN" >&2
      printf 'Use an executable pathname or put it on PATH.\n' >&2
      return 1
    fi
    BZR_BIN=${path_record%$'\n.'}
  fi
  [[ $BZR_BIN == /* ]] || BZR_BIN="$PWD/$BZR_BIN"
  if [[ ! -f $BZR_BIN || ! -x $BZR_BIN ]]; then
    printf 'ERROR: bzr comparison binary is not executable: %s\n' "$BZR_BIN" >&2
    return 1
  fi
}

if [[ ${BASH_SOURCE[0]} == "$0" ]]; then
  set -euo pipefail
  comparison_select_executable "$(cd "$(dirname "$0")/../.." && pwd)"
fi
