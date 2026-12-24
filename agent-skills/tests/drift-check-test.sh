#!/bin/sh
set -eu
# shellcheck disable=SC1007  # CDPATH= is a per-command env var, not an assignment
HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
# shellcheck disable=SC1091  # lib.sh path is dynamic; resolved at runtime
. "$HERE/lib.sh"
DRIFT="$HERE/drift-check.sh"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
unset DRIFT_SCHEMA_NAME DRIFT_FAIL_PROBE

# Fake bzr with a command group, a standalone command, and clap's generated help.
cat >"$WORK/bzr" <<'EOF'
#!/bin/sh
[ "${DRIFT_FAIL_PROBE:-}" != "$1" ] || exit 7
case "$1" in
--help) cat <<H
Commands:
  bug     Operate on bugs
  ${DRIFT_SCHEMA_NAME:-schema}  Show a published schema
  help    Show help

Options:
  --help  Show help
H
;;
bug) cat <<H
Commands:
  list  List bugs
        this wrapped text continues the description.
  view  View a bug
  2fa   Manage two-factor authentication
  help  Show help
H
;;
schema | 2fa) printf 'Options:\n  --help  Show help\n' ;;
*) exit 2 ;;
esac
EOF
chmod +x "$WORK/bzr"

# Reference naming every command path the manifest cases use.
# shellcheck disable=SC2016  # literal Markdown backticks, nothing to expand
FULL_REFERENCE='- `bzr bug list` / `bzr bug view` / `bzr bug 2fa` / `bzr bug invented`
- `bzr schema` / `bzr 2fa` / `bzr invented`
'
printf '%s' "$FULL_REFERENCE" >"$WORK/commands.md"

check_manifest() {
  printf '%b' "$1" >"$WORK/commands.yml"
  out=$(DRIFT_SCHEMA_NAME="${2:-schema}" BZR_BIN="$WORK/bzr" \
    "$DRIFT" "$WORK/commands.yml" 2>&1) && rc=0 || rc=$?
}

check_manifest 'bug: list view 2fa\nschema:\n'
assert_eq "matching manifest exits 0" "0" "$rc"

check_manifest 'bug: list view 2fa invented\nschema:\n'
assert_eq "invented verb fails" "1" "$rc"
assert_contains "invented verb is named" "$out" 'documented command "bug invented"'

check_manifest 'bug: list 2fa\nschema:\n'
assert_eq "missing verb fails" "1" "$rc"
assert_contains "missing verb is named" "$out" 'bzr command "bug view"'

check_manifest 'bug: list view\nschema:\n'
assert_eq "missing digit-leading verb fails" "1" "$rc"
assert_contains "digit-leading verb is named" "$out" 'bzr command "bug 2fa"'

check_manifest 'bug: list view 2fa\n'
assert_eq "missing group without verbs fails" "1" "$rc"
assert_contains "missing group is named" "$out" 'bzr command "schema"'

check_manifest 'bug: list view 2fa\nschema:\ninvented:\n'
assert_eq "invented group without verbs fails" "1" "$rc"
assert_contains "invented group is named" "$out" 'documented command "invented"'

check_manifest 'bug: list view 2fa\n2fa:\n' 2fa
assert_eq "documented digit-leading group matches" "0" "$rc"

check_manifest 'bug: list view 2fa\n' 2fa
assert_eq "missing digit-leading group fails" "1" "$rc"
assert_contains "digit-leading group is named" "$out" 'bzr command "2fa"'

# The reference beside the manifest must name every manifest command.
check_reference() {
  printf '%s\n' "$1" >"$WORK/commands.md"
  check_manifest 'bug: list view 2fa\nschema:\n'
}

check_reference 'bzr bug list; bzr bug 2fa; bzr schema'
assert_eq "verb missing from reference fails" "1" "$rc"
assert_contains "unreferenced verb is named" "$out" '"bug view" missing from reference'

check_reference 'bzr bug list; bzr bug view; bzr bug 2fa'
assert_eq "verbless command missing from reference fails" "1" "$rc"
assert_contains "unreferenced command is named" "$out" '"schema" missing from reference'

check_reference 'bzr bug list-all; bzr bug view; bzr bug 2fa; bzr schema'
assert_eq "longer word does not cover a shorter verb" "1" "$rc"
assert_contains "shadowed verb is named" "$out" '"bug list" missing from reference'

check_reference 'bzr --server my-bz bug list; bzr --json bug view; bzr bug 2fa; bzr schema'
assert_eq "global flags before the group are accepted" "0" "$rc"

rm "$WORK/commands.md"
check_manifest 'bug: list view 2fa\nschema:\n'
assert_eq "unreadable reference fails" "1" "$rc"
assert_contains "unreadable reference is named" "$out" 'cannot read reference'
printf '%s' "$FULL_REFERENCE" >"$WORK/commands.md"

printf 'bug: list view 2fa\nschema:\n' >"$WORK/commands.yml"
out=$(DRIFT_FAIL_PROBE=--help BZR_BIN="$WORK/bzr" "$DRIFT" "$WORK/commands.yml" 2>&1) && rc=0 || rc=$?
assert_eq "failed root help probe fails" "1" "$rc"
assert_contains "failed root help invocation is named" "$out" 'bzr --help'

out=$(DRIFT_FAIL_PROBE=schema BZR_BIN="$WORK/bzr" "$DRIFT" "$WORK/commands.yml" 2>&1) && rc=0 || rc=$?
assert_eq "failed standalone help probe fails" "1" "$rc"
assert_contains "failed standalone help invocation is named" "$out" 'bzr schema --help'

# BZR_BIN set but unresolvable -> fail closed (non-zero), names BZR_BIN.
out=$(BZR_BIN="$WORK/nope" "$DRIFT" "$WORK/commands.yml" 2>&1) && rc=0 || rc=$?
assert_eq "set-but-missing BZR_BIN fails closed" "1" "$rc"
assert_contains "fail-closed names BZR_BIN" "$out" "BZR_BIN"

# BZR_BIN unset and bzr not on PATH -> legitimate skip, exit 0, visible notice.
# Build a tool dir with the coreutils drift-check needs but no bzr, then run with
# only that on PATH. Explicitly unset BZR_BIN in the subshell so the arm is
# deterministic even when the suite is run with BZR_BIN exported (CI / run.sh).
mkdir -p "$WORK/toolbin"
for t in dirname awk tr cat sh; do
  p=$(command -v "$t" 2>/dev/null) && ln -sf "$p" "$WORK/toolbin/$t"
done
out=$(
  unset BZR_BIN
  PATH="$WORK/toolbin" "$DRIFT" "$WORK/commands.yml" 2>&1
) && rc=0 || rc=$?
assert_eq "unset BZR_BIN + no PATH bzr skips" "0" "$rc"
assert_contains "skip notice printed" "$out" "SKIPPED"

report "drift-check-test"
