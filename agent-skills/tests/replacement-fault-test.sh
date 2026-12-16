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
  export SKILLS_SRC="$work/content"
  export VERSION_FILE="$HERE/../VERSION" SOURCE_COMMIT_OVERRIDE=fixture

  mktemp() {
    case "$fault:$2" in
    reservation:*/.bzr-skill.work.*) return 1 ;;
    esac
    command mktemp "$@"
  }
  cp() {
    command cp "$@" || return 1
    case "$fault" in
    copy) return 1 ;;
    missing_skill) command rm "$stage/SKILL.md" ;;
    esac
  }
  wc() {
    case "$fault:$state" in
    inspect_read:inspect | recheck_read:recheck | force_read:inspect) return 1 ;;
    esac
    command wc "$@"
  }
  cat() {
    if [ "$fault" = stamp ] && [ "$#" -eq 0 ]; then return 1; fi
    command cat "$@"
  }
  find() {
    case "$fault:$1" in
    metadata:*/.agents/skills/. | recheck_metadata:*/aside/.)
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
    malformed:detach) printf 'bad' >"$aside/$SENTINEL" ;;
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
    case "$fault:$2" in
    rm_failure:*/.bzr-skill.rm.*) return 1 ;;
    esac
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
    case "$1" in
    */.bzr-skill.lock | */.bzr-skill.lock/*) ;;
    *) printf '%s\n' "$state" >>"$log" ;;
    esac
    command rmdir "$@"
  }
  # Simulate storage mounted below a managed tree without mounting anything.
  mount_boundary() {
    case "$fault:$state:$1" in
    mount_inspect:inspect:* | mount_discard:discard_aside:* | \
      uninstall_target:uninstall:*/"$skill" | uninstall_aside:uninstall:*/.bzr-skill.rm.*)
      printf '%s/mounted\n' "$1"
      ;;
    check_error:inspect:* | discard_error:discard_aside:* | \
      uninstall_error:uninstall:*/.bzr-skill.rm.*)
      echo 'injected mount check error' >&2
      return 1
      ;;
    esac
  }
  state=uninstall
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
    printf 'managed-by: bzr-skill\ninstalled-skill: %s\nsource-version: old\nsource-commit: old\n' \
      "$skill" >"$target/.bzr-skill-managed"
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

for scenario in reservation copy stamp missing_skill detach activation recheck malformed; do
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
  recheck | malformed) assert_contains "recheck enforces ownership" "$out" "foreign folder" ;;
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
assert_contains "metadata error reports inspection failure" "$out" "cannot inspect $target"
assert_contains "metadata error cleans stage before any move" "$ops" "clean_stage"
no_scratch

exercise recheck_metadata existing --force
failed
retained directory directory absent detach
assert_contains "force cannot mask sentinel metadata error" "$out" "injected directory read error"

exercise inspect_read existing
failed
old_target
no_scratch
assert_not_contains "read failure precedes detach" "$ops" "detach"
assert_contains "inspection reports failed read" "$out" "cannot read"

exercise recheck_read existing
failed
retained directory directory absent detach
assert_contains "recheck reports failed read" "$out" "cannot read"

exercise force_read existing --force
assert_eq "force skips content read" 0 "$rc"
assert_eq "force replaces old bytes" "new payload" "$(cat "$target/SKILL.md")"
no_scratch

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

exercise mount_inspect existing
failed
old_target
no_scratch
assert_contains "mount below target refuses replacement" "$out" \
  "REFUSE $target: cannot establish mount-free ownership: '$target/mounted' is on another mount"
assert_not_contains "mount refusal moves nothing" "$ops" detach

exercise check_error existing
failed
old_target
no_scratch
assert_contains "failed mount check refuses replacement" "$out" "cannot inspect mounts below $target"
assert_contains "failed mount check keeps its cause" "$out" "injected mount check error"

for scenario in mount_discard discard_error; do
  exercise "$scenario" existing
  assert_eq "$scenario retained backup is a successful install" 0 "$rc"
  assert_contains "$scenario retained backup warns" "$out" \
    "install: warning: discard_aside: replacement committed; retained previous skill at '$scratch/aside'"
  assert_eq "$scenario retained backup keeps old copy" "old payload" "$(cat "$scratch/aside/SKILL.md")"
  assert_eq "$scenario retained backup commits new copy" "new payload" "$(cat "$target/SKILL.md")"
  case $scenario in
  mount_discard) reason="'$scratch/aside/mounted' is on another mount" ;;
  *) reason="cannot inspect mounts below $scratch/aside" ;;
  esac
  assert_contains "$scenario retained backup names its reason" "$out" "$reason"
done

exercise uninstall_clean existing --uninstall
assert_eq "mount-free uninstall exits 0" 0 "$rc"
assert_no_path "mount-free uninstall removes target" "$target"
set -- "$dest"/.bzr-skill.rm.*
assert_no_path "mount-free uninstall removes detached copy" "$1"

exercise uninstall_target existing --uninstall
assert_eq "uninstall refusal exits 1" 1 "$rc"
old_target
assert_contains "uninstall refuses a mounted target" "$out" \
  "uninstall: REFUSE $target: cannot establish mount-free ownership: '$target/mounted' is on another mount"

# The fixture subshell shares this shell's $$, so this is the name uninstall picks.
occupied="$work/uninstall_occupied/.agents/skills/.bzr-skill.rm.$skill.$$"
mkdir -p "$occupied"
printf 'retained bytes\n' >"$occupied/SKILL.md"
exercise uninstall_occupied existing --uninstall
assert_eq "occupied aside name exits 1" 1 "$rc"
old_target
assert_eq "occupied aside keeps its bytes" "retained bytes" "$(cat "$occupied/SKILL.md")"
assert_no_path "occupied aside is not nested into" "$occupied/$skill"
assert_contains "occupied aside is reported" "$out" "uninstall: ERROR moving $target: $occupied already exists"

for scenario in uninstall_aside uninstall_error rm_failure; do
  exercise "$scenario" existing --uninstall
  assert_eq "$scenario exits 1" 1 "$rc"
  assert_no_path "$scenario detached the target" "$target"
  set -- "$dest"/.bzr-skill.rm.*
  assert_eq "$scenario retains the detached copy" "old payload" "$(cat "$1/SKILL.md")"
  assert_contains "$scenario reports the retained path" "$out" "uninstall: ERROR retained $1"
  assert_not_contains "$scenario does not claim removal" "$out" "uninstall: removed"
done

report "replacement-fault-test"
