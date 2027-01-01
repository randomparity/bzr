# Confirm each bulk decision

Protect saved decisions in #1583 by moving a snapshot before its guarded
write. Use shell, jq and the existing CLI. Read one attempt's files at a
time so a later iteration cannot supply an earlier result.

Expected implementation size: 160–320 changed lines (M) — recipe 60–110, fixtures 70–145, phase 30–65.

## Global Constraints

Keep Rust 1.89.0 and the existing shell and jq tooling. Use a private local
sweep with one operator, one server and serial writes. Keep CLI output and
the release-tracking filter unchanged.

## File map

Extend the existing owners in place. The bundled skill owns selection,
guarding and disposition. Its collision harness already extracts the real
examples and substitutes the release filter. Phase 18c owns installation
and live smoke checks. No change to the CLI or caller contract.

## Task 1. Exercise the bundled guarded write and replace exit-only cleanup

Keep Bugzilla updates reliable when a command loses a reply. A saved view
must survive an uncertain write privately and remain out of both rerun loops.

**Interfaces** — In `content/skills/bzr-bulk-triage/SKILL.md`, read
`sweep/bug-ID.json` from `bzr bug view ID --json`. Keep the section 3 jq
program replaceable by the milestone selector. Run one status change per
selected file. Use the existing `recipe NAME` and `expect WHAT ACTUAL EXPECTED`
in `agent-skills/tests/collision-recipe-test.sh`. Extend
`tests/functional/phases/18c-skills-install.sh` after both layouts install.

### Verification

Focused green command for B1–B6 is `bash agent-skills/tests/collision-recipe-test.sh`.
Expect the guard message and exit zero.

- Mode: focused-test. B1/B2/B4 check retention and privacy for the two
  streams. Expect red when exit zero deletes an unknown or missing result.
  Observations: selected view, update exit, stdout data and stderr error.
  Agreement: the saved ID, filename, result ID and single update ID match.
  Invalidated by: a different ID, extra document or record, conflicting
  error, missing result, refusal or uncertainty. Receipt details may be null.
  Refusal: vary each result ID alone, duplicate the record or document, add
  only a conflicting stderr record, or return an unknown on either stream.
- Mode: focused-test. B3/B5/B6 use the existing edit and release cases plus
  interruption. Expect red on a pending snapshot during invocation or another
  attempt after rerun. Observations: listed ID, saved view, preview and
  write selectors, saved timestamp and actual guarded update, next sweep.
  Agreement: use the same saved bug, rule and stamp throughout one decision.
  Invalidated by: a mismatched view, changed status or product, missing guard
  or server edit. Refusal: vary the view ID, eligibility or guard alone,
  simulate a concurrent edit, then rerun without a fresh decision. Repeat
  with a later bug in the same sweep. New reads permit new choices.
- Mode: task-test-not-applicable. Guidance on interpreting history and
  deciding afresh has no automated consumer. Inspect it against ADRs 0285/0286.
  The shell blocks above are executable and covered separately.

### Steps

1. In the harness stub, log IDs after dry runs return and before the guard check.
   Check the input file is already absent at that point. Supply confirmed
   JSON by default and vary the captured output per scenario. For example,

```sh
echo "$id" >>"$STUB/attempts"
if [ -f "sweep/bug-$id.json" ]; then echo "$id" >>"$STUB/pending"; fi
```

   Use these output shapes with the selected numeric ID. For an interruption
   stop the stub before returning a record. Exercise refusal, missing, malformed,
   duplicate, wrong and conflicting output. Include a literal shell command
   as private field content. Check the first report before rerunning for
   privacy and inert text. Change the old failed-4 report to inspect-4.
   Retain on diagnostic-only stderr too, since warnings can mix with errors.

```sh
jq -n --argjson id "$id" --arg outcome "$outcome" \
  '{data:{id:$id, updates:[{id:$id,outcome:$outcome,receipt:null}]}}'
jq -n --argjson id "$id" \
  '{error:{updates:[{id:$id,outcome:"unknown",receipt:null}]}}' >&2
```

   Check saved bytes and attempts before and after another preview and write.

```bash
scenario "unknown"
echo 1 >"$STUB/ids"
recipe bulk-read
cp "$CWD/sweep/bug-1.json" "$STUB/original"
recipe bulk-preview
recipe bulk-write
recipe bulk-preview
recipe bulk-write
expect attempts "$(cat "$STUB/attempts")" 1
cmp "$STUB/original" "$CWD"/sweep/check-1.*/decision.json
```

2. Observe the expected failures with the focused command. Preserve the
   original selection program in both loops. Iterate saved files, including
   the empty-input case. Restrict manual ID lists to the selected files.
   Use this write loop with the same selection prefix in the preview.

```sh
find sweep -type f -name "bug-*.json" | sort | while IFS= read -r snapshot; do
  id=$(jq -r '.data | select(.product == "Foo" and .status == "NEW") | .id' "$snapshot") || continue
  [ "$snapshot" = "sweep/bug-$id.json" ] || continue
  attempt=$(mktemp -d "sweep/check-$id.XXXXXXXX") || break
  mv "$snapshot" "$attempt/decision.json" || break
  stamp=$(jq -er '.data.last_change_time | strings | select(length > 0)' \
    "$attempt/decision.json") || { echo "inspect $id"; continue; }
  rc=0
  bzr bug update "$id" --status ASSIGNED --expect-unchanged-since "$stamp" \
    --json >"$attempt/out" 2>"$attempt/err" || rc=$?
  if [ "$rc" = 0 ] && [ ! -s "$attempt/err" ] &&
    jq -es --argjson id "$id" '
      length == 1 and (.[0] | has("error") | not) and
      (.[0].data | .id == $id and (.updates | type == "array" and length == 1)
       and (.updates[0] | .id == $id and .outcome == "confirmed" and has("receipt")))
    ' "$attempt/out" >/dev/null 2>&1; then
    rm "$attempt/decision.json" "$attempt/out" "$attempt/err" && rmdir "$attempt"
  elif [ "$rc" = 14 ]; then
    echo "recheck $id"
  else
    echo "inspect $id (exit $rc)"
  fi
done
```

   In recovery guidance read `error.updates` from the saved stderr and
   `data.updates` from stdout. Check live history before deciding again.
   Preserve unresolved files through cleanup. Run the focused command again.
3. Run the installed section 3 loops inside the phase 18c disposable
   directory. Select the single fixture ID and use a whiteboard edit for
   a portable mutation. Feed in the raw public view. Use Bash with errexit
   and the harness binary. Count only calls to the update examples.
   A successful first run must clear the input and its attempt. The
   rerun must leave the call count unchanged. Verify live state separately.

```bash
skill="$SKILLS_PROJECT/.agents/skills/bzr-bulk-triage/SKILL.md"
cmp "$REPO_ROOT/content/skills/bzr-bulk-triage/SKILL.md" "$skill" || return 1
id=$(make_bug --product FuncTestProd --component Backend --summary bulk \
  --description bulk --op-sys All --platform All)
[[ $id =~ ^[1-9][0-9]*$ ]] || return 1
mkdir -m 700 sweep || return 1
"$BZR_BIN" --server public bug view "$id" --json >"sweep/bug-$id.json" || return 1
printf '%s\n' 'bzr() { echo "$3" >>calls; "$BZR_BIN" --no-input "$@"; }' >loops
awk '/^## 3\./ { section=1 } /^### / { exit }
  section && /^```/ { code=!code; next }
  section && code { print }' "$skill" |
  sed -e "s/\.product == .*\.status == \"NEW\"/.id == $id/" \
    -e 's/--status ASSIGNED/--whiteboard bulk/g' >>loops || return 1
bash -e loops && bash -e loops || return 1
[[ $(cat calls) == "$id"$'\n'"$id" && -z $(ls -A sweep) ]] || return 1
"$BZR_BIN" --server public bug view "$id" --json | jq -e '.data.whiteboard=="bulk"'
```

4. Run `make skills-test`, `make lint`, `make test` and `make functional-test`.
   Require exit zero and the installed workflow passing. Review the diff and
   commit the skill with its tests. Use only disposable fixtures. The stub
   and functional harness own cleanup. Revert the logical change together
   if needed, without attempting to undo Bugzilla writes.
