#!/bin/sh
set -eu

# shellcheck disable=SC1007
HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
ROOT="$HERE/../.."
scratch=$(mktemp -d)
trap 'rm -r "$scratch"' EXIT
mkdir -p "$scratch/tools" "$scratch/agent-skills" "$scratch/src/skills"
cp "$ROOT/tools/generate-skill-replacement.py" "$scratch/tools/"
tool="$scratch/tools/generate-skill-replacement.py"
outputs='agent-skills/install.sh agent-skills/install.ps1 src/skills/replacement.rs'
for file in $outputs; do cp "$ROOT/$file" "$scratch/$file"; done
python3 "$tool" --check

for file in $outputs; do
  case "$file" in
  *.rs) sed 's/State::DiscardAside),/State::Restore),/' "$ROOT/$file" >"$scratch/$file" ;;
  *.sh) sed 's/activate_existing:ok) echo discard_aside/activate_existing:ok) echo restore/' \
    "$ROOT/$file" >"$scratch/$file" ;;
  *.ps1) sed "s/'activate_existing:ok' { return 'discard_aside' }/'activate_existing:ok' { return 'restore' }/" \
    "$ROOT/$file" >"$scratch/$file" ;;
  esac
  if python3 "$tool" --check >"$scratch/result" 2>&1; then
    echo "drift check accepted altered output in $file" >&2
    exit 1
  fi
  grep -Fq "$file" "$scratch/result"
  python3 "$tool"
  cmp "$ROOT/$file" "$scratch/$file"
done

printf '%s\n' '# END GENERATED REPLACEMENT' >>"$scratch/agent-skills/install.sh"
if python3 "$tool" >"$scratch/result" 2>&1; then
  echo 'generator accepted ambiguous region markers' >&2
  exit 1
fi
grep -Fq 'expected one ordered pair' "$scratch/result"
