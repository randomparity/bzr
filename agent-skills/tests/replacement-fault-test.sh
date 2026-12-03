#!/bin/sh
# Exercise the standalone entry point with native command failures in a private copy.
set -eu
HERE=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
# shellcheck source=/dev/null
. "$HERE/lib.sh"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
sed '/^main "\$@"$/d' "$HERE/../install.sh" >"$work/installer.sh"
skill=bzr-reference
src="$work/content/$skill"
mkdir -p "$src/nested"
printf 'new payload\n' >"$src/SKILL.md"
printf 'nested bytes\n' >"$src/nested/proof"

# The sourced installer reads/writes these variables and calls the injected command functions.
# shellcheck disable=SC2154,SC2329
run_fixture() (
  # shellcheck source=/dev/null
  . "$work/installer.sh"
  unset BZR_SKILL_TARBALL_URL BZR_SKILL_REF
  export SKILL_NAMES="$skill" SKILLS_SRC="$work/content"
  export VERSION_FILE="$HERE/../VERSION" SOURCE_COMMIT_OVERRIDE=fixture

  mktemp() {
    if [ "$fault" = reservation ]; then return 1; fi
    command mktemp "$@"
  }
  cp() {
    command cp "$@" || return 1
    case "$fault" in
    copy) return 1 ;;
    missing_skill) command rm "$stage/SKILL.md" ;;
    esac
  }
  cat() {
    if [ "$fault" = stamp ] && [ "$#" -eq 0 ]; then return 1; fi
    command cat "$@"
  }
  find() {
    case "$fault:$PWD" in
    metadata:*/.agents/skills | recheck_metadata:*/aside)
      echo 'injected directory read error' >&2
      return 1
      ;;
    esac
    command find "$@"
  }
  mv() {
    printf '%s\n' "$state" >>"$log"
    case "$fault:$state" in
    both_present:detach)
      command cp -R "$1" "$2" || return 1
      return 1
      ;;
    detach:detach | new_failure:activate_new | cleanup:activate_new | \
      restore_failure:restore | activation:activate_existing | \
      restore_failure:activate_existing | restore_unknown:activate_existing)
      echo "injected $state move failure" >&2
      return 1
      ;;
    esac
    command mv "$@" || return 1
    case "$fault:$state" in
    detach_unknown:detach | new_unknown:activate_new | \
      existing_unknown:activate_existing | restore_unknown:restore)
      return 1
      ;;
    occupied:detach)
      mkdir "$target"
      printf 'occupant\n' >"$target/proof"
      ;;
    missing_aside:detach) command mv "$aside" "$dest/missing-aside" ;;
    recheck:detach | recheck_metadata:detach) command rm "$aside/$SENTINEL" ;;
    linked_aside:detach)
      command mv "$aside" "$dest/displaced"
      ln -s "$dest/missing" "$aside"
      ;;
    file_aside:detach)
      command mv "$aside" "$dest/displaced"
      printf 'foreign file\n' >"$aside"
      ;;
    esac
  }
  rm() {
    case "$2" in
    */stage | */aside)
      printf '%s\n' "$state" >>"$log"
      case "$fault:$state" in
      cleanup:clean_stage | discard:discard_aside) return 1 ;;
      esac
      ;;
    esac
    command rm "$@"
  }
  rmdir() {
    printf '%s\n' "$state" >>"$log"
    command rmdir "$@"
  }
  if [ "$fault" = foreign_scratch ]; then
    for path in "$dest/.bzr-skill.stage.$skill.$$" "$dest/.bzr-skill.old.$skill.$$"; do
      mkdir "$path"
      printf 'foreign bytes\n' >"$path/proof"
    done
  fi
  if [ "$fault" = unexpected ]; then
    # shellcheck disable=SC2034 # The sourced installer reads the operation result.
    inspect_candidate() { outcome=unexpected; }
  fi
  main --agent standard "$@"
)

exercise() {
  fault=$1
  root="$work/$fault"
  dest="$root/.agents/skills"
  target="$dest/$skill"
  log="$root/operations"
  mkdir -p "$dest"
  : >"$log"
  if [ "$2" = existing ]; then
    mkdir "$target"
    printf 'old payload\n' >"$target/SKILL.md"
    : >"$target/.bzr-skill-managed"
  fi
  shift 2
  out=$(BZR_SKILL_DEST_ROOT="$root" run_fixture "$@" 2>&1) && rc=0 || rc=$?
  set -- "$dest"/.bzr-skill.work.*
  scratch=$1
  ops=$(cat "$log")
}

failed() {
  assert_eq "$fault exits nonzero" 1 "$rc"
  assert_not_contains "$fault omits installation success" "$out" "ok   $skill"
}

old_target() {
  assert_eq "$fault leaves original content" "old payload" "$(cat "$target/SKILL.md")"
}

no_scratch() {
  assert_no_path "$fault releases private scratch" "$scratch"
}

retained() {
  case "$(LC_ALL=C ls -ld "$scratch")" in
  drwx------*) _pass "$fault keeps private scratch" ;;
  *) _fail "$fault keeps private scratch" "$scratch missing or permissions differ" ;;
  esac
  assert_contains "$fault names stage" "$out" "$scratch/stage ($1)"
  assert_contains "$fault names aside" "$out" "$scratch/aside ($2)"
  assert_contains "$fault names target" "$out" "$target ($3)"
  assert_eq "$fault ends filesystem mutations at $4" "$4" "$(tail -n 1 "$log")"
}

for scenario in reservation copy stamp missing_skill detach activation recheck; do
  exercise "$scenario" existing
  failed
  old_target
  no_scratch
  case "$scenario" in
  reservation) assert_contains "reservation diagnostic" "$out" "reserve private scratch" ;;
  copy) assert_contains "copy diagnostic" "$out" "cannot copy" ;;
  stamp) assert_contains "stamp diagnostic" "$out" "cannot write" ;;
  missing_skill) assert_contains "staging diagnostic" "$out" "SKILL.md" ;;
  detach | activation) assert_contains "$scenario keeps mv stderr" "$out" "move failure" ;;
  recheck) assert_contains "recheck enforces ownership" "$out" "foreign folder" ;;
  esac
done

exercise new_failure absent
failed
no_scratch
assert_no_path "new activation failure leaves target vacant" "$target"

exercise cleanup absent
failed
assert_contains "cleanup keeps initiating error" "$out" "activate_new: mv"
assert_contains "cleanup reports retained stage" "$out" "cannot remove $scratch/stage"
assert_file "failed cleanup retains staged bytes" "$scratch/stage/nested/proof"

exercise discard existing
assert_eq "discard failure is a successful install" 0 "$rc"
assert_contains "discard warns with aside path" "$out" "cannot remove $scratch/aside"
assert_eq "discard failure keeps old copy" "old payload" "$(cat "$scratch/aside/SKILL.md")"
assert_eq "discard failure commits new copy" "new payload" "$(cat "$target/SKILL.md")"

exercise occupied existing
failed
assert_eq "occupied name keeps occupant" "occupant" "$(cat "$target/proof")"
assert_no_path "stage never nested in occupant" "$target/stage"
assert_no_path "aside never nested in occupant" "$target/aside"
assert_eq "occupied destination keeps original aside" "old payload" "$(cat "$scratch/aside/SKILL.md")"
assert_file "occupied destination keeps stage" "$scratch/stage/nested/proof"
assert_contains "restore explains occupied target" "$out" "restore: move destination $target"
assert_eq "only detach reached mv" detach "$ops"

exercise restore_failure existing
failed
retained directory directory absent restore
assert_contains "restore failure keeps activation error" "$out" "activate_existing: mv"
assert_contains "restore failure also reports restore error" "$out" "restore: mv"
assert_eq "retained aside has original bytes" "old payload" "$(cat "$scratch/aside/SKILL.md")"
assert_eq "retained stage has new bytes" "new payload" "$(cat "$scratch/stage/SKILL.md")"

exercise linked_aside existing --force
failed
no_scratch
assert_eq "recheck restores dangling link" "$dest/missing" "$(readlink "$target")"

exercise file_aside existing --force
failed
no_scratch
assert_eq "recheck restores ineligible file" "foreign file" "$(cat "$target")"

exercise foreign_scratch existing
assert_eq "replace alongside foreign scratch" 0 "$rc"
for path in "$dest/.bzr-skill.stage.$skill.$$" "$dest/.bzr-skill.old.$skill.$$"; do
  assert_eq "foreign $path keeps its bytes" "foreign bytes" "$(cat "$path/proof")"
done
no_scratch

exercise metadata absent --force
failed
assert_contains "metadata error propagates" "$out" "injected directory read error"
assert_contains "metadata error reports unknown target" "$out" "$target (unknown)"
assert_eq "metadata error makes no move or removal" "" "$ops"
assert_file "metadata error retains stage" "$scratch/stage/SKILL.md"

exercise recheck_metadata existing --force
failed
retained directory directory absent detach
assert_contains "force cannot mask sentinel metadata error" "$out" "injected directory read error"

exercise missing_aside existing
failed
retained directory absent absent detach
assert_file "missing aside retains stage" "$scratch/stage/nested/proof"

exercise detach_unknown existing
failed
retained directory directory absent detach
assert_eq "uncertain detach keeps original" "old payload" "$(cat "$scratch/aside/SKILL.md")"

exercise both_present existing
failed
retained directory directory directory detach
old_target
assert_eq "uncertain detach keeps both copies" "old payload" "$(cat "$scratch/aside/SKILL.md")"

exercise unexpected existing
failed
old_target
assert_contains "unexpected result reported" "$out" "inspect returned unexpected"
assert_eq "unexpected result stops before mutations" "" "$ops"
assert_file "unexpected result preserves stage" "$scratch/stage/SKILL.md"

exercise new_unknown absent
failed
retained absent absent directory activate_new
assert_file "uncertain new activation leaves observed target intact" "$target/nested/proof"

exercise existing_unknown existing
failed
retained absent directory directory activate_existing
assert_eq "uncertain activation retains original" "old payload" "$(cat "$scratch/aside/SKILL.md")"
assert_file "uncertain activation leaves observed target intact" "$target/nested/proof"

exercise restore_unknown existing
failed
retained directory absent directory restore
old_target
assert_file "uncertain restore retains new stage" "$scratch/stage/nested/proof"

report "replacement-fault-test"
