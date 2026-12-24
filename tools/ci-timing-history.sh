#!/usr/bin/env bash
# Fetch workflow run payloads, and read or extend the ci-metrics branch.
# docs/dev/ci-timing.md describes the branch layout.
set -euo pipefail
branch=refs/heads/ci-metrics

branch_tip() { # remote: prints nothing when the branch does not exist
  local tip
  # Command substitution turns errexit off, so return the failure.
  tip=$(git ls-remote "$1" "$branch") || return
  printf '%s\n' "${tip%%[[:space:]]*}"
}

open_tip() { # remote sha dir: an empty sha leaves an unborn branch
  git init --quiet "$3"
  if [[ -n $2 ]]; then
    git -C "$3" fetch --quiet --depth=1 "$1" "$2"
    git -C "$3" checkout --quiet --detach FETCH_HEAD
  fi
}

# Print the branch tip, or nothing when the branch does not exist.
read_history() { # remote output-dir
  local tip checkout series
  tip=$(branch_tip "$1")
  checkout=$scratch/history
  open_tip "$1" "$tip" "$checkout"
  mkdir -p "$2"
  shopt -s nullglob
  for series in ci rust; do
    cat /dev/null "$checkout/$series"-*.jsonl >"$2/$series.jsonl"
  done
  printf '%s\n' "$tip"
}

fetch_runs() { # owner/repository output-dir
  local api=repos/$1/actions workflow event id attempt run
  mkdir -p "$2"
  while read -r workflow event; do
    gh api "$api/workflows/$workflow/runs?branch=main&event=$event&status=completed&per_page=20" \
      --jq '.workflow_runs[] | "\(.id) \(.run_attempt) \(tojson)"' >"$scratch/runs"
    while read -r id attempt run; do
      printf '%s\n' "$run" >"$2/run-$id-$attempt.json"
      gh api "$api/runs/$id/attempts/$attempt/jobs?per_page=100" \
        >"$2/jobs-$id-$attempt.json" </dev/null
    done <"$scratch/runs"
  done <<<$'ci.yml push\nfunctional-tests.yml schedule'
}

# Append on top of the tip that read_history printed. The tip and the records come
# from a job that runs dependency code, while this one holds a write token: use only
# the real branch tip and regular files. The unforced push catches a later move.
publish() { # remote tip records-dir
  local checkout=$scratch/publish current month series
  current=$(branch_tip "$1")
  if [[ $2 != "$current" ]]; then
    echo "ci-metrics is at '$current', not at '$2'; re-run the whole workflow" >&2
    return 1
  fi
  month=$(date -u +%Y-%m)
  open_tip "$1" "$2" "$checkout"
  for series in ci rust; do
    if [[ -L $3/$series.jsonl || -L $checkout/$series-$month.jsonl ]]; then
      echo "refusing a symbolic link for the $series records" >&2
      return 1
    fi
    if [[ -s $3/$series.jsonl ]]; then
      cat "$3/$series.jsonl" >>"$checkout/$series-$month.jsonl"
    fi
  done
  git -C "$checkout" add --all
  if git -C "$checkout" diff --cached --quiet; then
    echo 'no new timing records'
    return
  fi
  git -C "$checkout" -c user.name='github-actions[bot]' \
    -c user.email='41898282+github-actions[bot]@users.noreply.github.com' \
    commit --quiet --message 'Record CI timings'
  git -C "$checkout" push --quiet "$1" "HEAD:$branch"
}

scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
case "${1:-}:$#" in
read:3) read_history "$2" "$3" ;;
fetch:3) fetch_runs "$2" "$3" ;;
publish:4) publish "$2" "$3" "$4" ;;
*)
  echo "usage: $0 read REMOTE DIR | fetch OWNER/REPO DIR | publish REMOTE TIP DIR" >&2
  exit 2
  ;;
esac
