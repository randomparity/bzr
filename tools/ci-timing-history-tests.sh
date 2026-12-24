#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
script=$root/tools/ci-timing-history.sh
fixtures=$(mktemp -d)
trap 'rm -rf "$fixtures"' EXIT
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
export GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=user.useConfigOnly GIT_CONFIG_VALUE_0=true
bare=$fixtures/remote.git
remote=file://$bare
git init --quiet --bare "$bare"

fail() {
  echo "ci-timing-history: $1" >&2
  exit 1
}
tip() { git -C "$bare" rev-parse --quiet --verify refs/heads/ci-metrics || true; }
records() { # ci-line rust-line
  rm -rf "$fixtures/records"
  mkdir "$fixtures/records"
  printf '%s' "$1" >"$fixtures/records/ci.jsonl"
  printf '%s' "$2" >"$fixtures/records/rust.jsonl"
}
expect_history() { # ci rust
  local printed
  printed=$(bash "$script" read "$remote" "$fixtures/history")
  [[ $printed == "$(tip)" ]] || fail 'read did not print the branch tip'
  [[ $(<"$fixtures/history/ci.jsonl") == "$1" ]] || fail 'wrong CI history'
  [[ $(<"$fixtures/history/rust.jsonl") == "$2" ]] || fail 'wrong Rust history'
}
expect_refusal() { # base reason
  local before
  before=$(tip)
  if bash "$script" publish "$remote" "$1" "$fixtures/records" 2>"$fixtures/errors"; then
    fail "published on '$1'; expected: $2"
  fi
  grep -qF "$2" "$fixtures/errors" || fail "refused '$1' for another reason than: $2"
  [[ $(tip) == "$before" ]] || fail 'a refused publication moved the branch'
}

expect_history '' ''
records $'ci 1\nci 2\n' ''
bash "$script" publish "$remote" '' "$fixtures/records"
first=$(tip)
[[ $(git -C "$bare" rev-list --count "$first") == 1 ]] || fail 'no orphan first commit'
expect_history $'ci 1\nci 2' ''

# An older month sorts first, and its file stays unchanged.
git clone --quiet --branch ci-metrics "$remote" "$fixtures/old"
printf 'ci 0\n' >"$fixtures/old/ci-2000-01.jsonl"
git -C "$fixtures/old" add --all
git -C "$fixtures/old" -c user.name=test -c user.email=test@example.com commit --quiet -m old
git -C "$fixtures/old" push --quiet origin ci-metrics
second=$(tip)
records $'ci 3\n' $'rust 1\n'
expect_refusal "$first" 're-run the whole workflow'
expect_refusal '' 're-run the whole workflow'
# Any other commit is refused before its files are checked out.
git -C "$fixtures/old" -c user.name=test -c user.email=test@example.com \
  commit --quiet --allow-empty -m ahead
git -C "$fixtures/old" push --quiet origin HEAD:refs/heads/other
expect_refusal "$(git -C "$bare" rev-parse other)" 're-run the whole workflow'
mv "$fixtures/records/ci.jsonl" "$fixtures/records/target"
ln -s target "$fixtures/records/ci.jsonl"
expect_refusal "$second" 'symbolic link'
records $'ci 3\n' $'rust 1\n'
bash "$script" publish "$remote" "$second" "$fixtures/records"
expect_history $'ci 0\nci 1\nci 2\nci 3' 'rust 1'
[[ $(git -C "$bare" rev-parse ci-metrics~1) == "$second" ]] || fail 'history was rewritten'
if git -C "$bare" diff "$second" ci-metrics | grep '^-[^-]'; then
  fail 'a line was removed'
fi

records '' ''
third=$(tip)
bash "$script" publish "$remote" "$third" "$fixtures/records" >/dev/null
[[ $(tip) == "$third" ]] || fail 'an empty publication made a commit'
if bash "$script" read "file://$fixtures/absent.git" "$fixtures/none" 2>/dev/null; then
  fail 'an unreachable remote was read as an empty history'
fi

mkdir "$fixtures/bin"
cat >"$fixtures/bin/gh" <<'STUB'
#!/usr/bin/env bash
filter='branch=main&event=EVENT&status=completed&per_page=20'
case $2 in
"repos/o/r/actions/workflows/ci.yml/runs?${filter/EVENT/push}") echo '11 1 {"id":11, "n":"a b\\n"}' ;;
"repos/o/r/actions/workflows/functional-tests.yml/runs?${filter/EVENT/schedule}") echo '12 3 {"id":12}' ;;
'repos/o/r/actions/runs/11/attempts/1/jobs?per_page=100') echo 'jobs 11' ;;
'repos/o/r/actions/runs/12/attempts/3/jobs?per_page=100') [[ -z ${GH_FAIL:-} ]] && echo 'jobs 12' ;;
*) echo "unexpected request: $2" >&2 && exit 1 ;;
esac
STUB
chmod +x "$fixtures/bin/gh"
PATH=$fixtures/bin:$PATH bash "$script" fetch o/r "$fixtures/api"
[[ $(<"$fixtures/api/run-11-1.json") == '{"id":11, "n":"a b\\n"}' ]] || fail 'run payload changed'
[[ $(<"$fixtures/api/jobs-12-3.json") == 'jobs 12' ]] || fail 'jobs payload missing'
if GH_FAIL=1 PATH=$fixtures/bin:$PATH bash "$script" fetch o/r "$fixtures/api2"; then
  fail 'a failed request was ignored'
fi

# Only the publishing job may write, and only for the schedule on main.
workflow=$root/.github/workflows/ci-timing.yml
publish_job=$(sed -n '/^  publish:$/,$p' "$workflow")
[[ $(grep -c ': write' "$workflow") == 1 ]] || fail 'expected one write permission'
for text in 'contents: write' "github.event_name == 'schedule'" "github.ref == 'refs/heads/main'"; do
  grep -qF "$text" <<<"$publish_job" || fail "publish job lacks: $text"
done
echo 'ci-timing-history: OK'
