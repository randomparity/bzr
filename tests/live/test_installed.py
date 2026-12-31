"""Exercise the installed workflows with independent process and fixture responses."""

import io
import json
import subprocess
import sys
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

import installed
import live_test

ANALYSIS, CLEANUP = list(live_test.STOPS)[-2:]
ROSA = "rosa-marin@harborline.test"
BINARY = Path("/selected/bzr")
IDS = {str(n): n for n in range(11, 34)}
IDS["release-4-0-coordination"] = 10
TRACKERS = {str(n) for n in range(11, 17)}
MOVED = {str(n) for n in range(24, 34)}
HOPS = {"17": 1, "18": 1, "19": 1, "20": 2, "21": 2, "22": 3}
LINKS = [(17, 11), (17, 20), (17, 21), (18, 11), (19, 11), (20, 22), (21, 22)]
CHANGES = [
    ("flagtypes.name", "signoff?(reviewer@example.test)"),
    ("flagtypes.name", "signoff+"),
    ("resolution", "FIXED"),
]
TABLES = "bugs bugs_activity dependencies flags longdescs attachments attach_data"
TEMPLATES = """bzr query show "$saved_query" --json
bzr query run "$saved_query" \
--limit 100 --paginate --json --sort bug_id --order asc --fields "$fields"
bzr bug history "$id" "$other_id" --field "$field" --since "$baseline" --permissive --json
bzr bug list --target-milestone "$milestone" \
--limit 100 --paginate --json --sort bug_id --order asc --fields "$fields"
"""


def fixture():
    bugs = {}
    for alias, number in IDS.items():
        scalars = dict(summary=f"bug {number}", product=f"product {number}")
        if alias in HOPS:
            scalars["status"] = "RESOLVED"
        bugs[alias] = SimpleNamespace(
            scalars=scalars,
            edges={"blocks": [str(b) for a, b in LINKS if a == number]},
            history=[SimpleNamespace(field=k, value=v, actor="reviewer") for k, v in CHANGES],
        )
    canonical = SimpleNamespace(
        STOREFRONT="11", EXPORT="22", TRACKERS=TRACKERS, PAYMENTS={CLEANUP: (set(), MOVED)}
    )
    return {
        "payments": SimpleNamespace(ANALYSIS=ANALYSIS, CLEANUP=CLEANUP, ROSA=ROSA),
        "bzr_live.demo": SimpleNamespace(compose_project_name=lambda _: "isolated"),
        "bzr_live.verify": SimpleNamespace(canonical=canonical),
        "bzr_live.verify.runner": SimpleNamespace(split_at=lambda s, event: (event, None)),
        "bzr_live.verify.expected": SimpleNamespace(
            fold=lambda _: SimpleNamespace(bugs=bugs),
            link_edges=lambda b: b,
            reachable=lambda b, root: HOPS,
        ),
    }


def history():
    return {
        n: [
            dict(
                field=k, new_value=v, who="reviewer@harborline.test", when=f"2001-12-01T00:00:0{i}Z"
            )
            for i, (k, v) in enumerate(CHANGES)
        ]
        for n in range(11, 17)
    }


def node(number):
    return dict(id=number, server="rosa")


def graph(kind):
    nodes = [
        dict(
            node(i),
            summary=f"bug {i}",
            depth=d,
            state="known",
            status="CONFIRMED" if i == 11 else "RESOLVED",
        )
        for i, d in zip([11, 17, 18, 19, 20, 21, 22], [0, 1, 1, 1, 2, 2, 3])
    ]
    return dict(
        schema=f"bzr-dependency-{kind}/v1",
        roots=[dict(node(11), requested="11")],
        status="complete",
        limitations=[],
        nodes=nodes,
        policy=dict(
            direction="both", resolved_mode="include-traverse", resolved_statuses=["RESOLVED"]
        ),
        bounds=dict(max_depth=3, max_nodes=20, max_relationships=40),
        cap=dict(
            scope_truncated=False,
            graph_cap_reached=False,
            omitted_discovered_identities=0,
            relationship_cap_reached=False,
            omitted_relationships_lower_bound=0,
        ),
    )


def responses():
    raw = graph("collection")
    raw["observations"] = [
        dict(source=node(x), target=node(y), field=f)
        for a, b in LINKS
        for x, y, f in ((b, a, "depends_on"), (a, b, "blocks"))
    ]
    analysis = graph("analysis")
    analysis["edges"] = [
        dict(predecessor=node(a), successor=node(b), observations=["blocks", "depends_on"])
        for a, b in LINKS
    ]
    trackers = [
        dict(
            id=n,
            summary=f"bug {n}",
            status="RESOLVED",
            resolution="FIXED",
            flags=[dict(name="signoff", status="+")],
        )
        for n in range(11, 17)
    ]
    coord = dict(id=10, summary="bug 10", status="CONFIRMED", resolution="", flags=[])
    moved = [
        dict(id=n, summary=f"bug {n}", status="CONFIRMED", target_milestone="pay-m-4-1")
        for n in range(24, 34)
    ]
    return dict(
        collect=raw,
        analyze=analysis,
        render=[dict(identity=f"rosa#{n}") for n in [11, 17, 18, 19, 20, 21, 22]],
        whoami=dict(name=ROSA, auth_mode="api_key"),
        show=dict(name="release", kind="search", quicksearch="ALL Release 4.0 blockers"),
        run=[coord, *trackers],
        list=moved,
        history=[dict(change, bug_id=n) for n, rows in history().items() for change in rows],
        view={n: dict(id=n, product=f"product {n}") for n in [11, 17, 18, 19, 20, 21, 22]},
    )


class InstalledTest(unittest.TestCase):
    def database(self, args):
        self.assertEqual(args[1:7], ("compose", "--project-name", "isolated", "exec", "-T", "db"))
        self.assertEqual(args[-1], "CHECKSUM TABLE " + TABLES.replace(" ", ",") + " EXTENDED")
        self.reads += 1
        rows = [f"bugs.{name}\t123" for name in TABLES.split()]
        if self.reads == 2:
            if self.fault == "missing":
                rows.pop()
            if self.fault == "changed":
                rows[-1] = "bugs.attach_data\t321"
            if self.fault in ("invalid", "both"):
                rows[1] = "bugs.bugs_activity\tNULL"
            if self.fault == "failure":
                return subprocess.CompletedProcess(args, 1, b"", b"private")
        return subprocess.CompletedProcess(args, 0, "\n".join(rows).encode(), b"")

    def install(self, home):
        root = home / ".agents/skills"
        scripts = root / "bzr-dependency-analysis/scripts"
        scripts.mkdir(parents=True)
        for script in ("collect", "analyze", "render"):
            (scripts / f"{script}.py").touch()
        skill = root / "bzr-release-readiness/SKILL.md"
        skill.parent.mkdir()
        if self.fault == "linked":
            skill.symlink_to(scripts / "collect.py")
        elif self.fault != "absent":
            skill.write_text(TEMPLATES if self.fault != "recipe" else TEMPLATES.replace("100", "5"))

    def helper(self, args):
        self.assertEqual(args[:2], [sys.executable, "-I"])
        self.assertTrue(args[2].is_relative_to(self.home / ".agents/skills"))
        script = args[2].stem
        if script == "collect":
            policy = json.loads(args[4].read_text())
            self.assertEqual(policy["bzr"], str(BINARY))
            self.assertEqual(policy["scopes"], [dict(server="rosa", ids=[11], kind="bug-ids")])
            self.assertEqual(policy["resolved_mode"], "include-traverse")
        if self.fault == "helper" and script == "analyze":
            raise subprocess.CalledProcessError(1, args, stderr=b"private")
        result = self.reply[script]
        text = "\n".join(map(json.dumps, result)) if script == "render" else json.dumps(result)
        args[-1].write_text(text)

    def child(self, args, *, cwd, env, capture_output, **kwargs):
        self.assertTrue(capture_output)
        if args[0] == "docker":
            return self.database(args)
        self.assertTrue(kwargs["check"])
        self.assertEqual(self.reads, 1)
        self.home = Path(cwd)
        self.assertEqual(self.home, Path(env["HOME"]).resolve())
        self.assertNotIn("BZR_SERVER", env)
        if args[0] == sys.executable:
            return self.helper(args)
        self.assertEqual(args[:3], [BINARY, "--no-input", "--yes"])
        verb = next(
            word for word in args[3:] if word in {*self.reply, "install", "set-server", "save"}
        )
        return self.respond(verb, args, env)

    def respond(self, verb, args, env):
        config = Path(env["BZR_CONFIG"])
        self.assertEqual(config.parent, self.home)
        data = self.reply.get(verb, {})
        if verb == "install":
            self.assertEqual(self.home, Path(args[-1]).resolve())
            self.install(self.home)
        elif verb == "set-server":
            self.assertIn("http://127.0.0.1:8123/", args)
            self.assertIn("ROSA_KEY", args)
            self.assertEqual(env["ROSA_KEY"], "private")
            config.write_text("private")
        elif verb == "history":
            self.assertEqual(args[5:12], list(map(str, range(10, 17))))
            self.assertIn("--permissive", args)
        elif verb == "view":
            data = data[int(args[5])]
        if verb == "list" and self.fault in ("profile", "both"):
            config.write_text("changed")
        stderr = b"private" if verb == "history" and self.fault == "skip" else b""
        output = json.dumps(dict(data=data, meta=self.metadata(verb))).encode()
        return subprocess.CompletedProcess(args, 0, output, stderr)

    def metadata(self, verb):
        meta = dict(truncated=self.fault == "truncate-" + verb, offset=0)
        if self.fault == "offset-" + verb:
            meta["offset"] = 1
        if self.fault == "missing-" + verb:
            del meta["offset"]
        if self.fault == "boolean-" + verb:
            meta["offset"] = False
        if self.fault == "next-" + verb:
            meta["next_offset"] = 100
        return meta

    def exercise(self, event, *, fault="", change=None, timing=None):
        self.reads, self.fault, self.reply = 0, fault, responses()
        if change:
            change(self.reply)
        histories = history()
        if timing:
            index, stamp = timing
            for row in (histories[16][index], self.reply["history"][-3 + index]):
                if stamp is None:
                    del row["when"]
                else:
                    row["when"] = stamp
        if fault == "single":
            histories[16].pop(0)
        env = dict(BZ_PORT="8123", ROSA_KEY="private", PATH="/bin", BZR_SERVER="personal")
        stream = io.StringIO()
        try:
            with (
                redirect_stdout(stream),
                redirect_stderr(stream),
                patch.dict(sys.modules, fixture()),
                patch("subprocess.run", side_effect=self.child),
            ):
                return installed.exercise(BINARY, env, IDS, None, event, histories=histories)
        finally:
            self.assertEqual(self.reads, 2)
            self.assertFalse(self.home.exists())
            self.assertNotIn("private", stream.getvalue())

    def test_isolation(self):
        for fault in (
            "changed",
            "failure",
            "invalid",
            "missing",
            "profile",
            "recipe",
            "absent",
            "linked",
        ):
            with self.subTest(fault=fault), self.assertRaises((RuntimeError, FileNotFoundError)):
                self.exercise(CLEANUP, fault=fault)
        with self.assertRaisesRegex(RuntimeError, "invalid checksum"):
            self.exercise(CLEANUP, fault="both")
        with self.assertRaises(subprocess.CalledProcessError):
            self.exercise(ANALYSIS, fault="helper")

    def test_dependencies(self):
        self.assertEqual(self.exercise(ANALYSIS), "dependencies")
        for change in (
            lambda r: r["whoami"].update(name="other"),
            lambda r: r["collect"]["nodes"][-1].update(depth=2),
            lambda r: r["collect"]["nodes"][1].update(state="boundary"),
            lambda r: r["collect"]["policy"].update(resolved_mode="exclude"),
            lambda r: r["collect"]["observations"].pop(),
            lambda r: r["collect"]["cap"].update(scope_truncated=True),
            lambda r: r["analyze"].update(status="partial"),
            lambda r: r["analyze"]["nodes"].append(r["analyze"]["nodes"][0]),
            lambda r: r["analyze"]["nodes"][-1].update(server="other"),
            lambda r: r["analyze"]["nodes"][-1].update(status="CONFIRMED"),
            lambda r: r["analyze"]["edges"].pop(),
            lambda r: r["analyze"]["edges"][-1].update(successor=node(11)),
            lambda r: r["analyze"]["edges"][0]["observations"].pop(),
            lambda r: r["render"][-1].update(identity="rosa#23"),
            lambda r: r["view"][22].update(product="other"),
        ):
            with self.subTest(line=change.__code__.co_firstlineno), self.assertRaises(RuntimeError):
                self.exercise(ANALYSIS, change=change)

    def test_matching_history_times(self):
        for index, stamp in (
            (0, None),
            (0, ""),
            (0, "2001-01-01T00:00:00"),
            (1, "1999-12-31T23:59:59Z"),
            (1, "2000-01-01T01:00:00+01:00"),
            (2, "9999-01-01T00:00:00Z"),
        ):
            with self.subTest(stamp=stamp), self.assertRaises(RuntimeError):
                self.exercise(CLEANUP, timing=(index, stamp))
        self.assertEqual(self.exercise(CLEANUP, timing=(2, "2001-12-01T00:00:01Z")), "readiness")

    def test_readiness(self):
        self.assertEqual(self.exercise(CLEANUP), "readiness")
        for verb in ("run", "list"):
            for fault in ("offset", "missing", "boolean", "next", "truncate"):
                with self.subTest(verb=verb, fault=fault), self.assertRaises(RuntimeError):
                    self.exercise(CLEANUP, fault=f"{fault}-{verb}")
        for fault in ("single", "skip"):
            with self.subTest(fault=fault), self.assertRaises(RuntimeError):
                self.exercise(CLEANUP, fault=fault)
        for change in (
            lambda r: r["show"].update(quicksearch="open"),
            lambda r: r["run"].reverse(),
            lambda r: r["run"].pop(0),
            lambda r: r["run"][0].update(status="RESOLVED"),
            lambda r: r["run"][0].pop("flags"),
            lambda r: r["run"][0].update(flags=[dict(name="signoff", status="+")]),
            lambda r: r["run"][-1].update(resolution="INVALID"),
            lambda r: r["run"][-1]["flags"].pop(),
            lambda r: r["history"].pop(-3),
            lambda r: r["history"].append(r["history"][-1]),
            lambda r: r["history"][-1].update(when="later"),
            lambda r: r["history"][-1].update(who="other"),
            lambda r: r["history"].append(dict(r["history"][0], bug_id=10)),
            lambda r: r["list"][-1].update(id=34),
            lambda r: r["list"][-1].update(status="RESOLVED"),
        ):
            with self.subTest(line=change.__code__.co_firstlineno), self.assertRaises(RuntimeError):
                self.exercise(CLEANUP, change=change)


if __name__ == "__main__":
    unittest.main()
