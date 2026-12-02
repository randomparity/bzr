#!/usr/bin/env bash
# Generate one release section from conventional commits.
#
# Runs git-cliff with the repo cliff.toml over PREV_TAG..TAG and inserts the
# tag's reviewed or default security assessment so tools/check-release-security-notes.sh
# accepts the result. Output starts with the "## [version] - date" heading:
# CHANGELOG.md splicing keeps it, while release-note consumers strip line 1
# because GitHub notes carry no heading. If the range contains
# security-relevant commits, generation requires a reviewed assessment: a
# vulnerability disclosure is written by hand, never synthesized.
# Usage: generate-changelog-section.sh TAG PREV_TAG
set -euo pipefail

export LC_ALL=C

readonly NO_VULNERABILITIES='Security assessment: No publicly identified runtime vulnerabilities in bzr were fixed in this release.'
readonly GIT_CLIFF_VERSION='2.14.1'

if (($# != 2)); then
  echo "ERROR: usage: generate-changelog-section.sh TAG PREV_TAG" >&2
  exit 1
fi

tag=$1
prev_tag=$2

for tool in git-cliff git awk; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "ERROR: $tool is required but not installed." >&2
    exit 1
  fi
done

actual_git_cliff_version=$(git-cliff --version)
if [[ $actual_git_cliff_version != "git-cliff $GIT_CLIFF_VERSION" ]]; then
  echo "ERROR: git-cliff $GIT_CLIFF_VERSION is required; found $actual_git_cliff_version." >&2
  exit 1
fi

range="${prev_tag}..${tag}"

script_dir=$(cd "$(dirname "$0")" && pwd)
scratch=$(mktemp -d)
trap 'rm -f "$scratch/assessment" "$scratch/section" "$scratch/body"; rmdir "$scratch"' EXIT
assessment_path="docs/release-assessments/$tag.md"
entry=$(git ls-tree --full-tree "$tag" -- "$assessment_path")
if [[ -n $entry ]]; then
  if [[ $entry != "100644 blob "* ]]; then
    echo "ERROR: $tag:$assessment_path must be a regular Markdown file." >&2
    exit 1
  fi
  git cat-file blob "$tag:$assessment_path" >"$scratch/assessment"
  bash "$script_dir/check-release-security-notes.sh" "$scratch/assessment"
else
  # Consume the entire log. An early grep exit can turn a match into SIGPIPE
  # from git log under pipefail and silently select the default assessment.
  flagged=$(git log "$range" --format='%s' | awk '
    /^(fix|feat)\(security\)|RUSTSEC-|CVE-[0-9]+/ { found = 1 }
    END { print found + 0 }
  ')
  if [[ $flagged == 1 ]]; then
    echo "ERROR: $range requires a reviewed assessment in $assessment_path before tagging." >&2
    exit 1
  fi
  printf '### Security\n\n%s\n' "$NO_VULNERABILITIES" >"$scratch/assessment"
fi

git cliff --config "$script_dir/../cliff.toml" --tag "$tag" "$range" >"$scratch/section"
if ! heading=$(awk '/^## \[/ { print; count++ } END { if (count != 1) exit 1 }' "$scratch/section"); then
  echo "ERROR: git-cliff must produce one release heading for $range." >&2
  exit 1
fi

{
  printf '\n'
  cat "$scratch/assessment"
  printf '\n'
  awk '/^## \[/ { found = 1; next } found { print }' "$scratch/section"
} >"$scratch/body"
bash "$script_dir/check-release-security-notes.sh" "$scratch/body"
printf '%s\n' "$heading"
cat "$scratch/body"
