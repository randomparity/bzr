#!/usr/bin/env bash
set -euo pipefail

phases=$(cd "$(dirname "$0")/../tests/functional/phases" && pwd)
scratch=$(mktemp -d)
trap 'rm -f "$scratch"/*; rmdir "$scratch"' EXIT

check_fixture() {
  local phase=$1 variable=$2 template first second
  if [[ $(grep -Ec "^[[:space:]]*${variable}=" "$phases/$phase.sh") != 1 ]]; then
    echo "Expected one assignment for $variable in $phase" >&2
    return 1
  fi
  template=$(sed -n "s|^[[:space:]]*${variable}=\$(mktemp /tmp/\([[:alnum:]_.-]*\))$|\1|p" "$phases/$phase.sh")
  if [[ -z $template ]]; then
    echo "Expected one mktemp template for $variable in $phase" >&2
    return 1
  fi
  first=$(mktemp "$scratch/$template")
  second=$(mktemp "$scratch/$template")
  # GNU mktemp accepts suffixed templates that collide on macOS.
  if [[ $template != *XXXXXX || $first == "$second" ]]; then
    echo "Nonportable fixture template in $phase: $template" >&2
    return 1
  fi
  printf 'first\n' >"$first"
  printf 'second\n' >"$second"
  [[ $(cat "$first") == first && $(cat "$second") == second ]] || {
    echo "Independent writes failed in $phase ($variable)" >&2
    return 1
  }

  if [[ $variable == EDITOR_SCRIPT ]]; then
    # Copy only the literal heredoc. Treat phase commands as data in this guard.
    awk -v start="cat >\"\$EDITOR_SCRIPT\" <<'SH'" -v mode="chmod +x \"\$EDITOR_SCRIPT\"" '
      !body && $0 == start { body = 1; next }
      body && $0 == "SH" {
        closed = (getline > 0 && $0 == mode)
        exit
      }
      body { print }
      END { if (!closed) exit 1 }
    ' "$phases/$phase.sh" >"$first"
    chmod +x "$first"
    if ! cmp -s "$first" - <<'EXPECTED_EDITOR'
#!/bin/sh
: > "$1"
EXPECTED_EDITOR
    then
      echo "Expected the two-line empty editor fixture in $phase" >&2
      return 1
    fi
    "$first" "$second"
    [[ -f $second && ! -s $second ]] || {
      echo "Editor did not empty the input file in $phase ($variable)" >&2
      return 1
    }
    printf 'second\n' >"$second"
  fi

  if ! grep -Eq "^[[:space:]]*rm -f \"[$]${variable}\"$" "$phases/$phase.sh"; then
    echo "Expected single-path cleanup for $variable in $phase" >&2
    return 1
  fi
  rm "$first"
  [[ $(cat "$second") == second ]] || {
    echo "Removing the first file disturbed the second in $phase ($variable)" >&2
    return 1
  }
  rm "$second"
}

check_fixture 02-server-auth _FLAG_SQL
check_fixture 07-groups _GROUP_SQL
check_fixture 08-bugs EDITOR_SCRIPT
for variable in _RU_SQL _RG_SQL _RP_SQL _DG_SQL; do
  check_fixture 08e-bugs-restricted-access "$variable"
done
