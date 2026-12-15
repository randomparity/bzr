# Retry an older release without moving the tap backwards

Keep the tap monotonic when recovering an older crate (#1254).
One shared Actions step checks the local formula at each read.
Use Bash, awk and version sort in the existing release and test jobs.

Expected implementation size: 125–210 changed lines (M) — workflow 55–80, tests 55–100, recovery 15–30

## Global Constraints

Keep ADR 0140 job conditions, permissions and action pins. Support stable
vX.Y.Z tags, Linux and macOS 15 runners and local Bash 3.2. Use local
fixtures only. Release maintainers own live publication.

## File map and interfaces

Extend `.github/workflows/release.yml` and its tests in
`tools/check-release-workflow-gates-tests.sh`. Keep the version format from
`homebrew/bzr.rb.template` and the existing gate caller. Replace the
newest-only retry rule in `RELEASING.md`. No owner changes or migrations.
The step reads `GITHUB_JOB`, `GITHUB_REF_NAME` and `Formula/bzr.rb` and
sets `steps.tap.outputs.publish` only when eligible.

## Task 1. Gate the formula and its bottle consumers together

### Verification

Run `make check-release-workflow` for each focused test below. Expect
failure on the missing step before implementation and OK after it.

- Mode: focused-test. `check_tap` in the test script checks numeric
  ordering, equality, invalid input and the older release skip diagnostic.
- Mode: focused-test. The same fixture exercises both bottle jobs with
  matching and mismatched taps. The wiring check rejects missing aliases
  and ungated steps. Remove one condition locally to confirm rejection.
- Mode: task-test-not-applicable. Recovery guidance is operator judgment
  about original workflow coverage and publication status. No tool
  consumes the wording. Walk both recovery routes against the job graph.

### Steps

1. Insert before the test script's final success message. Use its temporary
   directory and EXIT cleanup. Isolate the shared step from live commands.

```bash
workflow="$SCRIPT_DIR/../.github/workflows/release.yml"
sandbox="$FIXTURES/tap test"
mkdir -p "$sandbox/bin" "$sandbox/tap/Formula"
for tool in awk sort tail; do
  ln -s "$(command -v "$tool")" "$sandbox/bin/$tool"
done
cat >"$sandbox/bin/brew" <<'EOF'
#!/bin/bash
set -euo pipefail
case "$*" in
  "tap randomparity/tap") ;;
  "--repository randomparity/tap") echo "$PWD/tap" ;;
  *) exit 1 ;;
esac
EOF
chmod +x "$sandbox/bin/brew"
awk '/^      - &tap_gate$/ { gate = 1 }
     gate && /^        run: [|]$/ { body = 1; next }
     body && /^ +[^ ]/ && !/^          / { exit }
     body { print substr($0, 11) }' "$workflow" >"$sandbox/gate"
check_tap() (
  cd "$sandbox"
  printf '%s\n' "$2" >tap/Formula/bzr.rb
  : >output
  result=allow
  log=$(env -i PATH="$PWD/bin" GITHUB_JOB="$1" GITHUB_REF_NAME="$3" \
    GITHUB_OUTPUT=output /bin/bash gate 2>&1) || result=error
  if [[ $result == allow && ! -s output ]]; then result=skip; fi
  if [[ $result != "$4" ]] ||
    [[ $result == allow && $(cat output) != publish=true ]] ||
    [[ $result == skip && $log != *Skipping* ]] ||
    [[ $result == error && -s output ]]; then
    echo "Unexpected tap decision for $1 $2 $3, expected $4, got $result ($log)" >&2
    exit 1
  fi
)
for job in homebrew bottles bottles-merge; do
  check_tap "$job" '  version "1.10.0"' v1.9.9 skip
  check_tap "$job" '  version "1.10.0"' v1.10.0 allow
done
check_tap homebrew '  version "1.9.9"' v1.10.0 allow
check_tap bottles '  version "1.9.9"' v1.10.0 skip
check_tap homebrew '' v1.0.0 error
check_tap homebrew '  version "1.2.x"' v1.0.0 error
check_tap homebrew $'  version "1.2.0"\n  version "2.0.0"' v1.0.0 error
check_tap homebrew '  version "1.2.0"' v1.02.0 error
awk -v guard="        if: steps.tap.outputs.publish == 'true'" '
  /^  [a-z-]+:$/ { job = $1; active = 0 }
  /^      - [&*]tap_gate$/ { active = 1; gate[job]++; next }
  active && /^      - / { steps[job]++; next }
  active && $0 == guard { guarded[job]++ }
  END {
    split("homebrew: bottles: bottles-merge:", jobs)
    for (i in jobs) {
      j = jobs[i]
      if (gate[j] != 1 || steps[j] != 2 || guarded[j] != 2) {
        print "Missing tap guard in " j
        exit 1
      }
    }
  }' "$workflow"
```

2. Run the focused command. Insert this step immediately before Render
   formula in `release.yml`. Use `      - *tap_gate` after Homebrew setup
   in both bottle jobs. Remove their previous `brew tap randomparity/tap`
   commands. Put `if: steps.tap.outputs.publish == 'true'` on the two
   following steps in each job, including artifact actions. Add
   `HOMEBREW_NO_AUTO_UPDATE: "1"` to both the build and merge step env
   blocks so subsequent commands keep the local checkout.

```yaml
      - &tap_gate
        name: Check tap version
        id: tap
        run: |
          set -euo pipefail
          tap_dir=tap
          if [[ $GITHUB_JOB != homebrew ]]; then
            brew tap randomparity/tap
            tap_dir=$(brew --repository randomparity/tap)
          fi
          line=$(awk '/^[[:space:]]*version([[:space:]]|$)/' "$tap_dir/Formula/bzr.rb")
          number='(0|[1-9][0-9]*)'
          stable="$number\.$number\.$number"
          declaration="^  version \"($stable)\"$"
          if [[ ! $GITHUB_REF_NAME =~ ^v$stable$ || ! $line =~ $declaration ]]; then
            echo "::error::Check the stable tag and Formula/bzr.rb version declaration."
            exit 1
          fi
          current=${BASH_REMATCH[1]}
          version=${GITHUB_REF_NAME#v}
          newest=$(printf '%s\n' "$current" "$version" | LC_ALL=C sort -V | tail -n 1)
          if [[ $current != "$version" && ( $GITHUB_JOB != homebrew || $newest == "$current" ) ]]; then
            echo "Skipping $GITHUB_JOB for $GITHUB_REF_NAME because the tap has $current."
            exit 0
          fi
          echo "publish=true" >> "$GITHUB_OUTPUT"
```

3. Update recovery guidance. Explain the logged skip, equal retry,
   concurrent push failure and original tag restriction. For a skipped
   unpublished crate, retry failed jobs of guarded tags. For a pre-guard
   older tag, verify release and installer smoke first, then use
   `cargo publish --dry-run --locked` and `cargo publish --locked` from
   that clean tag. Avoid republishing an existing version.
   Close stale bump PRs and skip manual replacement for a superseded tag.
4. Expect OK from `make check-release-workflow` and a clean exit from
   `actionlint .github/workflows/release.yml`,
   `zizmor --offline --min-severity low .github/workflows/release.yml`,
   `make lint`, `make test` and `make functional-test`. Restore the test
   mutation before integration. Commit the workflow, tests and guide
   together. Revert that commit together if rollback is needed.
   Report separate baseline comparisons for bare `actionlint` (SC2336
   in site.yml) and `zizmor --offline .github/workflows/release.yml`
   (informational suggestion for crates.io trusted publishing).
