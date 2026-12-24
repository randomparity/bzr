#!/usr/bin/env bash
set -euo pipefail
script_dir=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$script_dir/.." && pwd)
fixtures=$(mktemp -d)
trap 'rm -r "$fixtures"' EXIT
checker="$script_dir/check-workflow-toolchains.sh"
reset_fixture() {
  cp "$root/.github/workflows/ci-timing.yml" "$fixtures/ci-timing.yml"
  cp "$root/.github/workflows/functional-tests.yml" "$fixtures/functional-tests.yml"
  cp "$root/.github/workflows/release.yml" "$fixtures/release.yml"
}
reject_mutation() {
  local file=$1 pattern=$2 occurrence=$3 operation=${4:-remove}
  awk -v pattern="$pattern" -v occurrence="$occurrence" -v operation="$operation" '
    $0 ~ pattern {
      matched++
      if (matched == occurrence) {
        if (operation == "damage") print $0 " invalid"
        if (operation == "override") {
          print "          RUSTUP_TOOLCHAIN: 1.89.0"
          print
        }
        if (operation == "suffix") {
          sub(/RUSTUP_TOOLCHAIN=stable/, "RUSTUP_TOOLCHAIN=stable-x86_64-unknown-linux-gnu")
          print
        }
        next
      }
    }
    { print }
  ' "$fixtures/$file" >"$fixtures/changed"
  mv "$fixtures/changed" "$fixtures/$file"
  if bash "$checker" "$fixtures" >"$fixtures/output" 2>&1; then
    echo "guard accepted mutation: $file $pattern $occurrence" >&2
    exit 1
  fi
}
reset_fixture
bash "$checker" "$fixtures"
for policy in 'ci-timing.yml 1' 'functional-tests.yml 3' 'release.yml 4'; do
  read -r file count <<<"$policy"
  for ((index = 1; index <= count; index++)); do
    reset_fixture
    reject_mutation "$file" '          toolchain:' "$index"
    reset_fixture
    reject_mutation "$file" 'uses: dtolnay/rust-toolchain@' "$index"
    reset_fixture
    reject_mutation "$file" '          toolchain:' "$index" damage
    reset_fixture
    reject_mutation "$file" 'uses: dtolnay/rust-toolchain@' "$index" damage
  done
  reset_fixture
  reject_mutation "$file" '^  RUSTUP_TOOLCHAIN:' 1
  reset_fixture
  reject_mutation "$file" '^  RUSTUP_TOOLCHAIN:' 1 damage
done
reset_fixture
reject_mutation release.yml '--env RUSTUP_TOOLCHAIN=stable' 1
reset_fixture
reject_mutation release.yml 'rustup toolchain install stable' 1
reset_fixture
reject_mutation release.yml '--env RUSTUP_TOOLCHAIN=stable' 1 suffix
reset_fixture
reject_mutation release.yml '          MACOSX_DEPLOYMENT_TARGET:' 1 override
echo 'workflow toolchain mutations: OK'
