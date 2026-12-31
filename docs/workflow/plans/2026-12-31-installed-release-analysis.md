# Check installed release analysis on the selected candidate

Detect incomplete release evidence before publication (#1531). Use the Python
runner at two strict stops on one journal. Require independent evidence from
the project and carry the two results into packaged acceptance.

Expected implementation size: 415–740 changed lines (M) — 190–300 probe, 50–90 runner and guide, 175–350 offline controls.

## Global Constraints

Reuse one candidate, the pinned journal and disposable Docker Compose project
on macOS and Linux. Keep Rust 1.89.0, uv Python 3.13 for canonical, Python 3.11
for triage, both 180-minute job limits and packaged x86_64 Linux verification.
No new dependencies, public options, fixture changes or functional phase edits.

## File map

Add `tests/live/installed.py` and `tests/live/test_installed.py` for the two
installed reads and state comparison (C1–C3 of #1531). Extend the two
candidate branches in `tests/live/release_checks.py`, their existing strict
markers in `tests/live/live_test.py` and `tests/live/packaged.py`, and
`tests/live/test_query_diff.py` and `tests/live/test_packaged.py` for C4.
Register the offline suite in Makefile check-shell and describe the two checks
in `tests/functional/README.md`. No caller migration or compatibility route.
Reuse the existing open-grant and cleanup checks. The installed batch read adds
a separate observation and handles the readiness recipe's permissive mode.

## Task 1. Require both installed workflows in the release replay

Keep one candidate and journal as in the
[spec](../specs/2026-12-31-installed-release-analysis-design.md).
C1–C4 jointly protect #1514's release decision. The installed evidence must
match independent Bugzilla expectations before callers can count the case.

**Interfaces** — add `installed.exercise(binary, env, ids, scenario, event, *, histories=None)`
to return `dependencies` or `readiness` only after validated reads. Use the
existing `release_checks.resolved(history)` for each tracker. The shared runner
requires those words in its two receipts and prints the two new pass lines.

### Verification

Use `uv run --no-project --python 3.11 python -B tests/live/test_installed.py`,
`python3 -B tests/live/test_query_diff.py` and
`python3 -B tests/live/test_packaged.py` for their respective entries. Expect
unittest OK. In test_installed.py mock subprocesses and supply fixed stand-ins for external fixture imports
as in test_query_diff.py. Keep validation logic real. Use independent
shapes from phases 18c–18e, the installed templates and journal.

- Mode: focused-test. Isolation and before/after evidence, test_installed.py.
  Red on missing probe or accepting a changed profile or checksum.
  Observations: DB, installation, local setup, whoami, config, reads, config
  and DB. Agreement: one candidate in the verified project, private absolute
  paths, Rosa via the fixture key, same config bytes and numeric checksum for
  each named table. Invalidated by: missing, invalid or changed observation,
  linked or absent helper, child failure. Refusal: substitute each later
  response, mutate the profile or a table, fail the final observation, check
  safe output, cleanup and no success even if a prior assertion also failed.
- Mode: focused-test. Graph, test_installed.py. Red on missing pipeline.
  Observations: fold and IDs, existing links, installed collector, analyzer,
  renderer, product reads. Agreement: seven server-qualified known nodes
  with matching depths, summaries, statuses and products, exact directed
  edges confirmed both ways, complete policy and seven rendered identities.
  Invalidated by: wrong ID, depth, direction, policy, status, product, absent
  edge, duplicate, boundary or partial evidence. Refusal: perturb the collection,
  analysis, rendered export or last product separately. Change one integer hop.
  Credit test_canonical.py for row validation and diagnostic handling.
- Mode: focused-test. Readiness, test_installed.py. Red on missing commands.
  Observations: grants, journal, six single histories, installed
  templates, saved scope show and
  paged run, batched history, paged milestone. Agreement: identical ascending
  IDs, summaries, states, six distinct tracker grants before FIXED, one open
  coordination bug, exact ten moved bugs. Compare flag and resolution
  changes by ID including actor and time as a multiset. Check expected
  field/value pairs from the fold and no such changes for coordination. Invalidated by: scope drift,
  truncated, omitted, foreign or repeated evidence, bad order, skipped
  history. Refusal: alter one call at a time, including a later tracker and
  last moved ID. Drop one request from a single read or batch, alter
  one actor or time, add a coordination change. Reuse test_canonical.py for ties, missing and reversed changes.
- Mode: focused-test. Admission, test_query_diff.py and test_packaged.py.
  Red on accepting either missing marker. Observations: selected binary,
  strict stops, probe words, runner output, package result. Agreement: both
  new lines once and successful completion on that binary. Invalidated by:
  omission, repetition, nonzero exit, wrong identity. Refusal: remove or repeat
  either new word alone in each caller, stale checksum and failed process in
  each existing package tag case. Check fail-fast and no digest publication.
- Mode: task-test-not-applicable. Only the guide's explanation lacks an
  executable reader. Exercise its command below.

### Steps

1. Add the controls above. Run the focused commands to observe red and
   register `python3 -B tests/live/test_installed.py` beside test_blockers.py in
   check-shell. Exercise both marker tests independently.
2. Build the private session in installed.py. Set the configuration and saved
   search before entering the read-only interval. Keep SQL and table names
   fixed. Use the pinned image's internal login, with no credential in argv.
   Use these imports, controls and entry point.

```python
"""Exercise two workflows installed from the selected release binary."""

import json
import re
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

import collision
from live_test import require, run
from receipts import exact

SEARCH = "ALL Release 4.0 blockers"
COORD = "release-4-0-coordination"
TABLES = "bugs bugs_activity dependencies flags longdescs attachments attach_data".split()


def checksums():
    from bzr_live.demo import compose_project_name

    project = compose_project_name(str(Path.cwd()))
    output = run(
        "docker", "compose", "--project-name", project, "exec", "-T", "db",
        "sh", "-ec",
        'MYSQL_PWD="$MARIADB_PASSWORD" exec mariadb -BN -u "$MARIADB_USER" bugs -e "$1"',
        "observe", "CHECKSUM TABLE " + ",".join(TABLES) + " EXTENDED",
        cwd=Path.cwd(),
    )
    rows = output.splitlines()
    require(len(rows) == len(TABLES), "missing checksum")
    for table, row in zip(TABLES, rows):
        require(re.fullmatch(r"bugs\." + table + r"\t[0-9]+", row), "invalid checksum")
    return rows


def exercise(binary, env, ids, scenario, event, *, histories=None):
    from bzr_live.verify.expected import fold
    from bzr_live.verify.runner import split_at
    from payments import ANALYSIS, CLEANUP, ROSA

    require(event in (ANALYSIS, CLEANUP), "wrong release stop")
    bugs = fold(split_at(scenario, event)[0]).bugs
    name = "dependencies" if event == ANALYSIS else "readiness"
    print("installed", name, file=sys.stderr)
    with TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        config = home / "config.toml"
        local = dict(HOME=tmp, TMPDIR=tmp, PATH=env["PATH"], BZR_CONFIG=str(config))
        before = checksums()

        def invoke(*args):
            result = subprocess.run(
                [binary, "--no-input", "--yes", *args], cwd=home, env=local,
                capture_output=True, check=True,
            )
            reply = collision.decode(result.stdout)
            collision.lookup_success(reply, result.stderr)
            if "--permissive" in args:
                require(not result.stderr, "skipped history")
            if "--paginate" in args:
                require(reply["meta"]["truncated"] is False, "partial result")
            return reply["data"]

        try:
            invoke("--json", "skills", "install", "--agent", "codex", "--project", tmp)
            url = f"http://127.0.0.1:{int(env['BZ_PORT'])}/"
            local["ROSA_KEY"] = env["ROSA_KEY"]
            invoke("--json", "config", "set-server", "rosa", "--url", url,
                   "--api-key-env", "ROSA_KEY", "--email", ROSA)
            if event == CLEANUP:
                invoke("--json", "query", "save", "release", "--search", SEARCH)
            actor = invoke("--json", "whoami")
            exact([actor["name"], actor["auth_mode"]], [ROSA, "api_key"])
            original = config.read_bytes()
            require(original, "empty profile")

            def asset(relative):
                path = home / ".agents/skills" / relative
                require(path.resolve(strict=True) == path and path.is_file(), "missing asset")
                return path

            if event == ANALYSIS:
                dependencies(binary, local, asset, invoke, (ids, bugs))
            else:
                readiness(asset, invoke, ids, bugs, histories)
            require(config.read_bytes() == original, "changed profile")
        finally:
            exact(checksums(), before)
    return name
```

3. Run the installed scripts, using the pinned projection to construct the
   independent graph. Match the actual depth-three walk even where edges point
   back toward a dependent.

```python
def dependencies(binary, local, asset, invoke, expected):
    from bzr_live.verify import canonical
    from bzr_live.verify.expected import link_edges, reachable

    ids, bugs = expected
    root = canonical.STOREFRONT
    hops = {root: 0, **reachable(link_edges(bugs), root)}
    require(len(hops) == 7 and hops[canonical.EXPORT] == 3, "wrong release graph")
    home = Path(local["HOME"])
    policy, raw, graph, report = [home / s for s in ("policy", "raw", "graph", "report")]
    settings = dict(direction="both", resolved_mode="include-traverse",
                    resolved_statuses=["RESOLVED"])
    bounds = dict(max_depth=3, max_nodes=20, max_relationships=40)
    scope = dict(server="rosa", ids=[ids[root]], kind="bug-ids")
    policy.write_text(json.dumps(dict(
        bzr=str(binary), servers=["rosa"], scopes=[scope], bounds=bounds,
        restriction=None, stale_after_days=14, **settings,
    )))

    def helper(script, *args):
        path = asset("bzr-dependency-analysis/scripts/" + script)
        subprocess.run([sys.executable, "-I", path, *args], check=True,
                       cwd=home, env=local, capture_output=True)

    helper("collect.py", "--policy", policy, "--output", raw)
    helper("analyze.py", "--input", raw, "--output", graph)
    rows = [
        [ids[a], "rosa", "known", d, bugs[a].scalars["summary"],
         bugs[a].scalars.get("status", "CONFIRMED")]
        for a, d in hops.items()
    ]
    for file, kind in ((raw, "collection"), (graph, "analysis")):
        result = collision.decode(file.read_bytes())
        exact(result["schema"], f"bzr-dependency-{kind}/v1")
        require(result["status"] == "complete" and result["limitations"] == [], "partial graph")
        exact(result["cap"], dict(graph_cap_reached=False, omitted_discovered_identities=0,
                                  omitted_relationships_lower_bound=0, relationship_cap_reached=False,
                                  scope_truncated=False))
        exact(result["bounds"], bounds)
        exact({k: result["policy"][k] for k in settings}, settings)
        exact(result["roots"], [dict(server="rosa", id=ids[root], requested=str(ids[root]))])
        keys = ("id", "server", "state", "depth", "summary", "status")
        exact(sorted([[node[k] for k in keys] for node in result["nodes"]]), sorted(rows))
    edges = sorted((ids[a], ids[b]) for a in hops for b in bugs[a].edges.get("blocks", ()))
    exact(result["edges"], [
        dict(predecessor=dict(id=x, server="rosa"), successor=dict(id=y, server="rosa"),
             observations=["blocks", "depends_on"]) for x, y in edges
    ])
    helper("render.py", "--input", graph, "--format", "markdown", "--output", report)
    inventory = [collision.decode(line)["identity"] for line in report.read_bytes().splitlines()
                 if line.startswith(b"{")]
    exact(sorted(inventory), sorted(f"rosa#{ids[a]}" for a in hops))
    for a in hops:
        detail = invoke("bug", "view", str(ids[a]), "--json", "--fields", "id,product")
        exact(detail, dict(id=ids[a], product=bugs[a].scalars["product"]))
```

4. Use only the installed readiness templates below. Bind literal placeholders
   to reviewed values, repeat IDs and fields as the history recipe requires.
   The existing six open grant checks guard same-second histories.

```python
def readiness(asset, invoke, ids, bugs, histories):
    from bzr_live.verify import canonical
    from payments import CLEANUP

    lines = asset("bzr-release-readiness/SKILL.md").read_text().splitlines()

    def recipe(template, **values):
        require(lines.count("bzr " + template) == 1, "missing installed recipe")
        args = []
        for token in template.split():
            if token.startswith('"$'):
                args.extend(values[token[2:-1]])
            else:
                args.append(token)
        return invoke(*args)

    saved = ["release"]
    show = recipe('query show "$saved_query" --json', saved_query=saved)
    exact(show, dict(name="release", kind="search", quicksearch=SEARCH))
    page = ' --limit 100 --paginate --json --sort bug_id --order asc --fields "$fields"'
    rows = recipe('query run "$saved_query"' + page, saved_query=saved,
                  fields=["id,summary,status,resolution,flags"])
    targets = {ids[a]: a for a in canonical.TRACKERS | {COORD}}
    exact([r["id"] for r in rows], sorted(targets))
    for row in rows:
        alias = targets[row["id"]]
        exact(row["summary"], bugs[alias].scalars["summary"])
        if alias == COORD:
            require(row["status"] == "CONFIRMED" and row["resolution"] in ("", None),
                    "wrong coordination state")
        else:
            exact([row["status"], row["resolution"]], ["RESOLVED", "FIXED"])
            exact([f["status"] for f in row["flags"] if f["name"] == "signoff"], ["+"])
    roots = list(map(str, sorted(targets)))
    changes = recipe(
        'bug history "$id" "$other_id" --field "$field" --since "$baseline" --permissive --json',
        id=roots[:1], other_id=roots[1:], field=["flagtypes.name", "--field", "resolution"],
        baseline=["2000-01-01"],
    )
    fields = ("flagtypes.name", "resolution")
    selected = [
        dict(row, bug_id=ids[a]) for a in canonical.TRACKERS
        for row in histories[ids[a]] if row["field"] in fields
    ]
    expected = [
        [ids[a], c.field, c.value] for a in canonical.TRACKERS
        for c in bugs[a].history if c.field in fields
    ]
    exact(sorted([[r["bug_id"], r["field"], r["new_value"]] for r in changes]), sorted(expected))
    def normalized(records):
        return sorted(json.dumps(r, sort_keys=True) for r in records)
    exact(normalized(changes), normalized(selected))
    moved = recipe('bug list --target-milestone "$milestone"' + page,
                   milestone=["pay-m-4-1"], fields=["id,summary,status,target_milestone"])
    exact(moved, sorted([
        dict(id=ids[a], summary=bugs[a].scalars["summary"], status="CONFIRMED",
             target_milestone="pay-m-4-1") for a in canonical.PAYMENTS[CLEANUP][1]
    ], key=lambda r: r["id"]))
```

5. In release_checks.py after restored analysis probes and before grants,
   and at cleanup before comparison, bind
   `name = installed.exercise(binary, env, ids, scenario, event)` at analysis.
   At cleanup retain `histories[number] = read("history", str(number))["data"]`
   in a fresh dict for the six existing `resolved(histories[number])` calls.
   Supply it to the same exercise with `histories=histories`. Emit
   `print("checked receipts snapshots", marker, name, token, *sorted(four))`
   and `print("checked", result, name)` respectively. Update the matching
   analysis regex and prefix removal in live_test.py to use
   `checked receipts snapshots visibility dependencies `. Require
   `checked comparisons history readiness` at cleanup. Add
   `b"installed dependencies"` and `b"installed readiness"` to PROBES.
   Print `installed dependencies passed` and `installed readiness passed`
   after their respective checks. Add both strings with value zero in
   packaged.py's required map. Document markers and private checks in the guide.
6. Run the three focused commands again. Verify failures when a graph edge,
   a checksum or a required marker escapes validation, then restore guards.
   Run `make lint && make test` and commit on green. Run `make functional-test`
   against the approved 5.0 image, expect zero failures. Exercise a real change
   in a private fixture and expect comparison failure. Run `make live-canonical`
   on a fresh project and require both pass lines, cleanup and
   `live-canonical passed`. Keep private evidence out of Git.
