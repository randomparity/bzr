#!/bin/sh
# Compare the manifest with top-level commands and direct verbs from bzr help.
# Missing or extra command paths are errors in either direction. Every manifest
# command must also appear as "bzr [--flag [value]] <command>" in the reference.
# Usage: drift-check.sh [MANIFEST [REFERENCE]]   env: BZR_BIN overrides the bzr
# binary path. REFERENCE defaults to commands.md beside MANIFEST.
set -efu

# shellcheck disable=SC1007  # CDPATH= is a per-command env var, not an assignment
HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
MANIFEST="${1:-$HERE/../../content/skills/bzr-reference/reference/commands.yml}"
REFERENCE="${2:-$(dirname -- "$MANIFEST")/commands.md}"
BZR="${BZR_BIN:-bzr}"

if ! command -v "$BZR" >/dev/null 2>&1; then
  if [ -n "${BZR_BIN:-}" ]; then
    printf 'drift-check: ERROR BZR_BIN set to "%s" but it is not an executable\n' "$BZR" >&2
    exit 1
  fi
  printf 'drift-check: SKIPPED (no binary): BZR_BIN unset and bzr not on PATH\n'
  exit 0
fi

# Clap indents command names by two spaces and wraps descriptions farther in.
commands_from_help() {
  if ! help=$("$BZR" "$@" --help); then
    printf 'drift-check: ERROR cannot read bzr%s --help\n' "${*:+ $*}" >&2
    return 1
  fi
  printf '%s\n' "$help" | awk '
    /^Commands:$/ { commands = 1; next }
    commands && /^[^[:space:]]/ { exit }
    commands && /^  [^[:space:]]/ && $1 != "help" { print $1 }
  '
}

groups=$(commands_from_help) || exit 1
if [ -z "$groups" ]; then
  printf 'drift-check: ERROR bzr --help listed no commands\n' >&2
  exit 1
fi

inventory=$(
  for group in $groups; do
    printf '%s\n' "$group"
    verbs=$(commands_from_help "$group") || exit 1
    for verb in $verbs; do printf '%s %s\n' "$group" "$verb"; done
  done
) || exit 1

if [ ! -f "$REFERENCE" ] || [ ! -r "$REFERENCE" ]; then
  printf 'drift-check: ERROR cannot read reference %s\n' "$REFERENCE" >&2
  exit 1
fi

BZR_HELP_INVENTORY=$inventory BZR_REFERENCE=$(cat -- "$REFERENCE") awk '
  BEGIN {
    count = split(ENVIRON["BZR_HELP_INVENTORY"], paths, "\n")
    for (i = 1; i <= count; i++) actual[paths[i]] = 1
    lines = split(ENVIRON["BZR_REFERENCE"], reference, "\n")
  }
  function referenced(path,    pattern, i) {
    pattern = path
    gsub(/ /, " +", pattern)
    pattern = "(^|[^[:alnum:]_-])bzr( +--[a-z-]+( +[^ -][^ ]*)?)* +" pattern "($|[^[:alnum:]-])"
    for (i = 1; i <= lines; i++) if (reference[i] ~ pattern) return 1
    return 0
  }
  function require(path) {
    if (referenced(path)) return
    printf "drift-check: ERROR manifest command \"%s\" missing from reference\n", path
    failed = 1
  }
  function check(path) {
    documented[path] = 1
    if (!(path in actual)) {
      printf "drift-check: ERROR documented command \"%s\" not in bzr surface\n", path
      failed = 1
    }
  }
  /^[[:space:]]*(#|$)/ { next }
  /^[[:blank:]]*[^[:space:]:]+[[:blank:]]*:/ {
    sub(/\r$/, "")
    sub(/:/, " ")
    check($1)
    for (i = 2; i <= NF; i++) {
      check($1 " " $i)
      require($1 " " $i)
    }
    if (NF == 1) require($1)
    next
  }
  {
    printf "drift-check: ERROR invalid manifest entry on line %d: %s\n", NR, $0
    failed = 1
  }
  END {
    for (i = 1; i <= count; i++) {
      if (paths[i] in documented) continue
      printf "drift-check: ERROR bzr command \"%s\" not documented\n", paths[i]
      failed = 1
    }
    exit failed
  }
' <"$MANIFEST" >&2
