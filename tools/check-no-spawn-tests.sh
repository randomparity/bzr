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
command -v jq >/dev/null || {
  echo "ERROR: jq is required for semantic guard probes; install with brew or apt-get" >&2
  exit 1
}
repo_root=$(cd "$SCRIPT_DIR/.." && pwd)
semantic=$(new_fixture semantic)
if ! (cd "$repo_root" && cargo metadata --locked --format-version 1) \
  >"$semantic/metadata.json" 2>"$semantic/metadata.log"; then
  cat "$semantic/metadata.log" >&2
  echo "update Cargo.lock with the intended dependency change before running semantic probes" >&2
  exit 1
fi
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
      --message-format=json -- -D warnings
  ) >"$semantic/messages.json" 2>"$semantic/clippy.log"
}

printf 'pub async fn sequential() { std::future::ready(()).await; }\n' >"$semantic/src/lib.rs"
if ! check_semantic_fixture; then
  cat "$semantic/clippy.log" >&2
  cat "$semantic/messages.json" >&2
  echo "expected Clippy to allow sequential code; check the pinned toolchain and dependencies" >&2
  exit 1
fi

cp "$SCRIPT_DIR/fixtures/no-spawn.rs" "$semantic/src/lib.rs"
if check_semantic_fixture; then
  echo "expected Clippy to reject semantic concurrency probes" >&2
  exit 1
fi

sed -n 's/^[[:space:]]*\/\/ guard: //p' "$SCRIPT_DIR/fixtures/no-spawn.rs" >"$semantic/guards"
if [[ $(wc -l <"$semantic/guards") -ne 20 ]] ||
  [[ $(sort -u "$semantic/guards" | wc -l) -ne 20 ]]; then
  echo "expected 20 distinct semantic guard probes; restore missing or duplicate markers" >&2
  exit 1
fi

semantic_errors() {
  jq -rse '
  if ([.[] | select(.reason == "build-finished")] | length) != 1 or
     .[-1].reason != "build-finished" or .[-1].success != false
    then error("expected exactly one final unsuccessful Cargo build-finished event") else . end
  | [.[] | select(.reason == "compiler-message" and .message.level == "error") | .message]
  | if length > 0 and all(.[];
      (.code.code == "clippy::disallowed_methods" or
       .code.code == "clippy::disallowed_types" or
       .code.code == "clippy::disallowed_macros") and
      (.message | test("^use of a disallowed (method|type|macro) `[^`\r\n]+`$")))
    then .[].message | capture("`(?<path>[^`\r\n]+)`$").path
    else error("unexpected compiler errors in semantic fixture") end
  ' "$1"
}

if ! semantic_errors "$semantic/messages.json" >"$semantic/rejected"; then
  cat "$semantic/clippy.log" >&2
  cat "$semantic/messages.json" >&2
  echo "semantic probes must fail only with configured Clippy concurrency diagnostics" >&2
  exit 1
fi

while IFS= read -r guard; do
  if ! rg -Fxq "$guard" "$semantic/rejected"; then
    cat "$semantic/clippy.log" >&2
    cat "$semantic/messages.json" >&2
    echo "expected Clippy to reject $guard; restore its disallow entry or repair the probe" >&2
    exit 1
  fi
done <"$semantic/guards"

# Split genuine diagnostics by API so neither component proves every guard.
jq -sc '
  . as $stream
  | [.[] | select(.reason == "compiler-message" and .message.level == "error")]
  | group_by(.message.message) as $groups
  | $groups[0][], $stream[-1], ($groups[1:][][]), $stream[-1]
' "$semantic/messages.json" >"$semantic/concatenated.json"
jq -sc '.[:-1][]' "$semantic/messages.json" >"$semantic/truncated.json"

for invalid in concatenated truncated; do
  if semantic_errors "$semantic/$invalid.json" >"$semantic/oracle.out" 2>"$semantic/oracle.err"; then
    echo "expected diagnostic oracle to reject $invalid Cargo stream" >&2
    exit 1
  fi
done
