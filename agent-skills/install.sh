#!/bin/sh
# bzr-skill installer. Copies skill folders into agent skill directories.
set -eu

# shellcheck disable=SC1007  # CDPATH= is intentional: zero it before cd
SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
SKILLS_SRC="$SCRIPT_DIR/../content/skills"
VERSION_FILE="$SCRIPT_DIR/VERSION"
SENTINEL=".bzr-skill-managed"
SKILLS=""
DEST_ROOT="${BZR_SKILL_DEST_ROOT:-$HOME}"
AGENTS_DIR="$DEST_ROOT/.agents/skills"
CLAUDE_DIR="$DEST_ROOT/.claude/skills"
TMP_FETCH_DIR=""
AGENTS_MARKER=""
CLAUDE_MARKER=""
LOCK_HELP="wait for installers to finish, then inspect the lock before manual recovery"
SOURCE_COMMIT_OVERRIDE=""
MOUNT_TABLE=/proc/self/mountinfo

AGENT=""
DRY_RUN=0
FORCE=0
ACTION="install"

usage() {
  cat <<EOF
bzr-skill installer

Usage: install.sh [--agent <target>] [--dry-run] [--force] [--uninstall] [--list] [--help]

Run one installer at a time per destination.

Targets (--agent):
  standard | bob | codex   -> $AGENTS_DIR
  claude                   -> $CLAUDE_DIR
  all                      -> both

Options:
  --dry-run    show the plan without writing
  --force      overwrite a foreign same-named folder (never overrides symlink guard)
  --uninstall  remove skill folders this installer owns
  --list       show which bzr skills are installed where (and stale ones)
  --help       this message

Env:
  BZR_SKILL_DEST_ROOT   destination root (default: \$HOME); used by tests.
EOF
}

die() {
  printf 'install: %s\n' "$1" >&2
  exit 1
}

source_version() {
  [ -f "$VERSION_FILE" ] && cat "$VERSION_FILE" || echo "unknown"
}

source_commit() {
  if [ -n "$SOURCE_COMMIT_OVERRIDE" ]; then
    printf '%s\n' "$SOURCE_COMMIT_OVERRIDE"
  else
    git -C "$SCRIPT_DIR" rev-parse --short HEAD 2>/dev/null || echo "unknown"
  fi
}

need_cmd() {
  command -v "$1" >/dev/null 2>&1 || die "remote install needs '$1' but it is not on PATH"
}

# $1 = url-or-path, $2 = destination file. Download (http/https) or copy (file://, path).
fetch_tarball() {
  case "$1" in
  http://* | https://*)
    if command -v curl >/dev/null 2>&1; then
      curl -fsSL "$1" -o "$2" || die "download failed: $1"
    elif command -v wget >/dev/null 2>&1; then
      wget -q -O "$2" "$1" || die "download failed: $1"
    else
      die "remote install needs 'curl' or 'wget' but neither is on PATH"
    fi
    ;;
  file://*)
    src=${1#file://}
    [ -f "$src" ] || die "tarball not found: $src"
    cp -- "$src" "$2" || die "cannot copy tarball: $src"
    ;;
  *)
    [ -f "$1" ] || die "tarball not found: $1"
    cp -- "$1" "$2" || die "cannot copy tarball: $1"
    ;;
  esac
}

# Decide local vs remote; in remote mode download+extract and repoint globals.
resolve_skills_src() {
  ref="${BZR_SKILL_REF:-main}"
  # Default URL is the only path with no hermetic test (it would hit the network);
  # the forced-remote tests exercise the same download/extract code via a fixture.
  url="${BZR_SKILL_TARBALL_URL:-https://codeload.github.com/randomparity/bzr/tar.gz/$ref}"

  if [ -z "${BZR_SKILL_TARBALL_URL:-}" ] && [ -z "${BZR_SKILL_REF:-}" ]; then
    [ -d "$SKILLS_SRC/bzr-reference" ] && return 0
  fi

  need_cmd tar
  need_cmd mktemp
  TMP_FETCH_DIR=$(mktemp -d) || die "cannot create temp dir"
  tarball="$TMP_FETCH_DIR/skills.tgz"
  fetch_tarball "$url" "$tarball"
  (cd "$TMP_FETCH_DIR" && tar xzf "$tarball") || die "cannot extract tarball: $url"

  found=""
  version_file=""
  for d in "$TMP_FETCH_DIR"/*/content/skills; do
    [ -d "$d/bzr-reference" ] || continue
    found="$d"
    version_file="$d/../../agent-skills/VERSION"
    break
  done
  if [ -z "$found" ]; then
    for d in "$TMP_FETCH_DIR"/*/agent-skills/skills; do
      [ -d "$d/bzr-reference" ] || continue
      found="$d"
      version_file="$d/../VERSION"
      break
    done
  fi
  missing_payload="downloaded tarball has no content/skills/bzr-reference "
  missing_payload="${missing_payload}or agent-skills/skills/bzr-reference"
  [ -n "$found" ] || die "$missing_payload"
  SKILLS_SRC="$found"
  VERSION_FILE="$version_file"
  if [ -n "${BZR_SKILL_REF:-}" ]; then
    SOURCE_COMMIT_OVERRIDE="remote:$BZR_SKILL_REF"
  elif [ -n "${BZR_SKILL_TARBALL_URL:-}" ]; then
    SOURCE_COMMIT_OVERRIDE="remote:url"
  else
    SOURCE_COMMIT_OVERRIDE="remote:$ref"
  fi
}

valid_skill_name() {
  case "$1" in
  '' | -* | *- | *--* | *[!abcdefghijklmnopqrstuvwxyz0123456789-]*) return 1 ;;
  esac
}

# Set SKILLS to the payload's skills, in glob order (ADR 0154). Top-level dot
# entries and directories without files are ignored; any other entry stops the run.
payload_skills() {
  SKILLS=""
  for entry in "$SKILLS_SRC"/*; do
    [ -e "$entry" ] || [ -L "$entry" ] || continue
    if [ -d "$entry" ] && [ ! -L "$entry" ] && [ -z "$(find "$entry" -type f -print)" ]; then
      continue
    fi
    entrypoint=""
    if [ -d "$entry" ] && [ ! -L "$entry" ]; then
      for file in "$entry"/*; do
        if [ "${file##*/}" = SKILL.md ] && [ -f "$file" ] && [ ! -L "$file" ]; then
          entrypoint=1
        fi
      done
    fi
    if ! valid_skill_name "${entry##*/}" || [ -z "$entrypoint" ]; then
      die "payload entry is not a skill directory with SKILL.md: $entry"
    fi
    SKILLS="$SKILLS ${entry##*/}"
  done
  [ -n "$SKILLS" ] || die "payload has no skills: $SKILLS_SRC"
}

# Return 0 for ownership, 1 for invalid records, 2 for read failures.
# The standalone readers accept only printable ASCII fields (ADR 0163).
sentinel_owns() {
  sentinel="$1/$SENTINEL"
  [ -f "$sentinel" ] && [ ! -L "$sentinel" ] || return 1
  size=$(wc -c <"$sentinel") || return 2
  [ "$size" -le 16384 ] || return 1

  # NUL cannot survive in a shell variable. Map it to another rejected byte.
  # A suffix protects trailing newlines from command substitution.
  record=$(LC_ALL=C tr '\000' '\001' <"$sentinel" && printf .) || return 2
  record=${record%.}
  case "$record" in *"$(printf '\r')") return 1 ;; esac
  verdict=$(printf '%s' "$record" | SKILL="$2" LC_ALL=C awk '
    NR == 1 { sub(/^\357\273\277/, "") }
    { sub(/\r$/, "") }
    /\r/ || /[^ -~]/ || !/^[^:]+: ./ { bad = 1; next }
    {
      split_at = index($0, ": ")
      key = substr($0, 1, split_at - 1)
      if (key in seen) bad = 1
      seen[key] = substr($0, split_at + 2)
    }
    END {
      print (!bad && seen["managed-by"] == "bzr-skill" &&
        ":" seen["installed-skill"] == ":" ENVIRON["SKILL"] &&
        seen["source-version"] != "" && seen["source-commit"] != "")
    }') || return 2
  [ "$verdict" = 1 ]
}

# Print the bzr-owned skills in destination $1, one per line, sorted.
discovered_skills() {
  for entry in "$1"/*; do
    name=${entry##*/}
    if valid_skill_name "$name" && [ -d "$entry" ] && [ ! -L "$entry" ] &&
      sentinel_owns "$entry" "$name"; then
      printf '%s\n' "$name"
    fi
  done | LC_ALL=C sort
}

cleanup() {
  cleanup_rc=$?
  if [ -n "$AGENTS_MARKER" ]; then
    release_lock "$AGENTS_MARKER" "$AGENTS_LOCK_ID" "$AGENTS_MARKER_ID" || cleanup_rc=1
  fi
  if [ -n "$CLAUDE_MARKER" ]; then
    release_lock "$CLAUDE_MARKER" "$CLAUDE_LOCK_ID" "$CLAUDE_MARKER_ID" || cleanup_rc=1
  fi
  if [ -n "$TMP_FETCH_DIR" ]; then rm -rf "$TMP_FETCH_DIR" || cleanup_rc=1; fi
  exit "$cleanup_rc"
}

parse_args() {
  while [ "$#" -gt 0 ]; do
    case "$1" in
    --agent)
      [ "$#" -ge 2 ] || die "--agent needs a value"
      AGENT="$2"
      shift 2
      ;;
    --agent=*)
      AGENT="${1#--agent=}"
      shift
      ;;
    --dry-run)
      DRY_RUN=1
      shift
      ;;
    --force)
      FORCE=1
      shift
      ;;
    --uninstall)
      ACTION="uninstall"
      shift
      ;;
    --list)
      ACTION="list"
      shift
      ;;
    --help | -h)
      usage
      exit 0
      ;;
    *) die "unknown argument: $1" ;;
    esac
  done
}

# Prompt for a target when none was given and we have a terminal.
# Non-interactive callers (CI, tests) must pass --agent and never reach this.
prompt_agent() {
  if [ ! -t 0 ]; then
    die "no --agent given and no terminal to prompt (try --help)"
  fi
  printf 'Install bzr skills for which agent?\n' >&2
  printf '  1) standard / bob / codex  (%s)\n' "$AGENTS_DIR" >&2
  printf '  2) claude                  (%s)\n' "$CLAUDE_DIR" >&2
  printf '  3) all (both)\n' >&2
  printf 'Choose [1-3]: ' >&2
  read -r choice
  case "$choice" in
  1) AGENT="standard" ;;
  2) AGENT="claude" ;;
  3) AGENT="all" ;;
  *) die "invalid choice: $choice" ;;
  esac
}

probe_bzr() {
  if ! command -v bzr >/dev/null 2>&1; then
    printf 'install: note: bzr not found on PATH. The skills call the bzr binary;\n' >&2
    printf '         install it from https://github.com/randomparity/bzr\n' >&2
  fi
}

ensure_dir() {
  [ -d "$1" ] || mkdir -p "$1" || die "cannot create $1"
}

write_sentinel() {
  # $1 = folder, $2 = skill name
  cat >"$1/$SENTINEL" <<EOF
managed-by: bzr-skill
installed-skill: $2
source-version: $(source_version)
source-commit: $(source_commit)
EOF
}

# All leaf names passed here are fixed installer names, never find patterns.
# test(1) alone cannot distinguish a missing entry from a failed metadata read.
entry_kind() {
  if [ -L "$1" ]; then
    echo symlink
  elif [ -d "$1" ]; then
    echo directory
  elif [ -f "$1" ]; then
    echo file
  elif [ -e "$1" ]; then
    echo other
  elif entry=$(find "${1%/*}/." ! -name . -prune -name "${1##*/}" -print) &&
    [ -z "$entry" ]; then
    echo absent
  else
    echo unknown
  fi
}

replacement_error() {
  detail="${detail:+$detail
}$state: $1"
}

inspect_candidate() {
  kind=$(entry_kind "$1")
  outcome=failed
  case "$kind" in
  directory)
    marker=$(entry_kind "$1/$SENTINEL")
    if [ "$marker" = unknown ]; then
      if [ "$state" = recheck ]; then outcome=unknown; fi
      replacement_error "cannot inspect $1/$SENTINEL"
    elif [ "$FORCE" -eq 1 ] || sentinel_owns "$1" "$skill"; then
      outcome=ok
    elif [ "$?" -eq 2 ]; then
      if [ "$state" = recheck ]; then outcome=unknown; fi
      replacement_error "cannot read $1/$SENTINEL"
    else
      replacement_error "REFUSE $1: foreign folder (invalid sentinel); use --force to overwrite"
    fi
    ;;
  absent)
    if [ "$state" = inspect ]; then
      outcome=absent
    else
      outcome=unknown
      replacement_error "detached entry missing: $1"
    fi
    ;;
  unknown)
    if [ "$state" = recheck ]; then outcome=unknown; fi
    replacement_error "cannot inspect $1"
    ;;
  *) replacement_error "REFUSE $1: target is a $kind" ;;
  esac
  if [ "$state:$kind:$outcome" = inspect:directory:ok ] && ! mount_free "$1"; then
    outcome=failed
    replacement_error "REFUSE $1: cannot establish mount-free ownership: $reason"
  fi
}

# Return 0 when nothing below $1 belongs to another mount; otherwise set reason (ADR 0149).
mount_free() {
  if ! boundary=$(mount_boundary "$1" "$MOUNT_TABLE"); then
    reason="cannot inspect mounts below $1"
    return 1
  fi
  [ -z "$boundary" ] && return 0
  reason="'${boundary%%
*}' is on another mount"
  return 1
}

# mv treats an existing directory as a parent. Check the exact name immediately
# before the move; the supported precondition is one writer per destination.
move_entry() {
  outcome=unknown
  before=$(entry_kind "$1")
  case "$before" in
  unknown | absent)
    replacement_error "move source $1 is $before"
    return
    ;;
  esac
  to_kind=$(entry_kind "$2")
  case "$to_kind" in
  absent) ;;
  unknown)
    replacement_error "cannot inspect move destination $2"
    return
    ;;
  *)
    outcome=failed
    replacement_error "move destination $2 is occupied ($to_kind)"
    return
    ;;
  esac

  if mv "$1" "$2"; then
    outcome=ok
  else
    replacement_error "mv $1 to $2 exited $?"
    if [ "$(entry_kind "$1")" = "$before" ] && [ "$(entry_kind "$2")" = absent ]; then
      outcome=failed
    fi
  fi
}

prepare_stage() {
  if [ ! -d "$src" ] || [ -L "$src" ]; then
    replacement_error "expected a readable source directory at $src"
  elif ! cp -R "$src" "$stage"; then
    replacement_error "cannot copy $src to $stage"
  elif [ -d "$stage/tests" ] && [ ! -L "$stage/tests" ] && ! rm -R "$stage/tests"; then
    # A skill's direct tests/ directory is checkout-only, as in build.rs (ADR 0151).
    replacement_error "cannot drop checkout-only $stage/tests"
  else
    kind=$(entry_kind "$stage/SKILL.md")
    if [ "$kind" != file ]; then
      replacement_error "expected regular file at $stage/SKILL.md, observed $kind"
      return 1
    fi
    case "$(entry_kind "$stage/$SENTINEL")" in
    absent | file)
      if write_sentinel "$stage" "$skill"; then return 0; fi
      replacement_error "cannot write $stage/$SENTINEL"
      ;;
    *) replacement_error "invalid staged sentinel at $stage/$SENTINEL" ;;
    esac
  fi
  return 1
}

remove_entry() {
  if rm -rf "$1"; then
    outcome=ok
  else
    outcome=failed
    replacement_error "cannot remove $1"
  fi
}

# The replacement already committed, so a retained backup is reported, never deleted.
discard_detached() {
  if mount_free "$aside"; then
    remove_entry "$aside"
  else
    outcome=failed
    replacement_error "replacement committed; retained previous skill at '$aside': $reason; unmount or move it, then remove the directory"
  fi
}

replacement_operation() {
  case "$state" in
  inspect) inspect_candidate "$target" ;;
  detach) move_entry "$target" "$aside" ;;
  recheck) inspect_candidate "$aside" ;;
  activate_new | activate_existing) move_entry "$stage" "$target" ;;
  restore) move_entry "$aside" "$target" ;;
  clean_stage) remove_entry "$stage" ;;
  inherit_new | inherit_old) outcome=ok ;;
  discard_aside) discard_detached ;;
  *)
    outcome=unknown
    replacement_error "unrecognized replacement operation"
    ;;
  esac
}

# BEGIN GENERATED REPLACEMENT
replacement_next() {
  case "$1:$2" in
  inspect:absent) echo activate_new ;;
  inspect:ok) echo detach ;;
  inspect:failed) echo clean_stage ;;
  detach:ok) echo recheck ;;
  detach:failed) echo clean_stage ;;
  recheck:ok) echo activate_existing ;;
  recheck:failed) echo restore ;;
  activate_new:ok) echo inherit_new ;;
  activate_new:failed) echo clean_stage ;;
  activate_existing:ok) echo inherit_old ;;
  activate_existing:failed) echo restore ;;
  inherit_new:ok) echo success ;;
  inherit_new:failed) echo success ;;
  inherit_new:unknown) echo success ;;
  inherit_old:ok) echo discard_aside ;;
  inherit_old:failed) echo discard_aside ;;
  inherit_old:unknown) echo discard_aside ;;
  restore:ok) echo clean_stage ;;
  restore:failed) echo preserve ;;
  clean_stage:ok) echo failure ;;
  clean_stage:failed) echo failure ;;
  discard_aside:ok) echo success ;;
  discard_aside:failed) echo warning ;;
  discard_aside:unknown) echo warning ;;
  *) echo preserve ;;
  esac
}

macos_staging_acl() {
  /usr/bin/osascript -l JavaScript - "$1" <<'MACOS_STAGING_ACL'
// Read the destination ACL using macOS JavaScript for Automation and libSystem.
// The standalone installers embed this same program so a raw download can run it.
function run(argv) {
    ObjC.bindFunction("chdir", ["int", ["string"]]);
    ObjC.bindFunction("__error", ["int *", []]);
    ObjC.bindFunction("geteuid", ["unsigned int", []]);
    ObjC.bindFunction("acl_get_file", ["void *", ["string", "int"]]);
    ObjC.bindFunction("acl_to_text", ["void *", ["void *", "long *"]]);
    ObjC.bindFunction("acl_free", ["int", ["void *"]]);

    if ($.chdir(argv[0]) !== 0) throw new Error("cannot enter destination");
    const errno = $.__error();
    const nil = $.NSValue.valueWithPointer(null);
    checkVolumeOwnership(nil);
    const acl = $.acl_get_file(".", 0x100); // ACL_TYPE_EXTENDED
    const readError = errno[0];
    if ($.NSValue.valueWithPointer(acl).isEqualToValue(nil)) {
        // Darwin returns ENOENT for an existing directory without an extended ACL.
        if (readError === 2) return;
        throw new Error("cannot read destination ACL (errno " + readError + ")");
    }
    try {
        const length = Ref();
        const text = $.acl_to_text(acl, length);
        if ($.NSValue.valueWithPointer(text).isEqualToValue(nil)) throw new Error("cannot read ACL entries");
        try {
            const bytes = $.NSData.dataWithBytesLength(text, length[0]);
            const entries = ObjC.unwrap($.NSString.alloc.initWithDataEncoding(bytes, 4)).trim().split("\n");
            checkEntries(entries, String($.geteuid()));
        } finally {
            $.acl_free(text);
        }
    } finally {
        $.acl_free(acl);
    }
}

// Darwin's attrlist contains a bitmap count and five 32-bit attribute sets.
// ATTR_VOL_INFO | ATTR_VOL_MOUNTFLAGS returns the byte length and one flags word.
function checkVolumeOwnership(nil) {
    ObjC.bindFunction("calloc", ["unsigned int *", ["unsigned long", "unsigned long"]]);
    ObjC.bindFunction("free", ["void", ["void *"]]);
    ObjC.bindFunction("getattrlist", ["int", ["string", "void *", "void *", "unsigned long", "unsigned long"]]);
    const request = $.calloc(6, 4);
    const result = $.calloc(2, 4);
    try {
        if ($.NSValue.valueWithPointer(request).isEqualToValue(nil)
            || $.NSValue.valueWithPointer(result).isEqualToValue(nil)) {
            throw new Error("cannot reserve memory for the volume ownership check");
        }
        request[0] = 5; // ATTR_BIT_MAP_COUNT, followed by a zero reserved field
        request[2] = 0x80004000; // ATTR_VOL_INFO | ATTR_VOL_MOUNTFLAGS
        if ($.getattrlist(".", request, result, 8, 0) !== 0 || result[0] !== 8) {
            throw new Error("cannot read destination volume ownership flags; select an ownership-enabled volume");
        }
        if ((result[1] & 0x00200000) !== 0) { // MNT_IGNORE_OWNERSHIP
            throw new Error("destination volume ignores ownership; select an ownership-enabled volume");
        }
    } finally {
        $.free(result);
        $.free(request);
    }
}

function checkEntries(entries, owner) {
    const header = /^!#acl 1(?: (?:defer_inherit|no_inherit)(?:,(?:defer_inherit|no_inherit))?)?$/;
    if (!header.test(entries.shift())) throw new Error("unrecognized ACL format");
    const modifying = new Set(["write", "append", "delete", "delete_child", "writeattr",
        "writeextattr", "writesecurity", "chown", "add_file", "add_subdirectory"]);
    const readonly = new Set(["read", "execute", "readattr", "readextattr", "readsecurity",
        "list", "search", "synchronize"]);
    for (const line of entries) {
        const fields = line.split(":");
        // acl_to_text omits the final colon for a native ACE with no rights.
        const emptyRights = fields.length === 5 && /^(?:user|group)$/.test(fields[0])
            && /^\d+$/.test(fields[3]) && /^(?:allow|deny)(?:,|$)/.test(fields[4]);
        const rights = emptyRights ? [] : fields.pop().split(",").filter(Boolean);
        if (rights.some(right => !modifying.has(right) && !readonly.has(right))) {
            throw new Error("unrecognized ACL right");
        }
        const flags = fields.pop().split(",");
        if (flags[0] !== "allow" && flags[0] !== "deny") throw new Error("unrecognized ACL entry");
        const inheritable = flags.includes("file_inherit") || flags.includes("directory_inherit");
        const own = fields[0] === "user" && fields[fields.length - 1] === owner;
        const permitsModification = rights.some(right => modifying.has(right));
        if (permitsModification && flags[0] === "allow" && inheritable && !own) {
            throw new Error("an inheritable ACL grants access to another principal; " +
                "use a private destination or adjust its inheritable ACL");
        }
    }
}
MACOS_STAGING_ACL
}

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
# END GENERATED REPLACEMENT

private_linux_reservation() {
  owner=$(id -u) || return 1
  metadata=$(stat -c '%u:%a:%A' -- "$1") || return 1
  case "$metadata" in
  "$owner":0:d* | "$owner":[0-7]00:d* | "$owner":[0-7][0-7]00:d*) return 0 ;;
  *) return 1 ;;
  esac
}

# Install one skill folder into one destination. Returns non-zero on refusal/error.
install_skill() (
  skill="$1"
  src="$SKILLS_SRC/$skill"
  target="$2/$skill"
  scratch=$(mktemp -d "$2/.bzr-skill.work.XXXXXXXXXX") || {
    printf 'install: cannot reserve private scratch under %s\n' "$2" >&2
    return 1
  }
  if [ "$platform" = Linux ] && ! private_linux_reservation "$scratch"; then
    printf "install: cannot verify private reservation '%s'; select a destination supporting private user-owned directories\n" "$scratch" >&2
    rmdir "$scratch" || printf "install: cannot remove empty reservation '%s'\n" "$scratch" >&2
    return 1
  fi
  stage="$scratch/stage"
  aside="$scratch/aside"
  detail=""
  state=stage
  if prepare_stage; then state=inspect; else state=clean_stage; fi
  while :; do
    case "$state" in
    success | warning | failure) break ;;
    preserve)
      printf 'install: preserving scratch after %s returned %s\n' "$operation" "$outcome" >&2
      if [ -n "$detail" ]; then printf 'install: %s\n' "$detail" >&2; fi
      for path in "$target" "$stage" "$aside"; do
        printf 'install: preserved transaction: %s (%s)\n' "$path" "$(entry_kind "$path")" >&2
      done
      return 1
      ;;
    esac
    operation=$state
    replacement_operation
    state=$(replacement_next "$state" "$outcome")
  done

  if [ -n "$detail" ]; then
    printf 'install: %s: %s\n' "$state" "$detail" >&2
  fi
  # Only remove the empty reservation. A failed cleanup can leave recoverable
  # entries, and neither this finalizer nor the lock trap owns their removal.
  if ! rmdir "$scratch"; then
    printf 'install: warning: scratch remains at %s\n' "$scratch" >&2
  fi
  [ "$state" != failure ]
)

reject_symlink_path() {
  # $1 = a destination dir under DEST_ROOT. Die if it, or any ancestor down
  # from DEST_ROOT, is a symlink (home-directory-escape guard).
  # Uses parameter expansion instead of dirname to avoid external command dependency.
  d="$1"
  while [ -n "$d" ] && [ "$d" != "$DEST_ROOT" ] && [ "$d" != "/" ]; do
    if [ -L "$d" ]; then
      die "refusing $1: ancestor $d is a symlink (escape guard)"
    fi
    # Strip the last path component (portable replacement for dirname).
    case "$d" in
    */*) d="${d%/*}" ;;
    *) d="" ;;
    esac
  done
}

directory_identity() {
  [ ! -L "$1" ] && [ -d "$1" ] || return 1
  if stat -c %d / >/dev/null 2>&1; then
    stat -c '%d:%i' -- "$1"
  else
    stat -f '%d:%i' -- "$1"
  fi
}

acquire_lock() {
  lockdir="$1/.bzr-skill.lock"
  ensure_dir "$1"
  mkdir "$lockdir" 2>/dev/null ||
    die "destination locked or unavailable ($lockdir); $LOCK_HELP"

  # Rust may reclaim an unlocked PID. Match PowerShell's PID-free reservation.
  if ! lock_id=$(directory_identity "$lockdir") ||
    ! marker=$(mktemp -d "$lockdir/owner.XXXXXXXXXX") ||
    ! marker_id=$(directory_identity "$marker"); then
    die "cannot establish ownership of $lockdir; $LOCK_HELP"
  fi
  case "$1" in
  "$AGENTS_DIR")
    AGENTS_LOCK_ID=$lock_id
    AGENTS_MARKER_ID=$marker_id
    AGENTS_MARKER=$marker
    ;;
  "$CLAUDE_DIR")
    CLAUDE_LOCK_ID=$lock_id
    CLAUDE_MARKER_ID=$marker_id
    CLAUDE_MARKER=$marker
    ;;
  esac
}

same_directory() {
  current_id=$(directory_identity "$1") && [ "$current_id" = "$2" ]
}

release_lock() {
  lockdir=${1%/*}
  if same_directory "$lockdir" "$2" && same_directory "$1" "$3" &&
    rmdir "$1" && same_directory "$lockdir" "$2" && rmdir "$lockdir"; then
    return 0
  fi
  printf 'install: cannot release destination lock %s; %s\n' "$lockdir" "$LOCK_HELP" >&2
  return 1
}

do_install() {
  rc=0
  for dest in "$@"; do reject_symlink_path "$dest"; done
  if [ "$DRY_RUN" -ne 1 ]; then
    platform=$(uname -s) || die "cannot identify the platform for staging"
    for dest in "$@"; do
      ensure_dir "$dest"
      if [ "$platform" = Darwin ] && ! macos_staging_acl "$dest" >/dev/null 2>&1; then
        printf "warning: other principals can modify skills installed at '%s'; %s\n" \
          "$dest" 'destination permissions are shared or could not be verified' >&2
      fi
    done
    for dest in "$@"; do acquire_lock "$dest"; done
  fi
  for dest in "$@"; do
    if [ "$DRY_RUN" -eq 1 ]; then
      printf 'plan: install into %s\n' "$dest"
      for s in $SKILLS; do printf '  - %s\n' "$s"; done
      continue
    fi
    ensure_dir "$dest"
    for s in $SKILLS; do
      if install_skill "$s" "$dest"; then
        printf 'install: ok   %s -> %s\n' "$s" "$dest"
      else
        printf 'install: failed %s -> %s\n' "$s" "$dest" >&2
        rc=1
      fi
    done
  done
  return "$rc"
}

# Remove one discovered skill folder; callers pass only discovered_skills names.
uninstall_skill() {
  skill="$1"
  dest="$2"
  target="$dest/$skill"
  if ! mount_free "$target"; then
    printf 'uninstall: REFUSE %s: cannot establish mount-free ownership: %s\n' "$target" "$reason" >&2
    return 1
  fi
  aside="$dest/.bzr-skill.rm.$skill.$$"
  # mv nests the target inside an existing directory, such as an earlier retained aside.
  if [ -e "$aside" ] || [ -L "$aside" ]; then
    printf 'uninstall: ERROR moving %s: %s already exists\n' "$target" "$aside" >&2
    return 1
  fi
  mv "$target" "$aside" || {
    printf 'uninstall: ERROR moving %s\n' "$target" >&2
    return 1
  }
  if ! mount_free "$aside"; then
    printf 'uninstall: ERROR retained %s: %s; unmount or move it, then remove the directory\n' \
      "$aside" "$reason" >&2
    return 1
  fi
  if ! rm -rf "$aside"; then
    printf 'uninstall: ERROR retained %s: removal failed; remove the directory\n' "$aside" >&2
    return 1
  fi
  printf 'uninstall: removed %s\n' "$target"
}

do_uninstall() {
  rc=0
  for dest in "$@"; do reject_symlink_path "$dest"; done
  for dest in "$@"; do
    [ -d "$dest" ] || continue
    acquire_lock "$dest"
  done
  for dest in "$@"; do
    # A destination absent during acquisition may now belong to another installer.
    case "$dest" in
    "$AGENTS_DIR") [ -n "$AGENTS_MARKER" ] || continue ;;
    "$CLAUDE_DIR") [ -n "$CLAUDE_MARKER" ] || continue ;;
    esac
    for s in $(discovered_skills "$dest"); do
      uninstall_skill "$s" "$dest" || rc=1
    done
  done
  return "$rc"
}

sentinel_version() {
  # $1 = folder. Echo the recorded source-version or empty.
  [ -f "$1/$SENTINEL" ] || return 0
  awk -F': ' '/^source-version:/ {sub(/\r$/, "", $2); print $2; exit}' "$1/$SENTINEL"
}

do_list() {
  for dest in "$@"; do reject_symlink_path "$dest"; done
  cur=$(source_version)
  for dest in "$@"; do
    printf 'destination: %s\n' "$dest"
    names=$(discovered_skills "$dest")
    [ -n "$names" ] || printf '  (no bzr-managed skills)\n'
    for s in $names; do
      iv=$(sentinel_version "$dest/$s")
      if [ "$iv" = "$cur" ]; then
        printf '  %-18s present (%s)\n' "$s" "$iv"
      elif [ ! -d "$SKILLS_SRC" ]; then
        printf '  %-18s present (installed %s)\n' "$s" "$iv"
      elif [ -d "$SKILLS_SRC/$s" ]; then
        printf '  %-18s present, stale (installed %s, source %s) -- re-run install.sh\n' \
          "$s" "$iv" "$cur"
      else
        printf '  %-18s present (installed %s, not in this payload)\n' "$s" "$iv"
      fi
    done
  done
}

main() {
  parse_args "$@"
  case "$ACTION" in
  install) [ -n "$AGENT" ] || prompt_agent ;;
  uninstall) [ -n "$AGENT" ] || die "no --agent given (try --help)" ;;
  list) [ -n "$AGENT" ] || AGENT="all" ;;
  *) die "action $ACTION not implemented yet" ;;
  esac
  case "$AGENT" in
  standard | bob | codex) set -- "$AGENTS_DIR" ;;
  claude) set -- "$CLAUDE_DIR" ;;
  all) set -- "$AGENTS_DIR" "$CLAUDE_DIR" ;;
  *) die "unknown agent: $AGENT" ;;
  esac
  if [ "$ACTION" != list ]; then
    trap cleanup EXIT
    trap 'exit 1' INT TERM
  fi
  case "$ACTION" in
  install)
    if [ "$DRY_RUN" -ne 1 ]; then probe_bzr; fi
    resolve_skills_src
    payload_skills
    do_install "$@"
    ;;
  uninstall) do_uninstall "$@" ;;
  list) do_list "$@" ;;
  esac
}

main "$@"
