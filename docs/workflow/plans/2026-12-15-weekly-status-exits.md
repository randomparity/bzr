# Weekly validation exits for #1264

Restore the documented status contract at both installed call sites.
Keep status translation local to the POSIX shell recipe and publisher.
A single source fixture runs against the checkout and the installed skill using sh, jq and Python.

Expected implementation size: 75–115 changed lines (M) — two guards, fixture and phase wiring

## Global Constraints

Keep the installed POSIX sh layout, Python 3.9+ byte validator and shared jq predicates.
Keep Rust 1.89.0 and existing targets. No new dependencies, schema or public interface.
Unrelated utility statuses stay with the ADR 0145 reporting owners.

## File map

Under `content/skills/bzr-weekly-status/`, edit the comparison function in `SKILL.md`
and guard the first jq assignment in `scripts/publish-run.sh`. Add
`tests/validation-exits.sh` and call it from `tests/run.sh`.
Under `tests/functional/`, register new `phases/18g-weekly-status.sh` in `run-tests.sh`.
Preserve callers, predicates and installation paths. Remove the two raw status leaks.

## Task 1 — Exercise and fix both validation exits

### Interfaces

No task dependencies. The new test accepts a skill directory. It calls the actual
`validate_snapshot_file FILE` and `sh scripts/publish-run.sh ROOT ID STAGE`.
Phase 18c supplies the existing project installation.

### Verification

- Mode: focused-test — prohibited keys, byte checks and jq stream classification.
  Run `sh content/skills/bzr-weekly-status/tests/run.sh`. Expect 1 instead of 2 for
  prohibited keys before the fix and exit 0 from the test suite afterwards.
- Mode: focused-test — unavailable publication. Run
  `sh content/skills/bzr-weekly-status/tests/validation-exits.sh content/skills/bzr-weekly-status`.
  Expect the publisher to return 127 for absent jq and 9 for failing jq instead of 4.
  Both checks pass after the guard.
- Mode: focused-test — exercise both exits in the installed payload. Run
  `make functional-test` with Docker. Phase 18g fails on the old payload with the
  same mismatches and passes on the rebuilt binary. Use a local debug installation
  to observe the old behavior before the full run.

### Steps

1. Create the test and invoke it after the existing `HERE` assignment with
   `sh "$HERE/validation-exits.sh" "$HERE/.."`. The test owns its temporary files.

```sh
#!/bin/sh
set -eu

SKILL_ROOT=$(CDPATH='' cd -- "$1" && pwd -P)
VALIDATOR=$SKILL_ROOT/scripts/validate-json.sh
work=$(mktemp -d)
trap 'rm -r -- "$work"' EXIT
stage=$work/.staging/run
mkdir -p "$stage" "$work/bin"
snapshot=$stage/snapshot.json
printf '%s\n' '{}' >"$snapshot"
printf '%s\n' '{"bugs":{"7":{"comments":[]}}}' >"$work/prohibited.json"

sed -n '/^validate_snapshot_file() {$/,/^}$/p' "$SKILL_ROOT/SKILL.md" >"$work/recipe.sh"
# shellcheck source=/dev/null
. "$work/recipe.sh"

failures=0
check_exit() {
  expected=$1
  shift
  actual=0
  "$@" || actual=$?
  if [ "$actual" -ne "$expected" ]; then
    printf '%s: expected %s, got %s\n' "$*" "$expected" "$actual" >&2
    failures=1
  fi
}

check_exit 0 validate_snapshot_file "$snapshot"
check_exit 2 validate_snapshot_file "$work/prohibited.json"
check_exit 3 validate_snapshot_file "$work/missing.json"

for tool in sh python3 mkdir dirname find grep; do
  ln -s "$(command -v "$tool")" "$work/bin/$tool"
done
for scenario in absent failing; do
  if [ "$scenario" = failing ]; then
    printf '%s\n' '#!/bin/sh' 'exit 9' >"$work/bin/jq"
    chmod +x "$work/bin/jq"
  fi
  PATH="$work/bin" check_exit 4 sh "$SKILL_ROOT/scripts/publish-run.sh" "$work" run "$stage" \
    2>"$work/publish.err"
  grep -Fxq 'publish-run: validation unavailable' "$work/publish.err" || {
    cat "$work/publish.err" >&2
    failures=1
  }
  [ -f "$snapshot" ] && [ ! -e "$work/runs/run" ] || exit 1
done

jq() {
  if [ "$1" = --stream ]; then return "$stream_exit"; fi
  command jq "$@"
}
for stream_exit in 2 3 4 5 127; do
  case "$stream_exit" in
  2) check_exit 3 validate_snapshot_file "$snapshot" ;;
  4 | 5) check_exit 2 validate_snapshot_file "$snapshot" ;;
  *) check_exit 4 validate_snapshot_file "$snapshot" ;;
  esac
done
exit "$failures"
```

2. Add this phase and insert `18g-weekly-status` between
   `18f-project-manager-reporting` and `99-sequences` in the runner.

```bash
# 18g-weekly-status
# shellcheck shell=bash
set -euo pipefail

test_begin "installed-weekly-validation-exits" "Installed weekly validation exits"
if sh "$REPO_ROOT/content/skills/bzr-weekly-status/tests/validation-exits.sh" \
  "$FUNC_CONFIG_DIR/skills-project/.agents/skills/bzr-weekly-status"; then
  test_pass
else
  test_fail "weekly validation returned an unexpected status"
fi
```

3. Verify both red observations. Repeat the new test with the skill path produced by
   `project=$(mktemp -d) && target/debug/bzr skills install --agent standard --project "$project"`.
   Use `"$project/.agents/skills/bzr-weekly-status"` and clean up the temporary project.
4. Replace the streaming command's closing line in the recipe with

```sh
  ' -- "$1" > /dev/null || {
    case $? in
    1 | 4 | 5) return 2 ;;
    2) return 3 ;;
    *) return 4 ;;
    esac
  }
```

5. Replace the contract assignment and unavailable guard in the publisher with

```sh
if ! command -v jq >/dev/null 2>&1 ||
  ! contract="include \"report-contract\" {search: $(jq -n --arg dir "$script_dir" '$dir')};" ||
  ! jq -n "$contract true" >/dev/null 2>&1; then
  echo "publish-run: validation unavailable" >&2
  exit 4
fi
```

6. Repeat the focused checks. Require zero exits for `make skills-test` (regenerates
   the embedded skill), `make functional-test`, `make lint` and `make test`.
   Review the diff and commit the tested changes together. No persisted state needs migration.
