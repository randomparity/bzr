#!/bin/sh
# Exercise the canonical mount-boundary checker with fixture mount tables and a stat shim.
set -eu
HERE=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
# shellcheck source=/dev/null
. "$HERE/lib.sh"
# shellcheck source=/dev/null
. "$HERE/../../src/skills/mount_boundary.sh"
work=$(mktemp -d)
trap 'rm -r "$work"' EXIT
# Mount tables hold physical paths; macOS mktemp paths sit below the /var symlink.
physical=$(cd -P "$work" && pwd -P)
root="$physical/root dir"
mkdir -p "$root/sub/nested" "$physical/root dir-other"
system=Linux
uname() { echo "$system"; }

# check <root> <table>: sets out and rc from one checker run.
check() {
  rc=0
  out=$(mount_boundary "$1" "$2" 2>"$work/err") || rc=$?
}

table="$work/mountinfo"
printf '22 1 0:21 / / rw - ext4 /dev/sda1 rw\n' >"$table"
check "$root" "$table"
assert_eq "free tree exits 0" 0 "$rc"
assert_eq "free tree prints nothing" "" "$out"

escaped=$(printf '%s' "$root" | sed 's/ /\\040/g')
printf '40 22 0:30 / %s/sub rw - tmpfs tmpfs rw\n' "$escaped" >>"$table"
check "$root" "$table"
assert_eq "escaped mount point below the root exits 0" 0 "$rc"
assert_eq "escaped mount point below the root is reported" "$escaped/sub" "$out"

printf '22 1 0:21 / / rw - ext4 /dev/sda1 rw\n41 22 0:31 / %s-other rw - tmpfs t rw\n' \
  "$escaped" >"$table"
check "$root" "$table"
assert_eq "sibling with a shared prefix is not a boundary" "" "$out"

printf '42 22 0:32 / %s rw - tmpfs t rw\n' "$escaped" >"$table"
check "$root" "$table"
assert_eq "root mount point is a boundary" "$escaped" "$out"

mkdir -p "$physical/decoy/root dir"
rc=0
out=$(
  cd "$physical" || exit 1
  export CDPATH="$physical/decoy"
  mount_boundary "root dir" "$table"
) || rc=$?
assert_eq "relative root with CDPATH exits 0" 0 "$rc"
assert_eq "relative root reports the local mount despite CDPATH" "$escaped" "$out"

check "$root" "$work/missing-table"
assert_eq "unreadable mount table fails" 1 "$rc"

check "$work/absent" "$table"
assert_not_contains "missing root is not reported free" "$rc" 0

# Device walk: a stat shim reports another device for the nested directory.
system=Darwin
real_stat=$(command -v stat)
mkdir "$work/bin"
cat >"$work/bin/stat" <<EOF
#!/bin/sh
case "\$3" in
*/nested) echo 999999 ;;
*) exec "$real_stat" "\$@" ;;
esac
EOF
chmod +x "$work/bin/stat"
check "$root" /unused
assert_eq "same-device tree is free" "" "$out"
saved_path=$PATH
PATH="$work/bin:$PATH"
check "$root" /unused
PATH=$saved_path
assert_eq "other-device walk exits 0" 0 "$rc"
assert_eq "other-device directory is reported" "$root/sub/nested" "$out"

chmod 000 "$root/sub"
check "$root" /unused
chmod 755 "$root/sub"
if [ "$(id -u)" -ne 0 ]; then
  assert_not_contains "unreadable directory is not reported free" "$rc" 0
fi

report mount-boundary-test
