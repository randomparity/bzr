#!/bin/bash
# SHA-256 policy for host-side comparison fixtures and provenance.
set -euo pipefail

comparison_sha256_tool() {
  if command -v sha256sum >/dev/null 2>&1; then
    printf 'sha256sum\n'
  elif command -v shasum >/dev/null 2>&1; then
    printf 'shasum\n'
  else
    printf '%s\n' 'ERROR: comparison requires sha256sum or shasum.' \
      'Install coreutils or Perl Digest::SHA, then retry.' >&2
    return 1
  fi
}

comparison_sha256() {
  local tool output status
  local -a digest_command
  tool=$(comparison_sha256_tool) || return $?
  digest_command=("$tool")
  [[ $tool != shasum ]] || digest_command+=(-a 256)
  if output=$("${digest_command[@]}" <"$1"); then
    output=${output%% *}
  else
    status=$?
    printf 'ERROR: %s failed hashing %s (exit %s).\n' "$tool" "$1" "$status" >&2
    return "$status"
  fi
  if [[ ! $output =~ ^[0-9a-f]{64}$ ]]; then
    printf 'ERROR: %s returned an invalid SHA-256 digest for %s.\n' "$tool" "$1" >&2
    return 1
  fi
  printf '%s\n' "$output"
}
