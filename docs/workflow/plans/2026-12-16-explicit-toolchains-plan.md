# Explicit toolchains plan

Issue #1194; full-spec; M; denominator 250 changed lines; expected implementation 160 lines.
Spec: ../specs/2026-12-16-explicit-toolchains-design.md. One tightly coupled Cast unit.

1. Add bounded guard plus mutations to the existing check-release-workflow recipe.
   Verification: focused-test; bash tools/check-workflow-toolchains.sh .github/workflows;
   expected red: missing workflow compiler selection. Mutations remove/change installer input,
   workflow environment, action pin/comment and container override and must fail.
2. Update seven action pins/inputs and compiler environments, including the PowerPC container.
   Verification: focused-test, same guard and mutation runner. Real rustup/rustc probes must
   select default MSRV, stable under release environment and 1.89.0 under functional environment.
3. Run assembled guards and quest review/delivery. Documentation verification is
   task-test-not-applicable: human-readable design/provenance has no executable consumer.

No interface, ownership or architecture transition. ADR0177 optional reserved and unused;
this implements an operator choice rather than a new independent architecture decision.
ADR index is not coupled and remains untouched.

## Global Constraints

Preserve targets, dependencies, features, artifacts, permissions, triggers and publishing gates.
Functional compiler 1.89.0; release compiler stable; local MSRV remains 1.89.0.
Use Bash 3.2 and BSD/GNU-compatible awk. No new dependencies.
Expected implementation size: 120–220 changed lines (M) — seven installers, two environments,
container selection and focused guard/mutation tests.

## File map and interfaces

- Modify .github/workflows/functional-tests.yml: global env RUSTUP_TOOLCHAIN: 1.89.0;
  each installer uses d915a31d3cb64096b97269d1c7dd6373c82e7d31, comment v1,
  with.toolchain: 1.89.0.
- Modify .github/workflows/release.yml identically with stable; existing targets input stays.
  Add --env RUSTUP_TOOLCHAIN=stable to docker run. Before cargo build explicitly execute
  rustup toolchain install stable --profile minimal. Change obsolete action-branch comment
  to explain checkout-pin override. Preserve image, flags and native dependencies.
- Add tools/check-workflow-toolchains.sh [workflows-dir]: exit0 on bounded policy, exit1
  with file and remedy on drift. Caller: Makefile check-release-workflow.
- Add tools/check-workflow-toolchains-tests.sh: no arguments; inert copies, no publishers.
- Modify Makefile check-release-workflow: run mutation script, then checker on .github/workflows.
  Existing CI invokes this recipe directly; no CI job change required.

## Complete guard implementation

~~~bash
#!/usr/bin/env bash
set -euo pipefail
workflows=${1:-.github/workflows}
pin='dtolnay/rust-toolchain@d915a31d3cb64096b97269d1c7dd6373c82e7d31  # v1'
for policy in 'functional-tests.yml 1.89.0 3' 'release.yml stable 4'; do
  read -r file compiler count <<<"$policy"
  awk -v compiler="$compiler" -v expected="$count" -v pin="$pin" '
    /^  RUSTUP_TOOLCHAIN:/ {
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
        print FILENAME ": select " compiler " in workflow env and " expected \
          " explicit v1 installer inputs" > "/dev/stderr"
        exit 1
      }
    }
  ' "$workflows/$file"
done
grep -qF -- '--env RUSTUP_TOOLCHAIN=stable' "$workflows/release.yml" || {
  echo 'release.yml: pass RUSTUP_TOOLCHAIN=stable into the PowerPC container' >&2
  exit 1
}
grep -qF 'rustup toolchain install stable --profile minimal && cargo build' \
  "$workflows/release.yml" || {
    echo 'release.yml: install stable before the PowerPC cargo build' >&2
    exit 1
  }
echo 'workflow toolchains: OK'
~~~

## Complete mutation runner implementation

~~~bash
#!/usr/bin/env bash
set -euo pipefail
script_dir=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$script_dir/.." && pwd)
fixtures=$(mktemp -d)
trap 'rm -r "$fixtures"' EXIT
checker="$script_dir/check-workflow-toolchains.sh"
reset_fixture() {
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
for policy in 'functional-tests.yml 3' 'release.yml 4'; do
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
echo 'workflow toolchain mutations: OK'
~~~

## Exact execution and acceptance

Write guard first; bash tools/check-workflow-toolchains.sh .github/workflows must exit1
on missing functional environment. After workflow edits same command must exit0 with
workflow toolchains: OK. Run bash tools/check-workflow-toolchains-tests.sh, expect exit0
and mutation success; 34 removed/damaged contract elements must each produce rejection.
Run env RUSTUP_TOOLCHAIN=stable rustup show active-toolchain and rustc --version; expect
stable-prefixed active toolchain and installed stable version. Repeat with 1.89.0; expect
1.89.0. Without override checkout remains1.89.0. These probes execute no publisher.
Run a native-architecture rust:bookworm container at /workspace with the checkout pin copied
via stdin (Podman VM cannot mount this host checkout path), using the identical
--env RUSTUP_TOOLCHAIN=stable argument; install stable, then rustup show active-toolchain and
rustc --version from /workspace. This isolates compiler precedence from QEMU execution cost;
PowerPC execution remains an unrun release-matrix limitation, declared in PR body.
Run make lint, make check-actionlint, make check-zizmor, make check-commit; expect exit0.
Review diff then commit. Run frozen make functional-test, push via mandatory full-suite hook;
expect exit0. Owned mutation fixtures clean themselves on exit; never execute publishers.
