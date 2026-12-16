#!/usr/bin/env bash
# Run from the checkout root after editing the package version in Cargo.toml.
set -euo pipefail

fail() {
  echo "refresh-version-locks: $*" >&2
  exit 1
}

version=$(awk '
  /^\[/ { package = ($0 == "[package]") }
  package && /^version = "[^"]*"$/ {
    count++; value = $0
    sub(/^version = "/, "", value); sub(/"$/, "", value)
  }
  END { if (count != 1) exit 1; print value }
' Cargo.toml) || fail 'Cargo.toml needs exactly one [package] version; repair the manifest'
numeric='(0|[1-9][0-9]*)'
prerelease='(0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*)'
build='[0-9A-Za-z-]+'
semver="^${numeric}[.]${numeric}[.]$numeric"
semver+="(-$prerelease([.]$prerelease)*)?([+]${build}([.]$build)*)?$"
[[ $version =~ $semver ]] ||
  fail "invalid Cargo.toml package version '$version'; use a Cargo semantic version"

staging=$(mktemp -d)
trap 'rm -r "$staging"' EXIT

stage_lock() {
  local lock=$1 destination=$2
  # Cargo emits the package name before its version. Never ask its resolver to
  # update: even a targeted update can move unrelated compatible Windows edges.
  awk -v version="$version" '
    /^\[/ { bzr = 0 }
    /^name = "bzr"$/ { bzr = 1; packages++ }
    bzr && /^source = / { sourced++ }
    bzr && /^version = / {
      versions++
      if ($0 !~ /^version = "[^"]+"$/) malformed++
      $0 = "version = \"" version "\""
    }
    { print }
    END { if (packages != 1 || versions != 1 || sourced || malformed) exit 1 }
  ' "$lock" >"$destination" ||
    fail "$lock needs one local bzr package/version; repair the lockfile before retrying"
}

stage_lock Cargo.lock "$staging/root"
stage_lock fuzz/Cargo.lock "$staging/fuzz"
cat "$staging/root" >Cargo.lock
cat "$staging/fuzz" >fuzz/Cargo.lock
for manifest in Cargo.toml fuzz/Cargo.toml; do
  cargo metadata --locked --format-version 1 --manifest-path "$manifest" \
    >"$staging/metadata.json" ||
    fail "locked validation failed for $manifest; inspect the version edits and resolve the error"
done
