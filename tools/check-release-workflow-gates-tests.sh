#!/usr/bin/env bash
# Fixture tests for check-release-workflow-gates.sh. Fixtures are inert YAML
# with fake publisher markers; nothing here runs a workflow or publishes.
set -euo pipefail

SCRIPT_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
CHECKER="$SCRIPT_DIR/check-release-workflow-gates.sh"
FIXTURES=$(mktemp -d)
trap 'rm -r "$FIXTURES"' EXIT

new_fixture() {
  local dir="$FIXTURES/$1"
  mkdir -p "$dir"
  cat >"$dir/release.yml" <<'EOF'
name: Release

on:
  push:
    tags: ['v*']

jobs:
  preflight:
    runs-on: ubuntu-latest
    steps:
      - run: echo fake-version-check
  release:
    needs: preflight
    runs-on: ubuntu-latest
    steps:
      - run: echo fake-release
  installer-smoke:
    needs: release
    runs-on: ubuntu-latest
    steps:
      - run: echo fake-smoke
  crates-io:
    needs: [release, installer-smoke]
    if: ${{ !contains(github.ref_name, '-') }}
    steps:
      - run: cargo publish --dry-run --locked
      - env:
          CARGO_REGISTRY_TOKEN: ${{ secrets.CARGO_REGISTRY_TOKEN }}
        run: cargo publish --locked
  homebrew:
    needs: [release, installer-smoke]
    if: ${{ !contains(github.ref_name, '-') }}
    steps:
      - with:
          token: ${{ secrets.HOMEBREW_TAP_TOKEN }}
        run: echo fake-tap-bump
  bottles:
    needs: homebrew
    if: ${{ !contains(github.ref_name, '-') }}
    steps:
      - run: echo fake-bottles
  bottles-merge:
    needs: bottles
    if: ${{ !contains(github.ref_name, '-') }}
    steps:
      - env:
          HOMEBREW_TAP_TOKEN: ${{ secrets.HOMEBREW_TAP_TOKEN }}
        run: echo fake-tap-push
EOF
  printf 'name: CI\njobs:\n  check:\n    steps:\n      - run: cargo publish --dry-run\n' \
    >"$dir/ci.yml"
  printf '%s\n' "$dir"
}

# Replace exactly one line of a fixture file, failing if it is not present.
replace_line() {
  local file=$1 old=$2 new=$3
  grep -qxF -- "$old" "$file" || {
    echo "fixture line not found in $file: $old" >&2
    return 1
  }
  awk -v old="$old" -v new="$new" '$0 == old && !done { print new; done = 1; next } { print }' \
    "$file" >"$file.tmp"
  mv "$file.tmp" "$file"
}

# Insert a line after the first line equal to the anchor.
insert_after() {
  local file=$1 anchor=$2 line=$3
  grep -qxF -- "$anchor" "$file" || {
    echo "fixture anchor not found in $file: $anchor" >&2
    return 1
  }
  awk -v anchor="$anchor" -v line="$line" \
    '{ print } $0 == anchor && !done { print line; done = 1 }' \
    "$file" >"$file.tmp"
  mv "$file.tmp" "$file"
}

expect_allowed() {
  local name=$1 dir=$2 output
  if ! output=$(bash "$CHECKER" "$dir" 2>&1); then
    echo "expected the release gate check to allow $name; output: $output" >&2
    return 1
  fi
}

expect_rejected() {
  local name=$1 dir=$2 expected=$3 output
  if output=$(bash "$CHECKER" "$dir" 2>&1); then
    echo "expected the release gate check to reject $name" >&2
    return 1
  fi
  if [[ $output != *"$expected"* ]]; then
    echo "rejection of $name lacks '$expected'; output: $output" >&2
    return 1
  fi
}

expect_allowed "gated publishers" "$(new_fixture gated)"
expect_allowed "the repository workflows" "$SCRIPT_DIR/../.github/workflows"

dir=$(new_fixture crates-release-only)
replace_line "$dir/release.yml" "    needs: [release, installer-smoke]" "    needs: release"
expect_rejected "crates-io without installer-smoke" "$dir" \
  "publisher crates-io does not wait for installer-smoke"

dir=$(new_fixture homebrew-release-only)
replace_line "$dir/release.yml" "    needs: [release, installer-smoke]" \
  "    needs: [installer-smoke]"
replace_line "$dir/release.yml" "    needs: [release, installer-smoke]" "    needs: release"
expect_rejected "homebrew without installer-smoke" "$dir" \
  "publisher homebrew does not wait for installer-smoke"

dir=$(new_fixture publisher-always)
replace_line "$dir/release.yml" "    if: \${{ !contains(github.ref_name, '-') }}" \
  "    if: \${{ always() && !contains(github.ref_name, '-') }}"
expect_rejected "a publisher that runs after failure" "$dir" \
  "publisher crates-io must use exactly"

dir=$(new_fixture publisher-prerelease)
replace_line "$dir/release.yml" "    if: \${{ !contains(github.ref_name, '-') }}" "    if: true"
expect_rejected "a publisher without the prerelease guard" "$dir" \
  "publisher crates-io must use exactly"

dir=$(new_fixture upstream-always)
insert_after "$dir/release.yml" "  installer-smoke:" "    if: \${{ always() }}"
expect_rejected "an upstream job that ignores failure" "$dir" \
  "job installer-smoke (upstream of crates-io) overrides failure propagation"

dir=$(new_fixture upstream-continue)
insert_after "$dir/release.yml" "  installer-smoke:" \
  "    continue-on-error: \${{ matrix.os == 'windows-latest' }}"
expect_rejected "an upstream job that continues on error" "$dir" \
  "job installer-smoke (upstream of crates-io) sets continue-on-error"

dir=$(new_fixture upstream-continue-false)
insert_after "$dir/release.yml" "  installer-smoke:" "    continue-on-error: false"
expect_allowed "an upstream job with continue-on-error false" "$dir"

dir=$(new_fixture smoke-step-continue)
insert_after "$dir/release.yml" "      - run: echo fake-smoke" "        continue-on-error: true"
expect_rejected "a smoke step that continues on error" "$dir" \
  "verification job installer-smoke has a step with continue-on-error: true"

dir=$(new_fixture release-step-continue)
insert_after "$dir/release.yml" "      - run: echo fake-release" "        continue-on-error: true"
expect_rejected "a release step that continues on error" "$dir" \
  "verification job release has a step with continue-on-error: true"

dir=$(new_fixture other-step-continue)
insert_after "$dir/release.yml" "      - run: echo fake-bottles" "        continue-on-error: true"
expect_allowed "a warn-only step outside the required jobs" "$dir"

dir=$(new_fixture preflight-step-continue)
insert_after "$dir/release.yml" "      - run: echo fake-version-check" \
  "        continue-on-error: true"
expect_rejected "a preflight step that continues on error" "$dir" \
  "verification job preflight has a step with continue-on-error: true"

dir=$(new_fixture commented-job-key)
printf '%s\n' "  npm:  # extra publisher" "    steps:" "      - run: cargo publish --locked" \
  >>"$dir/release.yml"
expect_rejected "a job key with a trailing comment" "$dir" "unsupported job key form"

dir=$(new_fixture spaced-job-key)
replace_line "$dir/release.yml" "  crates-io:" "  crates-io: "
expect_rejected "a job key with trailing whitespace" "$dir" "unsupported job key form"

dir=$(new_fixture preflight-detached)
replace_line "$dir/release.yml" "    needs: preflight" "    needs: []"
expect_rejected "publishers that do not reach preflight" "$dir" \
  "publisher crates-io does not wait for preflight"

dir=$(new_fixture top-level-secret)
insert_after "$dir/release.yml" "name: Release" "env:"
insert_after "$dir/release.yml" "env:" \
  "  CARGO_REGISTRY_TOKEN: \${{ secrets.CARGO_REGISTRY_TOKEN }}"
expect_rejected "a workflow-level publishing secret" "$dir" \
  "publishing credential or command outside jobs"

dir=$(new_fixture chained-dry-run)
printf '%s\n' "jobs:" "  check:" "    steps:" \
  "      - run: cargo publish --dry-run && cargo publish --locked" >"$dir/other.yml"
expect_rejected "a real publish chained after a dry run" "$dir" \
  "other.yml publishes outside release.yml"

dir=$(new_fixture toolchain-publish)
printf '%s\n' "jobs:" "  check:" "    steps:" "      - run: cargo +stable publish --locked" \
  >"$dir/other.yml"
expect_rejected "a publish with a toolchain override" "$dir" \
  "other.yml publishes outside release.yml"

dir=$(new_fixture separate-crates)
printf 'on: push\njobs:\n  publish:\n    steps:\n      - run: cargo publish --locked\n' \
  >"$dir/publish-crates.yml"
expect_rejected "crates.io publish in another workflow" "$dir" \
  "publish-crates.yml publishes outside release.yml"

dir=$(new_fixture separate-tap)
cat >"$dir/tap.yaml" <<'EOF'
jobs:
  tap:
    env:
      T: ${{ secrets.HOMEBREW_TAP_TOKEN }}
EOF
expect_rejected "a tap credential in another workflow" "$dir" \
  "tap.yaml publishes outside release.yml"

dir=$(new_fixture bracket-secret)
cat >"$dir/other.yml" <<'EOF'
jobs:
  publish:
    env:
      T: ${{ secrets['CARGO_REGISTRY_TOKEN'] }}
EOF
expect_rejected "a bracketed publishing secret in another workflow" "$dir" \
  "other.yml publishes outside release.yml"

dir=$(new_fixture inherited-secrets)
printf '%s\n' "jobs:" "  call:" "    uses: ./.github/workflows/x.yml" "    secrets: inherit" \
  >"$dir/other.yml"
expect_rejected "inherited secrets in another workflow" "$dir" \
  "other.yml publishes outside release.yml"

dir=$(new_fixture dispatch-trigger)
insert_after "$dir/release.yml" "    tags: ['v*']" "  workflow_dispatch:"
expect_rejected "a non-tag trigger" "$dir" "must trigger only on pushed v* tags"

dir=$(new_fixture branch-trigger)
replace_line "$dir/release.yml" "    tags: ['v*']" "    branches: [main]"
expect_rejected "a branch trigger" "$dir" "must trigger only on pushed v* tags"

dir=$(new_fixture no-publisher)
awk '/^  crates-io:$/ { exit } { print }' "$dir/release.yml" >"$dir/release.tmp"
mv "$dir/release.tmp" "$dir/release.yml"
expect_rejected "a workflow with no publisher" "$dir" "no publishing job found"

dir=$(new_fixture block-needs)
replace_line "$dir/release.yml" "    needs: [release, installer-smoke]" "    needs:"
insert_after "$dir/release.yml" "    needs:" "      - release"
expect_rejected "a block-style needs list" "$dir" "unsupported multi-line needs form"

dir=$(new_fixture unknown-upstream)
replace_line "$dir/release.yml" "    needs: bottles" "    needs: [bottles, missing-job]"
expect_rejected "an undefined upstream job" "$dir" \
  "publisher bottles-merge needs unknown job missing-job"

expect_rejected "a missing release workflow" "$FIXTURES/absent" "release.yml not found"

echo "check-release-workflow-gates tests: OK"
