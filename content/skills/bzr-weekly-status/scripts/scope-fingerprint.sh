#!/bin/sh
set -eu
script_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P) || exit 4
validator=$script_dir/validate-json.sh
[ -f "$validator" ] && [ -r "$validator" ] || exit 4
umask 077
work=$(mktemp -d "${TMPDIR:-/tmp}/bzr-scope.XXXXXX") || exit 3
trap 'rm -r -- "$work"' EXIT
trap 'exit 3' HUP INT TERM PIPE
command -v python3 >/dev/null 2>&1 || exit 4
privacy_status=0
python3 -I -S - "$work" >/dev/null 2>&1 <<'PYTHON' || privacy_status=$?
import ctypes
import os
import stat
import subprocess
import sys

if sys.version_info < (3, 9):
    sys.exit(4)


class AttrList(ctypes.Structure):
    _fields_ = [
        ("count", ctypes.c_uint16),
        ("reserved", ctypes.c_uint16),
        ("common", ctypes.c_uint32),
        ("volume", ctypes.c_uint32),
        ("directory", ctypes.c_uint32),
        ("file", ctypes.c_uint32),
        ("fork", ctypes.c_uint32),
    ]


def private_directory(path):
    metadata = os.stat(path)
    if metadata.st_uid != os.geteuid() or stat.S_IMODE(metadata.st_mode) != 0o700:
        return False
    if sys.platform != "darwin":
        return True
    if subprocess.run(["/bin/chmod", "-N", path], check=False).returncode != 0:
        return False
    libc = ctypes.CDLL(None, use_errno=True)
    libc.getattrlist.argtypes = [
        ctypes.c_char_p,
        ctypes.c_void_p,
        ctypes.c_void_p,
        ctypes.c_size_t,
        ctypes.c_ulong,
    ]
    libc.getattrlist.restype = ctypes.c_int
    request = AttrList(5, 0, 0, 0x80004000, 0, 0, 0)  # VOL_INFO | VOL_MOUNTFLAGS
    result = (ctypes.c_uint32 * 2)()
    code = libc.getattrlist(
        os.fsencode(path), ctypes.byref(request), ctypes.byref(result), 8, 0
    )
    return (
        code == 0 and result[0] == 8 and not result[1] & 0x00200000
    )  # IGNORE_OWNERSHIP


try:
    status = 0 if private_directory(sys.argv[1]) else 3
except OSError:
    status = 3
except Exception:
    status = 4
sys.exit(status)
PYTHON
case "$privacy_status" in
0) ;;
3)
  printf 'scope-fingerprint: private temporary storage unavailable\n' >&2 || exit 3
  exit 3
  ;;
*) exit 4 ;;
esac
cat >"$work/input.json" || exit 3
sh "$validator" "$work/input.json" || exit $?
jq -scSj '
  if length == 1 and (.[0] | type) == "object" then .[0]
  else error("query must contain exactly one definition object") end |
  del(.name, .source_url, .created_at, .updated_at) |
  ["product", "component", "status", "assignee", "creator", "priority", "severity",
   "whiteboard", "target_milestone", "version", "op_sys", "platform", "resolution",
   "qa_contact", "url"] as $sets |
  reduce $sets[] as $key (.; if (.[$key] | type) == "array" then .[$key] |= sort else . end) |
  if (.raw_params | type) == "array" then .raw_params |= sort_by(.[0], .[1]) else . end
' -- "$work/input.json" >"$work/canonical.json" || exit $?
if command -v sha256sum >/dev/null 2>&1; then
  sha256sum <"$work/canonical.json" >"$work/hash" || exit $?
elif command -v shasum >/dev/null 2>&1; then
  shasum -a 256 <"$work/canonical.json" >"$work/hash" || exit $?
else
  exit 4
fi
read -r digest _suffix <"$work/hash" || exit 4
case "$digest" in
'' | *[!0123456789abcdef]*) exit 4 ;;
esac
[ "${#digest}" -eq 64 ] || exit 4
printf '%s\n' "$digest" || exit 3
