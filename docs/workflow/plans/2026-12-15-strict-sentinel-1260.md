# Use strict markers for standalone skill replacement

Require the same ownership verdict for replacement and discovery.
The two standalone adapters call their own reader at both existing inspection
states. Rust supplies the reference verdicts for the shared tests. The stack
is POSIX shell, PowerShell and Rust.

Expected implementation size: 180–450 changed lines (L) — adapters, ~90 fixture lines and four suites

## Global Constraints

Keep the binary at Rust 1.89.0. Preserve standalone POSIX sh and PowerShell
(including Windows PowerShell 5.1), checkout and archive installation, and
bootstrap without bzr or a generator. Add no runtime dependencies. Keep
`.bzr-skill-managed`, the two force flags and existing replacement transitions.

## File map

Within `agent-skills/`, change `install.sh` and `install.ps1` candidate checks,
keep generated transitions and list/uninstall callers intact, and explain refusal,
recovery and force in `README.md`. Add raw files under `tests/fixtures/sentinels/`
and a shared runner in `tests/lib.sh` invoked by `tests/installer-test.sh` and
`tests/installer-ps1-test.sh`. Exercise detached failures in
`tests/replacement-fault-test.sh` and `tests/native-replacement.ps1`. Add
the same cases to `src/skills/installer_tests.rs`. Preserve the Rust reader.

## Task 1. Prove ownership at both states across all readers

The three readers share one decision table. Ship the fixtures, both adapter
changes and documentation together so every reader passes the same corpus.

### Interfaces

- Shell `inspect_candidate "$path"` passes the original `$skill` and current
  directory to `sentinel_owns "$path" "$skill"`. Return 0 for owned, 1 for
  invalid, 2 for a read failure. Discovery already skips nonzero results.
- PowerShell `Test-ReplacementCandidate $Context $Path [-Detached]` passes
  `$Path` and the leaf of `$Context.Target` to
  `Test-SentinelOwns $Folder $Skill [-Replacement]`. Rethrow read errors
  during replacement to `Invoke-ReplacementOperation`. Decode failures are invalid.
- Rust `super::has_valid_sentinel(target, skill, &mut super::StdFileOperations)`
  returns `Result<bool>`. Use an isolated temporary directory as target.

### Verification

- Mode: focused-test. For corpus verdicts and replacement, run
  `sh agent-skills/tests/installer-test.sh` and
  `sh agent-skills/tests/installer-ps1-test.sh`. Both initially overwrite
  malformed markers. Require exit 0 from each harness after the fix.
- Mode: focused-test. For reference verdicts run
  `make test-one T=shared_sentinel`. Deliberately invert the expected value,
  observe a mismatch and restore it for a passing result.
- Mode: focused-test. For detached record changes and both initial and detached
  read errors run
  `sh agent-skills/tests/replacement-fault-test.sh` and
  `pwsh -NoProfile -File agent-skills/tests/native-replacement.ps1 -BzrBin target/debug/bzr`.
  The old code activates over invalid records. Require both suites green with
  the original restored on rejection and artifacts retained on uncertain recheck.
- Mode: task-test-not-applicable. README guidance has no executable consumer.
  Compare it with the force and recovery cases by inspection.

### Steps

1. Add raw markers named for their expected skill under `valid/`, `invalid/`
   or `rust-only/` with Git text conversion disabled. Include LF, BOM/CRLF,
   optional final newline, a NUL after the final LF, extra and duplicate fields, empty/missing and wrong
   values, malformed syntax, case, multiple BOM, CR and NUL, numeric skill
   mismatch, 16384 and 16385 bytes. Use a source-version NUL for Rust-only.
   Loop over all three directories in Rust, copying each file as
   `.bzr-skill-managed` before calling the reader.
2. Use `valid/bzr-reference` so checkout detection succeeds. Resolve fixtures from
   `"$HERE/fixtures/sentinels"` and clear both BZR_SKILL_REF and BZR_SKILL_TARBALL_URL.
   In the shared runner create a temporary checkout with a VERSION and copied
   installer, matching payload skill directories with new SKILL.md files,
   and existing directories with old contents and fixture markers. Install
   into the temporary destination. Require mixed failure, valid replacements
   and byte-preserving refusals. Repeat with force and require all replacements.
   Keep list/uninstall coverage. In native fault tests seed a valid marker in
   place of the dummy text. Inject a malformed marker after detach, then
   separately inject a marker read failure during inspection and recheck.
   Expect no detach, an unchanged target, stage cleanup and a read diagnostic
   on initial error. With known metadata and force, require replacement even
   when reading the marker would fail. Run the red checks above.
3. In shell preserve the metadata unknown branch, accept force after that
   check and replace regular-file success with this reader decision.

   ```sh
   if sentinel_owns "$1" "$skill"; then
     outcome=ok
   elif [ "$?" -eq 2 ]; then
     if [ "$state" = recheck ]; then outcome=unknown; fi
     replacement_error "cannot read $1/$SENTINEL"
   else
     replacement_error "REFUSE $1: foreign folder (invalid sentinel); use --force to overwrite"
   fi
   ```

   Keep the size limit. Distinguish command failure from a parser rejection.
   Preserve trailing line breaks and NUL rejection. Compare the skill as text.
4. In PowerShell retain the force-path metadata probe. Replace the
   presence-only test in the ordinary path.

   ```powershell
   $skill = [IO.Path]::GetFileName($Context.Target)
   if (-not (Test-SentinelOwns $Path $skill -Replacement)) {
       $Context.Diagnostics.Add("refusing foreign folder '$Path' (invalid sentinel); use -Force")
       return 'failed'
   }
   ```

   Use `$last -and $line.Length -eq 0` to exempt only a genuinely empty final line.
   Separate byte reads from UTF-8 decoding and propagate only I/O uncertainty.
5. Update the README and repeat the focused checks. Remove temporary roots
   via the harness cleanup traps. Run `python3 tools/generate-skill-replacement.py`
   followed by `python3 tools/generate-skill-replacement.py --check` with no
   transition drift. Run `make lint`, `make skills-test`, `make functional-test`
   and `make test` with exit 0. Review the diff and commit the fix.
