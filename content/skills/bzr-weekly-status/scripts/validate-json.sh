#!/bin/sh
set -eu

trap 'exit 3' PIPE
fail() {
  printf 'validate-json: %s\n' "$2" >&2 2>/dev/null || exit 3
  exit "$1"
}
[ "$#" -eq 1 ] || fail 2 invalid-input
command -v python3 >/dev/null 2>&1 || fail 4 validation-unavailable
status=0
python3 -I -S - "$1" >/dev/null 2>&1 <<'PY' || status=$?
import json
import os
import stat
import sys

if sys.version_info < (3, 9):
    sys.exit(4)


def invalid_constant(_token):
    raise ValueError("non-JSON constant")


def check_strings(value):
    pending = [value]
    while pending:
        item = pending.pop()
        if isinstance(item, str):
            item.encode("utf-8", errors="strict")
        elif isinstance(item, (list, tuple)):
            pending.extend(item)


def validate(path):
    if not stat.S_ISREG(os.stat(path).st_mode):
        return 2
    with open(path, "rb") as source:
        text = source.read().decode("utf-8-sig", errors="strict")
    value = json.loads(
        text,
        parse_int=lambda _token: None,
        parse_float=lambda _token: None,
        parse_constant=invalid_constant,
        object_pairs_hook=tuple,
    )
    check_strings(value)
    return 0


try:
    status = validate(sys.argv[1])
except (UnicodeError, ValueError):
    status = 2
except OSError:
    status = 3
except (MemoryError, RecursionError):
    status = 4
except Exception:
    status = 4
sys.exit(status)
PY
case "$status" in
0) exit 0 ;;
2) fail 2 invalid-input ;;
3) fail 3 io-error ;;
*) fail 4 validation-unavailable ;;
esac
