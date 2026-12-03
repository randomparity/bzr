#!/bin/bash
# SHA-256 policy for host-side comparison fixtures and provenance.
set -euo pipefail

comparison_sha256_tool() {
  local tool resolved
  for tool in sha256sum shasum; do
    resolved=$(type -P -- "$tool" && printf .) || continue
    resolved=${resolved%$'\n.'}
    if [[ -f $resolved && -x $resolved ]]; then
      printf '%s\n' "$resolved"
      return 0
    fi
  done
  printf '%s\n' 'ERROR: comparison requires sha256sum or shasum.' \
    'Install coreutils or Perl Digest::SHA, then retry.' >&2
  return 1
}

comparison_sha256() {
  local LC_ALL=C tool output status
  local stdin_record=$'^([0-9a-f]{64}) [ *]-\n$'
  local -a digest_command pipeline_status
  if [[ ! -f $1 ]]; then
    printf '%s\n' "ERROR: comparison SHA-256 requires a regular file: $1" \
      'Select a file and retry.' >&2
    return 1
  fi
  tool=$(comparison_sha256_tool) || return $?
  digest_command=("$tool")
  [[ ${tool##*/} != shasum ]] || digest_command+=(-a 256)
  if output=$(
    "${digest_command[@]}" <"$1" | command tr '\000' '?'
    pipeline_status=("${PIPESTATUS[@]}")
    [[ ${pipeline_status[0]} -eq 0 ]] || exit "${pipeline_status[0]}"
    [[ ${pipeline_status[1]} -eq 0 ]] || exit "${pipeline_status[1]}"
    printf .
  ); then
    output=${output%.}
  else
    status=$?
    printf 'ERROR: %s failed hashing %s (exit %s).\n' "$tool" "$1" "$status" >&2
    return "$status"
  fi
  if [[ ${#output} -ne 68 || ! $output =~ $stdin_record ]]; then
    printf 'ERROR: %s returned an invalid SHA-256 digest for %s.\n' "$tool" "$1" >&2
    return 1
  fi
  printf '%s\n' "${BASH_REMATCH[1]}"
}
