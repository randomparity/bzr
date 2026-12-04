# shellcheck shell=bash
# Shared semantic ID rules for the static guard and the functional runners.

# shellcheck disable=SC2034 # Used by the sourcing scripts.
FUNCTIONAL_TEST_PHASE_PATTERN='[0-9]{2}[a-z]?-[a-z0-9]+(-[a-z0-9]+)*'
# shellcheck disable=SC2034 # Used by the sourcing scripts.
FUNCTIONAL_TEST_SLUG_PATTERN='[a-z0-9]+(-[a-z0-9]+)*'

# Set the caller's output variable without starting a subshell.
format_functional_test_id() {
  local output=$1 prefix=$2 phase=$3 slug=$4
  printf -v "$output" '%s' "${prefix:+$prefix/}$phase/$slug"
}

functional_test_id_seen() {
  [[ $1 == *$'\n'"$2"$'\n'* ]]
}
