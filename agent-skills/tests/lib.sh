#!/bin/sh
# Shared assert helpers for bzr-skill tests. Source this; do not execute.
# Each assert prints PASS/FAIL and increments counters in the sourcing shell.
set -eu

TESTS_RUN=0
TESTS_FAILED=0

_pass() {
  TESTS_RUN=$((TESTS_RUN + 1))
  printf '  ok   - %s\n' "$1"
}

_fail() {
  TESTS_RUN=$((TESTS_RUN + 1))
  TESTS_FAILED=$((TESTS_FAILED + 1))
  printf '  FAIL - %s\n' "$1"
  [ -n "${2:-}" ] && printf '         %s\n' "$2"
}

# assert_eq <name> <expected> <actual>
assert_eq() {
  if [ "$2" = "$3" ]; then _pass "$1"; else _fail "$1" "expected [$2] got [$3]"; fi
}

# assert_contains <name> <haystack> <needle>
assert_contains() {
  case "$2" in
  *"$3"*) _pass "$1" ;;
  *) _fail "$1" "[$2] does not contain [$3]" ;;
  esac
}

# assert_not_contains <name> <haystack> <needle>
assert_not_contains() {
  case "$2" in
  *"$3"*) _fail "$1" "[$2] unexpectedly contains [$3]" ;;
  *) _pass "$1" ;;
  esac
}

# assert_file <name> <path>  -- passes if a regular file exists
assert_file() {
  if [ -f "$2" ]; then _pass "$1"; else _fail "$1" "no file at $2"; fi
}

# assert_no_path <name> <path> -- passes if nothing exists at path
assert_no_path() {
  if [ -e "$2" ] || [ -L "$2" ]; then _fail "$1" "unexpected path $2"; else _pass "$1"; fi
}

# report; call at end of a test file. Exits non-zero if any failed.
report() {
  printf '%s: %d run, %d failed\n' "${1:-tests}" "$TESTS_RUN" "$TESTS_FAILED"
  [ "$TESTS_FAILED" -eq 0 ]
}

# The filename is the payload skill. Rust also accepts rust-only/ records,
# whose source fields fall outside the standalone printable ASCII subset.
test_sentinel_replacement() (
  checkout=$(mktemp -d "${TMPDIR:-/tmp}/sentinel.XXXXXXXX")
  trap 'rm -r "$checkout"' EXIT
  unset BZR_SKILL_REF BZR_SKILL_TARBALL_URL
  fixtures="$HERE/fixtures/sentinels"
  dest="$checkout/project/.agents/skills"
  mkdir "$checkout/agent-skills"
  cp "$HERE/../VERSION" "$HERE/../install.$1" "$checkout/agent-skills/"
  for marker in "$fixtures"/*/*; do
    name=${marker##*/}
    mkdir -p "$checkout/content/skills/$name" "$dest/$name"
    printf 'new\n' >"$checkout/content/skills/$name/SKILL.md"
    printf 'old\n' >"$dest/$name/SKILL.md"
    cp "$marker" "$dest/$name/.bzr-skill-managed"
  done

  export BZR_SKILL_DEST_ROOT="$checkout/project"
  case "$1" in
  sh)
    set -- sh "$checkout/agent-skills/install.sh" --agent standard
    force=--force
    ;;
  ps1)
    set -- pwsh -NoProfile -File "$checkout/agent-skills/install.ps1" -Agent standard
    force=-Force
    ;;
  esac
  rc=0
  "$@" >"$checkout/output" 2>&1 || rc=$?
  assert_eq "mixed replacement reports refusals" 1 "$rc"
  for marker in "$fixtures"/*/*; do
    name=${marker##*/}
    case "$marker" in
    "$fixtures"/valid/*) expected=new ;;
    *)
      expected=old
      if ! cmp "$marker" "$dest/$name/.bzr-skill-managed"; then
        _fail "refusal preserves $name marker" "marker bytes changed"
      fi
      ;;
    esac
    assert_eq "$name replacement" "$expected" "$(cat "$dest/$name/SKILL.md")"
  done

  "$@" "$force" >"$checkout/output" 2>&1 || {
    cat "$checkout/output" >&2
    exit 1
  }
  for marker in "$fixtures"/*/*; do
    name=${marker##*/}
    assert_eq "$force replaces $name" new "$(cat "$dest/$name/SKILL.md")"
  done
  report "sentinel replacement"
)

plant_sentinel() {
  mkdir -p "$1"
  printf 'payload\n' >"$1/SKILL.md"
  cp "$HERE/fixtures/sentinels/$2" "$1/.bzr-skill-managed"
}

plant_discovery_skills() {
  plant_sentinel "$1/bzr-zeta" valid/bzr-zeta
  plant_sentinel "$2/bzr-eta" valid/bzr-eta
  plant_sentinel "$2/bzr-zeta" invalid/bzr-zero
  for fixture in "$HERE/fixtures/sentinels/invalid/"* "$HERE/fixtures/sentinels/rust-only/"*; do
    plant_sentinel "$1/${fixture##*/}" "${fixture#"$HERE/fixtures/sentinels/"}"
  done
}
