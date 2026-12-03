#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
CHECKER="$SCRIPT_DIR/check-no-spawn.sh"
FIXTURES=$(mktemp -d)
trap 'rm -r "$FIXTURES"' EXIT

new_fixture() {
  local name=$1
  local root="$FIXTURES/$name"
  mkdir -p "$root/src" "$root/docs"
  cp "$SCRIPT_DIR/../clippy.toml" "$root/clippy.toml"
  printf '#[tokio::main(flavor = "current_thread")]\nasync fn main() {}\n' >"$root/src/main.rs"
  printf 'pub fn safe() {}\n' >"$root/src/lib.rs"
  printf '%s\n' "$root"
}

expect_rejected() {
  local name=$1
  local root=$2
  if bash "$CHECKER" "$root" >/dev/null 2>&1; then
    echo "expected check-no-spawn to reject $name" >&2
    return 1
  fi
}

expect_allowed() {
  local name=$1
  local root=$2
  if ! bash "$CHECKER" "$root" >/dev/null 2>&1; then
    echo "expected check-no-spawn to allow $name" >&2
    return 1
  fi
}

missing_main=$(new_fixture missing-main)
rm "$missing_main/src/main.rs"
expect_rejected "missing current-thread runtime" "$missing_main"

wrong_main=$(new_fixture wrong-main)
printf '#[tokio::main(flavor = "multi_thread")]\nasync fn main() {}\n' >"$wrong_main/src/main.rs"
expect_rejected "multi-thread runtime" "$wrong_main"

standalone=$(new_fixture standalone)
rm "$standalone/clippy.toml"
expect_allowed "standalone source scan without semantic configuration" "$standalone"

forbidden=(
  'tokio::spawn(async {})'
  'tokio::task::spawn(async {})'
  'tokio::task::spawn_local(async {})'
  'tokio::task::spawn_blocking(|| {})'
  'tokio::task::LocalSet::new()'
  'tokio::task::JoinSet::new()'
  'tokio::join!(a, b)'
  'tokio::try_join!(a, b)'
  'tokio::select! { _ = a => {} }'
  'FuturesUnordered::new()'
  'stream.buffered(2)'
  'stream.buffer_unordered(2)'
  'stream.for_each_concurrent(2, f)'
  'std::thread::spawn(|| {})'
  'thread::spawn(|| {})'
)

for index in "${!forbidden[@]}"; do
  root=$(new_fixture "forbidden-$index")
  printf '%s\n' "${forbidden[$index]}" >"$root/src/lib.rs"
  expect_rejected "${forbidden[$index]}" "$root"
done

ignored=$(new_fixture ignored-paths)
{
  printf '%s\n' "${forbidden[@]}"
} >"$ignored/src/lib_tests.rs"
{
  printf '%s\n' "${forbidden[@]}"
} >"$ignored/src/test_helpers.rs"
{
  printf '%s\n' "${forbidden[@]}"
} >"$ignored/docs/example.md"
expect_allowed "test and documentation examples" "$ignored"

# Run Cargo from the repository so rust-toolchain.toml selects the same Clippy
# used for production. Reuse its locked dependency versions, including Tokio.
repo_root=$(cd "$SCRIPT_DIR/.." && pwd)
semantic=$(new_fixture semantic)
cp "$repo_root/Cargo.lock" "$semantic/Cargo.lock"
{
  printf '[package]\nname = "no-spawn-policy-probe"\nversion = "0.0.0"\nedition = "2021"\n'
  printf '[dependencies]\n'
  sed -n '/^tokio = /{p;q;}' "$repo_root/Cargo.toml"
} >"$semantic/Cargo.toml"

check_semantic_fixture() {
  (
    cd "$repo_root"
    # The policy already guards LocalRuntime, which requires this fixture-local
    # cfg. Do not change the application's features or compiler configuration.
    unset CARGO_ENCODED_RUSTFLAGS
    export RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }--cfg tokio_unstable"
    CLIPPY_CONF_DIR="$semantic" cargo clippy --manifest-path "$semantic/Cargo.toml" \
      --target-dir "${CARGO_TARGET_DIR:-$repo_root/target}/no-spawn" \
      --message-format=short -- -D warnings
  ) >"$semantic/clippy.log" 2>&1
}

printf 'pub async fn sequential() { std::future::ready(()).await; }\n' >"$semantic/src/lib.rs"
if ! check_semantic_fixture; then
  cat "$semantic/clippy.log" >&2
  echo "expected Clippy to allow sequential code; check the pinned toolchain and dependencies" >&2
  exit 1
fi

cp "$SCRIPT_DIR/fixtures/no-spawn.rs" "$semantic/src/lib.rs"
if check_semantic_fixture; then
  echo "expected Clippy to reject semantic concurrency probes" >&2
  exit 1
fi

while IFS= read -r guard; do
  if ! rg -Fq "\`$guard\`" "$semantic/clippy.log"; then
    cat "$semantic/clippy.log" >&2
    echo "expected Clippy to reject $guard; restore its disallow entry or repair the probe" >&2
    exit 1
  fi
done < <(sed -n 's/^[[:space:]]*\/\/ guard: //p' "$SCRIPT_DIR/fixtures/no-spawn.rs")
