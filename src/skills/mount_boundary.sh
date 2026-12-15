# Print entries at or below $1 that another mount owns (ADR 0149). $2 is the Linux mount table.
# Exit 0 without output when the tree is mount-free; nonzero when the check cannot complete.
# The standalone installers embed this same function so a raw download can run it.
mount_boundary() {
  case $1 in -*) set -- "./$1" "$2" ;; esac
  mount_boundary_system=$(uname -s) || return 1
  if [ "$mount_boundary_system" = Linux ]; then
    mount_boundary_root=$(CDPATH='' cd -P -- "$1" && pwd -P) || return 1
    case $mount_boundary_root in *'
'*)
      echo "mount_boundary: cannot match a path containing a newline: $1" >&2
      return 1
      ;;
    esac
    # mountinfo escapes space, tab, newline and backslash as octal; compare in that form.
    MOUNT_BOUNDARY_ROOT=$(printf '%s\n' "$mount_boundary_root" |
      sed 's/\\/\\134/g; s/ /\\040/g; s/	/\\011/g') awk '
      $5 == ENVIRON["MOUNT_BOUNDARY_ROOT"] ||
        index($5, ENVIRON["MOUNT_BOUNDARY_ROOT"] "/") == 1 { print $5 }' "$2" || return 1
  fi
  if stat -c %d / >/dev/null 2>&1; then
    mount_boundary_format=-c
  else
    mount_boundary_format=-f
  fi
  mount_boundary_device=$(stat "$mount_boundary_format" %d "$1") || return 1
  find "$1" -type d ! -exec sh -c 'test "$(stat "$1" %d "$2")" = "$0"' \
    "$mount_boundary_device" "$mount_boundary_format" {} \; -print -prune
}
