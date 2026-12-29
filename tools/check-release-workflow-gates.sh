#!/usr/bin/env bash
# Verify that every package-publishing job is gated on the GitHub Release and
# the installer smoke matrix (ADR 0140). Usage: check-release-workflow-gates.sh
# [workflows-dir]. Reads only the workflow files; never runs them.
set -euo pipefail

workflows=${1:-.github/workflows}
release="$workflows/release.yml"
stable_guard="\${{ !contains(github.ref_name, '-') }}"
# preflight carries the only tag/Cargo.toml version check.
required_needs=(preflight packaged-live release installer-smoke)
# Jobs whose steps must not tolerate failure: the tag/version check and the
# verification the publishers wait for.
verification_jobs=(preflight packaged-live release installer-smoke)
q="'"
# Publishing credentials in any reference form, or every secret at once.
secret_use="secrets([.]|[[][${q}\"])(CARGO_REGISTRY_TOKEN|HOMEBREW_TAP_TOKEN)"
secret_use+="|secrets:[[:space:]]*inherit|toJSON[(]secrets"
# A real crates.io publish, including a toolchain override such as cargo +stable.
publish_use="cargo([[:space:]]+[+][^[:space:]]+)?[[:space:]]+publish"
# A line chaining commands may hide a real publish behind a dry run.
chained="&&|[|][|]|;"
failures=0

fail() {
  echo "ERROR: $*" >&2
  failures=$((failures + 1))
}

# A publisher is any line using a publishing credential or a real crates.io
# publish. A lone --dry-run publishes nothing, so it is not a publisher.
is_publisher_line() {
  [[ $1 =~ $secret_use ]] ||
    { [[ $1 =~ $publish_use ]] && { [[ ! $1 =~ --dry-run ]] || [[ $1 =~ $chained ]]; }; }
}

if [[ ! -f $release ]]; then
  echo "ERROR: $release not found; pass the workflows directory as the first argument." >&2
  exit 1
fi

for file in "$workflows"/*.yml "$workflows"/*.yaml; do
  [[ -f $file && $file != "$release" ]] || continue
  while IFS= read -r line; do
    if is_publisher_line "$line"; then
      fail "$file publishes outside release.yml: $line"
    fi
  done <"$file"
done

trigger=$(awk '/^on:/ { on = 1; print; next } on && /^[^ ]/ { exit } on && NF { print }' "$release")
expected_trigger=$'on:\n  push:\n    tags: [\'v*\']'
if [[ $trigger != "$expected_trigger" ]]; then
  fail "$release must trigger only on pushed v* tags; found: ${trigger//$'\n'/ | }"
fi

# Check the job graph: every publisher carries the stable-only guard, waits
# (directly or transitively) for each required job, and no upstream job uses a
# status function or continue-on-error, either of which lets a failure count as
# success for the jobs that need it. Inside the required jobs themselves a
# step-level continue-on-error would mask a failed verification the same way.
graph_errors=$(awk -v guard="$stable_guard" -v required="${required_needs[*]}" \
  -v verification="${verification_jobs[*]}" -v secret_use="$secret_use" \
  -v publish_use="$publish_use" -v chained="$chained" '
  function publishes(line) {
    if (line ~ secret_use) return 1
    return line ~ publish_use && (line !~ /--dry-run/ || line ~ chained)
  }
  /^jobs:$/ { in_jobs = 1; next }
  in_jobs && /^[^ #]/ { in_jobs = 0 }
  !in_jobs && publishes($0) { print "publishing credential or command outside jobs: " $0 }
  !in_jobs { next }
  /^  [A-Za-z0-9_-]+:$/ {
    job = substr($0, 3, length($0) - 3); order[++count] = job
    needs[job] = ""; cond[job] = ""; next
  }
  /^  [^ #]/ { print "unsupported job key form: " $0; job = ""; next }
  job == "" { next }
  job == "packaged-live" || job == "release" {
    if (/^ +(- )?if:/) print job " must be unconditional"
    if (/^      - /) step++
    if (/^      - id: replay$/) replay_step = step
    if (/^ +(- run: )?python3 -B tests\/live\/packaged\.py replay( |$)/) {
      replay[job]++
      if (!replay_step || replay_step != step) print "replay must run in the step with id replay"
    }
    if (job == "packaged-live" && $0 == "      sha256: ${{ steps.replay.outputs.sha256 }}") output++
    if ($0 == "          TESTED_SHA256: ${{ needs.packaged-live.outputs.sha256 }}") bound = step
    if (/^          python3 -B tests\/live\/packaged\.py check$/) {
      check[job]++
      checked_step = step
    }
    if (job == "release" && /^          gh release create /) {
      uploads++
      if (output != 1 || bound != step) print "missing replay digest binding"
      if (check[job] != 1 || checked_step != step)
        print "check staged digest before upload"
    }
  }
  /^    needs:/ {
    value = $0; sub(/^    needs:[[:space:]]*/, "", value)
    if (value == "" || value ~ /^[|>]/)
      print "job " job " uses an unsupported multi-line needs form"
    gsub(/[][,]/, " ", value); needs[job] = value; next
  }
  /^    if:/ {
    value = $0; sub(/^    if:[[:space:]]*/, "", value)
    if (value == "" || value ~ /^[|>]/) print "job " job " uses an unsupported multi-line if form"
    cond[job] = value; next
  }
  /^    continue-on-error:/ {
    value = $0; sub(/^    continue-on-error:[[:space:]]*/, "", value)
    if (value != "false") tolerant[job] = value
    next
  }
  /^      +(- )?continue-on-error:/ {
    value = $0; sub(/^ +(- )?continue-on-error:[[:space:]]*/, "", value)
    if (value != "false") step_tolerant[job] = value
  }
  publishes($0) { pub[job] = 1 }
  END {
    if (needs["packaged-live"] != "build") print "packaged-live must wait for build"
    if (needs["release"] != "packaged-live") print "release must wait for packaged-live"
    if (replay["packaged-live"] != 1 || check["release"] != 1 || uploads != 1)
      print "missing packaged replay or release digest check"
    nreq = split(required, req, " ")
    nver = split(verification, ver, " ")
    for (v = 1; v <= nver; v++)
      if (ver[v] in step_tolerant)
        print "verification job " ver[v] " has a step with continue-on-error: " \
          step_tolerant[ver[v]]
    for (i = 1; i <= count; i++) {
      p = order[i]
      if (!(p in pub)) continue
      found++
      if (cond[p] != guard)
        print "publisher " p " must use exactly: if: " guard " (found: " cond[p] ")"
      split("", seen); head = 1; tail = 0; queue[++tail] = p
      while (head <= tail) {
        n = split(needs[queue[head++]], parents, " ")
        for (k = 1; k <= n; k++) {
          a = parents[k]
          if (a in seen) continue
          seen[a] = 1; queue[++tail] = a
          if (!(a in needs)) print "publisher " p " needs unknown job " a
          else if (cond[a] ~ /(always|failure|cancelled|success)\(/)
            print "job " a " (upstream of " p ") overrides failure propagation: " cond[a]
          if (a in tolerant)
            print "job " a " (upstream of " p ") sets continue-on-error: " tolerant[a]
        }
      }
      for (r = 1; r <= nreq; r++)
        if (!(req[r] in seen)) print "publisher " p " does not wait for " req[r]
    }
    if (!found) print "no publishing job found; the gate check has nothing to verify"
  }
' "$release")
if [[ -n $graph_errors ]]; then
  while IFS= read -r error; do
    fail "$release $error"
  done <<<"$graph_errors"
fi

if ((failures > 0)); then
  echo "Package publication requires preflight, packaged-live, release and installer-smoke." >&2
  exit 1
fi
echo "release workflow gates: OK"
