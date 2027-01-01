# Verify installed release reports

Protect release decisions from missing Bugzilla rows (#1532). Reuse
the installed Python session and one replay. Compare two independent
projections and run the weekly sh and jq helpers from the candidate.

Expected implementation size: 420–720 changed lines (M) — 215–320 reporting and session, 50–100 admission and guide, 155–300 tests.

## Global Constraints

Use the same pinned replay and candidate on macOS or Linux. Preserve Rust
1.89.0, uv Python 3.13 for canonical and 3.11 for triage, both 180-minute
jobs, packaged x86_64 Linux selection and the functional matrix. Use the
installed weekly prerequisites (sh, jq, Python 3.9+, SHA-256 and standard
utilities). No new dependencies, CLI changes, fixture edits or prose grading.

## File map

Under `tests/live/`, extend `installed.py` for shared session management,
add `reporting.py` and `test_reporting.py` for the two installed reads and
weekly baseline, and invoke the probe in `release_checks.py`. Replace the two
release receipts in `live_test.py` and require both new pass lines in
`packaged.py`. Update `test_query_diff.py` and `test_packaged.py` accordingly.
Register the offline test in Makefile check-shell. Document its prerequisites
and signals in `tests/functional/README.md`. No alternative receipt format.

## Task 1. Require a verified comparison in the release replay

The [design](../specs/2026-12-31-release-reports-design.md) protects
the complete search results people rely on. #1514 requires the same
candidate, private state and publication stop when either report fails.

**Interfaces** — extract `installed.session(binary, env, *queries)` yielding
`(local, asset, invoke)`. The existing `installed.exercise` keeps its signature.
Call `reporting.exercise(binary, env, ids, scenario, event, *, prior=None)`
at both stops. Return the baseline digest at analysis and the word
`reports` at cleanup. Use `Path.cwd().parent / "weekly"` beside the fixture.
The existing disposable root cleans up even on refusal.

### Verification

Run `python3 -B tests/live/test_reporting.py` for the first three entries.
Use temporary directories, the shipped helpers, controlled CLI and database
subprocess responses and a fixed fixture as in test_installed.py. Expect OK.

- Mode: focused-test. Session and reads. Red when reporting is absent or a
  dropped row passes. Observations: checksums, installation, profile setup,
  whoami, config capture, installed PM show/run, weekly show/run, final
  config and checksums at each stop. Agreement: private selected binary,
  Rosa, exact filters, complete pages, 37 distinct IDs matching folded
  summaries, statuses and milestones, same config bytes and table results.
  Invalidated by: missing recipe, changed actor, record, count, offset,
  limit, truncation, duplicate, nonzero exit or mutation. Ignore row order.
  Refusal: substitute each later read separately, including at cleanup.
  Test deletion, equal-count replacement, wrong milestone, actor and scope,
  partial metadata, private output on error and changed state. Reuse
  test_installed.py for setup and checksum error paths.
- Mode: focused-test. Weekly helpers. Red if mismatch passes.
  Observations: validated captures, definition fingerprint, built snapshot,
  baseline selection, comparator and published run. Agreement: definition
  digest, validated row map, version, fields, rules, server, report label
  and creation time. At cleanup the analysis digest matches the selected
  prior and both published observations of that baseline. Latest names the
  completed run. Compare the exact multiset of changed fields, terminal
  transitions and empty membership delta. Invalidated by: loss, duplication,
  changed scope, path, data or helper failure. Refusal: alter one helper's
  output at a time, including a valid foreign fingerprint on a private
  copy, a dropped row in the builder, skipped comparison, altered last
  transition and damaged publication. Reject a changed prior independently.
- Mode: focused-test. Failure propagation. Red on missing or repeated evidence.
  Observations: the two probes, strict runner and package receipt. Agreement:
  baseline digest forwarded unchanged and one line per successful stop on
  the selected binary. Invalidated by: missing, duplicate or unsuccessful
  stage. Refusal: remove and repeat one word at a time, simulate failure in
  each caller, preserve fail-fast call counts and no archive output.
  Run `python3 -B tests/live/test_query_diff.py` and
  `python3 -B tests/live/test_packaged.py` and expect OK.
- Mode: task-test-not-applicable. Guide wording has no executable consumer.

### Steps

1. Add the negative controls first. Build fixed 37-row responses with ten
   moves and a tracker closing. Run the focused commands to see the missing
   module and both old receipts accepted. Register the reporting command
   after test_installed.py in Makefile.
2. Move the existing session setup and finally checks to a context manager.
   Keep the old dependency and readiness functions. Pass the cleanup
   search as an argument instead of branching on event inside setup.
   Save the reporting query in its own invocation. Keep the original
   envelope available for weekly capture before returning decoded data.

```python
from contextlib import contextmanager

# Inside session, after configuring the private server
for query in queries:
    invoke("--json", "query", "save", *query)

# Inside invoke(*args, capture=None), after the existing checks
if capture is not None:
    capture.write_bytes(result.stdout)
return reply["data"]

# Inside the existing try/finally that protects the profile
yield local, asset, invoke
```

3. Read installed recipes as fixed templates, joining backslash continuations.
   Match the named show/run forms, substituting pm-status for core-weekly and
   extending weekly fields before execution. Compare each show with the
   prepared list definition. Use the helpers' environment without ROSA_KEY.
   For PM and weekly require the exact field sets and correct page limits.

```python
from receipts import OLD, NEW, exact

SAVED = ("pm-status", "--product", "payments", "--target-milestone", OLD,
         "--target-milestone", NEW, "--limit", "3")
DEFINITION = dict(name="pm-status", kind="list", product=["payments"],
                  target_milestone=[OLD, NEW], limit=3)
PM = "id,summary,status,assigned_to,target_milestone,last_change_time,whiteboard"
FIELDS = "id,summary,status,resolution,target_milestone"
RULES = {"terminal_statuses": ["RESOLVED"]}


def check_rows(rows, fields, expected):
    exact(sorted(r["id"] for r in rows), sorted(expected))
    for row in rows:
        exact(sorted(row), sorted(fields.split(",")))
        for key, value in expected[row["id"]].items():
            exact(row[key], value)
```

Build expected by mapping each alias in canonical.PAYMENTS[event] to
its journal ID, milestone, folded summary and status (default CONFIRMED).
Validate resolution against the fold on weekly rows, allowing null or empty
for no resolution. Reject duplicate IDs before indexing.

4. Run the actual installed scripts via absolute paths. Validate original
   captures with validate-json.sh before jq. Feed the shown definition
   to scope-fingerprint.sh. Cross-check its lowercase SHA-256 against
   compact sorted DEFINITION without name. Pass the capture to the builder.
   Require exact snapshot equality against independent metadata and rows.

```python
fields = json.dumps(FIELDS.split(","))
build = ["jq", "-e", "--arg", "server", "rosa", "--arg", "scope_label", "pm-status",
         "--arg", "created_at", now, "--arg", "scope_fingerprint", fingerprint,
         "--argjson", "fields", fields, "--argjson", "rules", json.dumps(RULES),
         "-f", script("build-snapshot.jq"), "--", capture]
select = ["sh", script("select-baseline.sh"), current, root / "runs", fields]
previous = ["--slurpfile", "previous", baseline] if prior else ["--argjson", "previous", "null"]
compare = ["jq", "-ne", *previous, "--slurpfile", "current", current,
           "--argjson", "required_fields", fields, "-f", script("compare-snapshots.jq")]
publish = ["sh", script("publish-run.sh"), root, event, current.parent]
```

Stage under .staging/event. Require selector exit 1 with no output at
analysis and exit 0 naming the exact baseline at cleanup. Validate inputs,
compare first with no prior, then with the digest-bound snapshot. For the
negative control replace only the copied prior fingerprint with a different
valid digest and require nonzero, empty stdout and the scope diagnostic.
Use the real comparator result to check these field transitions in addition
to baseline, added, removed, newly opened/resolved, stale and limitation fields.

```python
def changes(old, new):
    return [
        dict(id=i, field=k, before=row[k], after=new[i][k])
        for i, row in old.items()
        for k in ("status", "resolution", "target_milestone")
        if row[k] != new[i][k]
    ]
```

Check the ten milestone changes independently against the moved aliases.
Publish snapshot and comparison together. Check latest, both files and
the prior digest after publication.

5. At analysis call the reporting check after installed dependencies and
   before grants. At cleanup pass the prior digest after installed readiness.
   Require these exact receipts and append the reporting pass lines to the
   existing success output and packaged.py requirements.

```python
print("checked receipts snapshots", marker, name, "reports", baseline, token, *sorted(four))
print("checked", result, name, reporting_result)
```

The analysis suffix now carries two lowercase SHA-256 values before the 37
IDs. Forward it unchanged. Add fixed reporting diagnostics to PROBES.
Document `installed reporting baseline passed` and
`installed reporting comparison passed` and weekly prerequisites.
6. Repeat focused commands, `uv run --no-project --python 3.11 python -B -m unittest discover -s tests/live`,
   `make lint` and `make test`. Expect OK and zero exits. Commit the
   integrated change. Run `make functional-test` for 5.0 and
   `make live-canonical` on the committed binary. Require both new lines,
   prior checks and successful cleanup within the existing replay budget.
