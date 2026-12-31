"""Check both installed reporting recipes and weekly snapshots on the same replay."""

import hashlib
import json
import shlex
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path

import installed
from collision import decode
from live_test import digest, require
from receipts import NEW, OLD, exact

NAME = "pm-status"
SAVED = (
    NAME,
    "--product",
    "payments",
    "--target-milestone",
    OLD,
    "--target-milestone",
    NEW,
    "--limit",
    "3",
)
SCOPE = dict(kind="list", product=["payments"], target_milestone=[OLD, NEW], limit=3)
PM = "id,summary,status,assigned_to,target_milestone,last_change_time,whiteboard"
WEEKLY = "id,summary,status,resolution"
FIELDS = WEEKLY + ",target_milestone"
REQUIRED = json.dumps(FIELDS.split(","))
RULES = {"terminal_statuses": ["RESOLVED", "VERIFIED"]}


def expectation(ids, scenario, event):
    from bzr_live.verify import canonical
    from bzr_live.verify.expected import fold
    from bzr_live.verify.runner import split_at

    bugs = fold(split_at(scenario, event)[0]).bugs
    old, moved = canonical.PAYMENTS[event]
    expected = {ids[a]: bugs[a].scalars for a in old | moved}
    require(len(expected) == 37, "wrong payments scope")
    return expected


def check_rows(rows, fields, expected):
    exact(sorted(row["id"] for row in rows), sorted(expected))
    for row in rows:
        exact(sorted(row), sorted(fields.split(",")))
        bug = expected[row["id"]]
        exact(row["target_milestone"], bug["target_milestone"])
        exact(row["summary"], bug["summary"])
        exact(row["status"], bug.get("status", "CONFIRMED"))
        if fields == PM:
            exact(row["assigned_to"], bug["assigned_to"])
        else:
            exact("" if row["resolution"] is None else row["resolution"], bug.get("resolution", ""))


def helpers(local, asset):
    env = {key: local[key] for key in ("HOME", "TMPDIR", "PATH")}

    def run(name, *args, options=(), stdin=None, code=0):
        script = asset("bzr-weekly-status/scripts/" + name)
        command = ["jq", *options, "-f", script] if options else ["sh", script]
        result = subprocess.run(
            [*command, *args], cwd=local["HOME"], env=env, input=stdin, capture_output=True
        )
        require(result.returncode == code, "unexpected weekly helper status")
        if code == 5:
            require(
                not result.stdout
                and result.stderr.rstrip().endswith(b": incompatible snapshot: scope"),
                "missing scope refusal",
            )
        else:
            require(not result.stderr, "unexpected weekly diagnostic")
        return result.stdout

    return run


def collect(session, run, expected):
    """Match the installed named recipes, varying only the name and weekly field extension."""
    local, asset, invoke = session
    home = Path(local["HOME"])

    def recipe(skill, name, fields, suffix, limit):
        text = asset(skill + "/SKILL.md").read_text().replace("\\\n", "")
        lines = [" ".join(line.split()) for line in text.splitlines()]
        show = f"query show {name} --json"
        query = f"query run {name} --fields {fields} {suffix}"
        pair = (f"bzr {show}", f"bzr {query}")
        require(pair in zip(lines, lines[1:]), "missing report recipe")
        definition = home / "definition"
        data = invoke(*show.replace(name, NAME).split(), capture=definition)
        run("validate-json.sh", definition)
        exact(data, dict(SCOPE, name=NAME))
        if fields == WEEKLY:
            fingerprint = run("scope-fingerprint.sh", stdin=json.dumps(data).encode())
            canonical = json.dumps(SCOPE, sort_keys=True, separators=(",", ":")).encode()
            exact(fingerprint.decode(), hashlib.sha256(canonical).hexdigest() + "\n")
            query = query.replace(WEEKLY, FIELDS)
        else:
            fingerprint = b""
        capture = home / skill
        rows = invoke(*shlex.split(query.replace(name, NAME)), capture=capture)
        run("validate-json.sh", capture)
        exact(decode(capture.read_bytes())["meta"]["limit"], limit)
        check_rows(rows, PM if fields == PM else FIELDS, expected)
        return capture, rows, fingerprint.decode().strip()

    recipe("bzr-project-manager-reporting", NAME, PM, "--paginate --json", 3)
    suffix = '--exclude-fields "" --limit 100 --paginate --json'
    return recipe("bzr-weekly-status", "core-weekly", WEEKLY, suffix, 100)


def build(run, collection, current):
    capture, rows, fingerprint = collection
    now = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    options = [
        "-e",
        "--arg",
        "server",
        "rosa",
        "--arg",
        "scope_label",
        NAME,
        "--arg",
        "created_at",
        now,
        "--arg",
        "scope_fingerprint",
        fingerprint,
        "--argjson",
        "fields",
        REQUIRED,
        "--argjson",
        "rules",
        json.dumps(RULES),
    ]
    raw = run("build-snapshot.jq", "--", capture, options=options)
    current.write_bytes(raw)
    run("validate-json.sh", current)
    snapshot = decode(raw)
    exact(
        snapshot,
        dict(
            format_version=1,
            server="rosa",
            scope_label=NAME,
            created_at=now,
            scope_fingerprint=fingerprint,
            fields=sorted(FIELDS.split(",")),
            rules=RULES,
            limitations=[],
            bugs={str(row["id"]): row for row in rows},
        ),
    )
    return snapshot


def check_comparison(report, old, new):
    exact(report["baseline"], old is None)
    for key in (
        "added",
        "removed_from_scope",
        "stale_crossed",
        "attention_unchanged",
        "limitations",
    ):
        exact(report[key], [])
    previous = old["bugs"] if old else {}
    current = new["bugs"]
    transitions = [
        dict(id=i, field=k, before=row[k], after=current[i][k])
        for i, row in previous.items()
        for k in ("status", "resolution", "target_milestone")
        if row[k] != current[i][k]
    ]
    require(isinstance(report["transitions"], list), "invalid weekly transitions")
    exact(installed.normalized(report["transitions"]), installed.normalized(transitions))
    terminal = {"RESOLVED", "VERIFIED"}
    closed = [
        i
        for i, row in previous.items()
        if row["status"] not in terminal and current[i]["status"] in terminal
    ]
    require(isinstance(report["newly_resolved"], list), "invalid weekly closures")
    exact(sorted(report["newly_resolved"]), sorted(closed))
    exact(report["newly_opened"], [])
    if old:
        moves = [t for t in transitions if t["field"] == "target_milestone"]
        require(len(moves) == 10 and len(closed) == 3, "wrong release changes")
        require(all(t["before"] == OLD and t["after"] == NEW for t in moves), "wrong move")
        require(
            all(
                current[i]["status"] in terminal
                for i, r in previous.items()
                if r["status"] in terminal
            ),
            "unexpected reopening",
        )


def compare(run, current, snapshot, baseline):
    options = ["-ne", "--argjson", "required_fields", REQUIRED, "--slurpfile", "current", current]
    script = "compare-snapshots.jq"
    if baseline:
        run("validate-json.sh", baseline)
        old = decode(baseline.read_bytes())
        exact(old["scope_fingerprint"], snapshot["scope_fingerprint"])
        wrong = current.parents[2] / "wrong.json"
        replacement = "0" if old["scope_fingerprint"][0] != "0" else "1"
        wrong.write_text(json.dumps(dict(old, scope_fingerprint=replacement * 64)))
        run("validate-json.sh", wrong)
        run(script, options=[*options, "--slurpfile", "previous", wrong], code=5)
        options.extend(["--slurpfile", "previous", baseline])
    else:
        old = None
        options.extend(["--argjson", "previous", "null"])
    raw = run(script, options=options)
    check_comparison(decode(raw), old, snapshot)
    (current.parent / "comparison.json").write_bytes(raw)


def weekly(run, collection, root, event, prior):
    from payments import ANALYSIS

    staging = root / ".staging" / event
    staging.mkdir(mode=0o700, parents=True)
    current = staging / "snapshot.json"
    snapshot = build(run, collection, current)
    snapshot_hash = digest(current)
    runs = root / "runs"
    baseline = runs / ANALYSIS / "snapshot.json"
    selected = run("select-baseline.sh", current, runs, REQUIRED, code=0 if prior else 1)
    exact(selected.decode(), str(baseline) + "\n" if prior else "")
    latest = root / "latest"
    if prior:
        exact(digest(baseline), prior)
        require(latest.is_symlink() and latest.resolve() == baseline.parent, "wrong prior")
    compare(run, current, snapshot, baseline if prior else None)
    original = [snapshot_hash, digest(staging / "comparison.json")]
    final = runs / event
    result = run("publish-run.sh", root, event, staging)
    exact(result.decode(), str(final) + "\n")
    require(latest.is_symlink() and latest.resolve() == final, "wrong publication")
    exact([digest(final / name) for name in ("snapshot.json", "comparison.json")], original)
    if prior:
        exact(digest(baseline), prior)
        return "reports"
    return original[0]


def exercise(binary, env, ids, scenario, event, *, prior=None):
    """Prove both reports against the verified payments boundary outside restored state."""
    from payments import ANALYSIS, CLEANUP

    print("installed reporting", file=sys.stderr)
    require(event == (CLEANUP if prior else ANALYSIS), "wrong reporting stop")
    expected = expectation(ids, scenario, event)
    with installed.session(binary, env, SAVED) as session:
        local, asset, _ = session
        run = helpers(local, asset)
        collection = collect(session, run, expected)
        return weekly(run, collection, Path.cwd().parent / "weekly", event, prior)
