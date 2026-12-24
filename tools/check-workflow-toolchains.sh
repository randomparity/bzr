#!/usr/bin/env bash
set -euo pipefail
workflows=${1:-.github/workflows}
pin='dtolnay/rust-toolchain@d915a31d3cb64096b97269d1c7dd6373c82e7d31  # v1'
for policy in 'ci-timing.yml 1.89.0 1' 'functional-tests.yml 1.89.0 3' 'release.yml stable 4'; do
  read -r file compiler count <<<"$policy"
  awk -v compiler="$compiler" -v expected="$count" -v pin="$pin" '
    /^[[:space:]]*RUSTUP_TOOLCHAIN:/ {
      if ($0 != "  RUSTUP_TOOLCHAIN: " compiler) bad = 1
      environment++
    }
    /uses: dtolnay\/rust-toolchain@/ {
      installers++
      if ($0 != "      - uses: " pin) bad = 1
      if (getline <= 0 || $0 != "        with:") bad = 1
      if (getline <= 0 || $0 != "          toolchain: " compiler) bad = 1
    }
    END {
      if (bad || installers != expected || environment != 1) {
        print FILENAME ": select " compiler " in one workflow env and " expected \
          " explicit v1 installer inputs" > "/dev/stderr"
        exit 1
      }
    }
  ' "$workflows/$file"
done
if ! grep -qE '^[[:space:]]*docker run .*--env RUSTUP_TOOLCHAIN=stable([[:space:]]|$)' \
  "$workflows/release.yml"; then
  echo 'release.yml: pass RUSTUP_TOOLCHAIN=stable into the PowerPC container' >&2
  exit 1
fi
if ! grep -qF 'rustup toolchain install stable --profile minimal && cargo build' \
  "$workflows/release.yml"; then
  echo 'release.yml: install stable before the PowerPC cargo build' >&2
  exit 1
fi
echo 'workflow toolchains: OK'
