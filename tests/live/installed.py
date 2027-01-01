"""Exercise workflows installed from the selected release binary."""

import json
import re
import subprocess
import sys
from contextlib import contextmanager
from datetime import datetime, timezone
from pathlib import Path
from tempfile import TemporaryDirectory

import collision
from live_test import require, run
from receipts import exact

BASELINE = datetime(2000, 1, 1, tzinfo=timezone.utc)
SEARCH = "ALL Release 4.0 blockers"
COORD = "release-4-0-coordination"
TABLES = "bugs bugs_activity dependencies flags longdescs attachments attach_data".split()


def checksums():
    """Observe persistent bug data inside the verified disposable project."""
    from bzr_live.demo import compose_project_name

    project = compose_project_name(str(Path.cwd()))
    output = run(
        "docker",
        "compose",
        "--project-name",
        project,
        "exec",
        "-T",
        "db",
        "sh",
        "-ec",
        'MYSQL_PWD="$MARIADB_PASSWORD" exec mariadb -BN -u "$MARIADB_USER" bugs -e "$1"',
        "observe",
        "CHECKSUM TABLE " + ",".join(TABLES) + " EXTENDED",
        cwd=Path.cwd(),
    )
    rows = output.splitlines()
    require(len(rows) == len(TABLES), "missing checksum")
    for table, row in zip(TABLES, rows):
        require(re.fullmatch(r"bugs\." + table + r"\t[0-9]+", row), "invalid checksum")
    return rows


def exercise(binary, env, ids, scenario, event, *, histories=None):
    """Install the selected binary's skills in a fresh home and verify one strict stop."""
    from bzr_live.verify.expected import fold
    from bzr_live.verify.runner import split_at
    from payments import ANALYSIS, CLEANUP

    require(event in (ANALYSIS, CLEANUP), "wrong release stop")
    bugs = fold(split_at(scenario, event)[0]).bugs
    name = "dependencies" if event == ANALYSIS else "readiness"
    print("installed", name, file=sys.stderr)
    queries = [("release", "--search", SEARCH)] if event == CLEANUP else []
    with session(binary, env, *queries) as (local, asset, invoke):
        if event == ANALYSIS:
            dependencies(binary, local, asset, invoke, (ids, bugs))
        else:
            readiness(asset, invoke, ids, bugs, histories)
    return name


@contextmanager
def session(binary, env, *queries):
    """Bracket installed reads with private profile and database checks."""
    from payments import ROSA

    with TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        config = home / "config.toml"
        local = dict(HOME=str(home), TMPDIR=str(home), PATH=env["PATH"], BZR_CONFIG=str(config))
        before = checksums()

        def invoke(*args, capture=None):
            result = subprocess.run(
                [binary, "--no-input", "--yes", *args],
                cwd=home,
                env=local,
                capture_output=True,
                check=True,
            )
            reply = collision.decode(result.stdout)
            collision.lookup_success(reply, result.stderr)
            if "--permissive" in args:
                require(not result.stderr, "skipped history")
            if "--paginate" in args:
                meta = reply["meta"]
                exact(meta.get("offset"), 0)
                require(meta["truncated"] is False and "next_offset" not in meta, "partial result")
            if capture is not None:
                capture.write_bytes(result.stdout)
            return reply["data"]

        try:
            invoke("--json", "skills", "install", "--agent", "codex", "--project", str(home))
            url = f"http://127.0.0.1:{int(env['BZ_PORT'])}/"
            local["ROSA_KEY"] = env["ROSA_KEY"]
            invoke(
                "--json",
                "config",
                "set-server",
                "rosa",
                "--url",
                url,
                "--api-key-env",
                "ROSA_KEY",
                "--email",
                ROSA,
            )
            for query in queries:
                invoke("--json", "query", "save", *query)
            actor = invoke("--json", "whoami")
            exact([actor["name"], actor["auth_mode"]], [ROSA, "api_key"])
            require(config.is_file() and not config.is_symlink(), "missing profile")
            original = config.read_bytes()
            require(original, "empty profile")

            def asset(relative):
                path = home / ".agents/skills" / relative
                require(path.resolve(strict=True) == path and path.is_file(), "missing asset")
                return path

            try:
                yield local, asset, invoke
            finally:
                require(
                    not config.is_symlink() and config.read_bytes() == original, "changed profile"
                )
        finally:
            exact(checksums(), before)


def dependencies(binary, local, asset, invoke, expected):
    from bzr_live.verify import canonical
    from bzr_live.verify.expected import link_edges, reachable

    ids, bugs = expected
    root = canonical.STOREFRONT
    hops = {root: 0, **reachable(link_edges(bugs), root)}
    require(len(hops) == 7 and hops[canonical.EXPORT] == 3, "wrong release graph")
    home = Path(local["HOME"])
    policy, raw, graph, report = [home / s for s in ("policy", "raw", "graph", "report")]
    settings = dict(
        direction="both", resolved_mode="include-traverse", resolved_statuses=["RESOLVED"]
    )
    bounds = dict(max_depth=3, max_nodes=20, max_relationships=40)
    scope = dict(server="rosa", ids=[ids[root]], kind="bug-ids")
    policy.write_text(
        json.dumps(
            dict(
                bzr=str(binary),
                servers=["rosa"],
                scopes=[scope],
                bounds=bounds,
                restriction=None,
                stale_after_days=14,
                **settings,
            )
        )
    )

    def helper(script, *args):
        path = asset("bzr-dependency-analysis/scripts/" + script)
        subprocess.run(
            [sys.executable, "-I", path, *args],
            check=True,
            cwd=home,
            env=local,
            capture_output=True,
        )

    helper("collect.py", "--policy", policy, "--output", raw)
    helper("analyze.py", "--input", raw, "--output", graph)
    evidence = collision.decode(raw.read_bytes()), collision.decode(graph.read_bytes())
    check_graph(evidence, expected, hops, settings, bounds)
    helper("render.py", "--input", graph, "--format", "markdown", "--output", report)
    inventory = [
        collision.decode(line)["identity"]
        for line in report.read_bytes().splitlines()
        if line.startswith(b"{")
    ]
    exact(sorted(inventory), sorted(f"rosa#{ids[a]}" for a in hops))
    for a in hops:
        detail = invoke("bug", "view", str(ids[a]), "--json", "--fields", "id,product")
        exact(detail, dict(id=ids[a], product=bugs[a].scalars["product"]))


def normalized(records):
    return sorted(json.dumps(r, sort_keys=True) for r in records)


def check_graph(evidence, expected, hops, settings, bounds):
    """Check the collector and analyzer independently against the scenario projection."""
    from bzr_live.verify import canonical

    root = canonical.STOREFRONT
    ids, bugs = expected
    raw, graph = evidence
    rows = [
        [
            ids[a],
            "rosa",
            "known",
            d,
            bugs[a].scalars["summary"],
            bugs[a].scalars.get("status", "CONFIRMED"),
        ]
        for a, d in hops.items()
    ]
    for result, kind in ((raw, "collection"), (graph, "analysis")):
        exact(result["schema"], f"bzr-dependency-{kind}/v1")
        require(result["status"] == "complete" and result["limitations"] == [], "partial graph")
        exact(
            result["cap"],
            dict(
                graph_cap_reached=False,
                omitted_discovered_identities=0,
                omitted_relationships_lower_bound=0,
                relationship_cap_reached=False,
                scope_truncated=False,
            ),
        )
        exact(result["bounds"], bounds)
        exact({k: result["policy"][k] for k in settings}, settings)
        exact(result["roots"], [dict(server="rosa", id=ids[root], requested=str(ids[root]))])
        keys = ("id", "server", "state", "depth", "summary", "status")
        exact(sorted([[node[k] for k in keys] for node in result["nodes"]]), sorted(rows))
    edges = sorted((ids[a], ids[b]) for a in hops for b in bugs[a].edges.get("blocks", ()))
    observations = []
    for a, b in edges:
        source = dict(id=a, server="rosa")
        target = dict(id=b, server="rosa")
        observations.append(dict(source=source, target=target, field="blocks"))
        observations.append(dict(source=target, target=source, field="depends_on"))
    exact(normalized(raw["observations"]), normalized(observations))
    exact(
        graph["edges"],
        [
            dict(
                predecessor=dict(id=x, server="rosa"),
                successor=dict(id=y, server="rosa"),
                observations=["blocks", "depends_on"],
            )
            for x, y in edges
        ],
    )


def check_times(changes):
    observed = datetime.now(timezone.utc)
    for change in changes:
        stamp = change.get("when")
        require(isinstance(stamp, str), "missing change time")
        try:
            when = collision.instant(stamp)
        except ValueError:
            raise RuntimeError("invalid change time") from None
        require(BASELINE < when <= observed, "change outside history window")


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
    rows = recipe(
        'query run "$saved_query"' + page,
        saved_query=saved,
        fields=["id,summary,status,resolution,flags"],
    )
    targets = {ids[a]: a for a in canonical.TRACKERS | {COORD}}
    exact([r["id"] for r in rows], sorted(targets))
    for row in rows:
        alias = targets[row["id"]]
        exact(row["summary"], bugs[alias].scalars["summary"])
        if alias == COORD:
            exact(row.get("flags"), [])
            require(
                row["status"] == "CONFIRMED" and row["resolution"] in ("", None),
                "wrong coordination state",
            )
        else:
            exact([row["status"], row["resolution"]], ["RESOLVED", "FIXED"])
            exact([f["status"] for f in row["flags"] if f["name"] == "signoff"], ["+"])
    roots = list(map(str, sorted(targets)))
    changes = recipe(
        'bug history "$id" "$other_id" --field "$field" --since "$baseline" --permissive --json',
        id=roots[:1],
        other_id=roots[1:],
        field=["flagtypes.name", "--field", "resolution"],
        baseline=[BASELINE.date().isoformat()],
    )
    check_times(changes)
    fields = ("flagtypes.name", "resolution")
    selected = [
        dict(row, bug_id=ids[a])
        for a in canonical.TRACKERS
        for row in histories[ids[a]]
        if row["field"] in fields
    ]
    expected = [
        [ids[a], c.field, c.value, c.actor + "@harborline.test"]
        for a in canonical.TRACKERS
        for c in bugs[a].history
        if c.field in fields
    ]
    exact(
        sorted([[r["bug_id"], r["field"], r["new_value"], r["who"]] for r in changes]),
        sorted(expected),
    )

    exact(normalized(changes), normalized(selected))
    moved = recipe(
        'bug list --target-milestone "$milestone"' + page,
        milestone=["pay-m-4-1"],
        fields=["id,summary,status,target_milestone"],
    )
    exact(
        moved,
        sorted(
            [
                dict(
                    id=ids[a],
                    summary=bugs[a].scalars["summary"],
                    status="CONFIRMED",
                    target_milestone="pay-m-4-1",
                )
                for a in canonical.PAYMENTS[CLEANUP][1]
            ],
            key=lambda r: r["id"],
        ),
    )
