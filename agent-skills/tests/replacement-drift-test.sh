#!/bin/sh
set -eu

# shellcheck disable=SC1007
HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
ROOT="$HERE/../.."
scratch=$(mktemp -d)
trap 'rm -r "$scratch"' EXIT
mkdir -p "$scratch/tools" "$scratch/agent-skills" "$scratch/src/skills"
cp "$ROOT/tools/generate-skill-replacement.py" "$scratch/tools/"
cp "$ROOT/src/skills/macos_staging.js" "$ROOT/src/skills/mount_boundary.sh" "$scratch/src/skills/"
tool="$scratch/tools/generate-skill-replacement.py"
outputs='agent-skills/install.sh agent-skills/install.ps1 src/skills/replacement.rs'
for file in $outputs; do cp "$ROOT/$file" "$scratch/$file"; done
python3 "$tool" --check

for file in $outputs; do
  case "$file" in
  *.rs) sed 's/State::DiscardAside),/State::Restore),/' "$ROOT/$file" >"$scratch/$file" ;;
  *.sh) sed 's/inherit_old:ok) echo discard_aside/inherit_old:ok) echo restore/' \
    "$ROOT/$file" >"$scratch/$file" ;;
  *.ps1) sed "s/'inherit_old:ok' { return 'discard_aside' }/'inherit_old:ok' { return 'restore' }/" \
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

# A change to the canonical macOS preflight must invalidate both raw bootstraps.
printf '%s\n' '// changed preflight fixture' >>"$scratch/src/skills/macos_staging.js"
if python3 "$tool" --check >"$scratch/result" 2>&1; then
  echo 'generator accepted stale macOS preflight embeds' >&2
  exit 1
fi
grep -Fq 'agent-skills/install.sh' "$scratch/result"
grep -Fq 'agent-skills/install.ps1' "$scratch/result"
cp "$ROOT/src/skills/macos_staging.js" "$scratch/src/skills/"

# A change to the canonical mount-boundary check must invalidate both raw bootstraps.
printf '%s\n' '# changed mount check fixture' >>"$scratch/src/skills/mount_boundary.sh"
if python3 "$tool" --check >"$scratch/result" 2>&1; then
  echo 'generator accepted stale mount-boundary embeds' >&2
  exit 1
fi
grep -Fq 'agent-skills/install.sh' "$scratch/result"
grep -Fq 'agent-skills/install.ps1' "$scratch/result"
cp "$ROOT/src/skills/mount_boundary.sh" "$scratch/src/skills/"

printf '%s\n' '# END GENERATED REPLACEMENT' >>"$scratch/agent-skills/install.sh"
if python3 "$tool" >"$scratch/result" 2>&1; then
  echo 'generator accepted ambiguous region markers' >&2
  exit 1
fi
grep -Fq 'expected one ordered pair' "$scratch/result"
