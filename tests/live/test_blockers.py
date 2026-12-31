"""Independent observations at the triage and canonical blocker checks."""

import io
import json
import os
import subprocess
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import Mock, call, patch

import blockers
import live_test as live


def wire(data):
    return json.dumps(dict(schema_version="4.0.27", data=data)).encode()


def report(root, rows=None, issue=None):
    return dict(
        root=root, complete=issue is None, blockers=rows or [], issues=[issue] if issue else []
    )


def row(path, summary, children):
    return dict(
        id=path[-1], path=path, summary=summary, status="CONFIRMED", has_open_blockers=children
    )


OPEN = report(4, [row([4, 5], "Inspect failed upload logs", False)])
DENIAL = report(4, issue=dict(path=[4, 5], kind="inaccessible", detail="Bugzilla 102"))
UNPROVEN = report(
    4,
    issue=dict(
        path=[4, 5], kind="undetermined", detail="Bugzilla 102, credential proof failed (auth)"
    ),
)
CLEAR = report(6)
IDS = {"bug:root": 4, "bug:blocker": 5, "bug:clear": 6}
WAREHOUSE = "Priority orders wait behind standard orders"
CART = "Cart page times out with more than a hundred lines"
STOCK = "Overselling during flash sales"
FIRST = row([8, 1], WAREHOUSE, True)
CUT = report(
    8,
    [FIRST, row([8, 1, 9], CART, None)],
    dict(path=[8, 1, 9, 2], kind="depth_limit", detail="Stopped at 2 hops"),
)
FULL = report(8, [FIRST, row([8, 1, 9], CART, True), row([8, 1, 9, 2], STOCK, False)])
FIXED = dict(id=2, resolution="FIXED")
AFTER = report(8, [FIRST, row([8, 1, 9], CART, False)])


class BlockerTest(unittest.TestCase):
    def setUp(self):
        self.output = io.StringIO()
        for channel in (redirect_stdout, redirect_stderr):
            stream = channel(self.output)
            stream.__enter__()
            self.addCleanup(stream.__exit__, None, None, None)

    def visibility(self, member=OPEN, denied=DENIAL, unknown=UNPROVEN, clear=CLEAR):
        context = Mock()
        clients = [Mock(), Mock()]
        clients[0].read_bytes.return_value = wire(member)
        clients[1].read_bytes.side_effect = [wire(denied), wire(clear)]
        context.client.side_effect = clients.__getitem__
        context.actor_key.side_effect = ["wrong", "fixture-key"].__getitem__
        with (
            patch.dict(os.environ, BZ_PORT="8123"),
            patch("subprocess.run", return_value=Mock(stdout=wire(unknown))) as run,
        ):
            blockers.visibility(context, [0, 1], IDS, "chosen")
        root = call(["bug", "blockers", "4"])
        self.assertEqual(clients[0].read_bytes.call_args_list, [root])
        self.assertEqual(
            clients[1].read_bytes.call_args_list, [root, call(["bug", "blockers", "6"])]
        )
        setup, read = run.call_args_list
        for invoked in (setup, read):
            args = invoked.args[0]
            env = invoked.kwargs["env"]
            self.assertTrue(invoked.kwargs["check"] and invoked.kwargs["capture_output"])
            self.assertEqual(args[0], "chosen")
            self.assertEqual(env["READER_KEY"], "fixture-key")
            self.assertNotIn("fixture-key", args)
            self.assertNotIn("--email", args)
            self.assertEqual(args[args.index("--config") + 1], Path(env["HOME"]) / "config.toml")
            self.assertFalse(Path(env["HOME"]).exists())
        self.assertEqual(setup.kwargs["env"]["HOME"], read.kwargs["env"]["HOME"])
        self.assertEqual(
            setup.args[0][-9:],
            [
                "config",
                "set-server",
                "reader",
                "--url",
                "http://127.0.0.1:8123/",
                "--api-key-env",
                "READER_KEY",
                "--auth-method",
                "query_param",
            ],
        )
        self.assertEqual(
            read.args[0][-7:], ["--server", "reader", "--api", "rest", "bug", "blockers", "4"]
        )

    def test_visibility(self):
        self.visibility()
        self.assertEqual(self.output.getvalue(), "checked blocker visibility\n")
        for change in (
            dict(member=report(4)),
            dict(member=dict(OPEN, blockers=OPEN["blockers"] * 2)),
            dict(member=report(4, [dict(OPEN["blockers"][0], path=[5])])),
            dict(denied=UNPROVEN),
            dict(denied=dict(DENIAL, complete=True)),
            dict(denied=dict(DENIAL, blockers=OPEN["blockers"])),
            dict(unknown=DENIAL),
            dict(unknown=report(4)),
            dict(clear=report(4)),
            dict(clear=dict(CLEAR, complete=False)),
        ):
            with self.subTest(change=change), self.assertRaises(RuntimeError):
                self.visibility(**change)

    def test_unproven_errors(self):
        for responses in ([OSError()], [Mock(), subprocess.CalledProcessError(1, "bzr")]):
            with (
                patch.dict(os.environ, BZ_PORT="8123"),
                patch("subprocess.run", side_effect=responses),
                self.assertRaises((OSError, subprocess.CalledProcessError)),
            ):
                blockers.unproven("chosen", "fixture-key", 4)
        for raw in (
            b"private",
            b'{"data":1,"data":2,"schema_version":"1"}',
            b'{"schema_version":"1","data":{},"error":{}}',
        ):
            with self.assertRaises((RuntimeError, ValueError)):
                blockers.payload(raw)

    def walk(self, *responses, fail=None):
        aliases = [
            "shipping-carrier-outage-blocks-order-con",
            "warehouse-priority-orders-wait-behind-st",
            "cart-cart-page-times-out-with-more-than",
            "inventory-overselling-during-flash-sales",
        ]
        events = Mock()
        events.read.side_effect = responses
        events.resume.side_effect = [OSError() if fail == index else None for index in (1, 2)]
        blockers.traversal(events.read, dict(zip(aliases, [8, 1, 9, 2])), events.resume)
        shallow = call.read("bug", "blockers", "8", "--depth", "2")
        full = call.read("bug", "blockers", "8", "--depth", "3")
        self.assertEqual(
            events.mock_calls,
            [
                call.resume("link-2-warehouse-priority-orders-wait-behind-st"),
                shallow,
                full,
                call.resume("resolve-inventory-overselling-during-flash-sales"),
                call.read("bug", "view", "2"),
                full,
            ],
        )

    def test_traversal(self):
        self.walk(CUT, FULL, FIXED, AFTER)
        self.assertIn("checked blocker traversal", self.output.getvalue())
        for index, wrong in (
            (0, FULL),
            (0, dict(CUT, complete=True)),
            (0, dict(CUT, blockers=AFTER["blockers"])),
            (1, CUT),
            (1, AFTER),
            (1, dict(FULL, blockers=[dict(FIRST, id=True), *FULL["blockers"][1:]])),
            (2, dict(FIXED, id=9)),
            (2, dict(FIXED, resolution="")),
            (3, FULL),
            (3, report(8)),
        ):
            answers = [CUT, FULL, FIXED, AFTER]
            answers[index] = wrong
            with self.subTest(index=index), self.assertRaises(RuntimeError):
                self.walk(*answers)
        for fail in (1, 2):
            with self.assertRaises(OSError):
                self.walk(CUT, FULL, FIXED, AFTER, fail=fail)

    def test_traversal_marker(self):
        digest = "b" * 64
        answers = [digest, ""]
        for event, result in zip(live.STOPS, ["checked", "checked duplicates collision undo"]):
            answers += [
                "",
                f"verify: 1200 checks, 0 divergences, 0 unverifiable\n"
                f"acceptance passed: canonical {event} {digest}",
                result,
            ]
        marker = "checked blocker traversal"
        for response in ("", marker + "\n" + marker):
            with (
                patch(
                    "live_test.run", side_effect=[*answers, response, AssertionError("advanced")]
                ),
                self.assertRaisesRegex(RuntimeError, "blocker traversal"),
            ):
                binary = Path(__file__)
                live.walkthrough(Path.cwd(), {"BZ_PORT": "8123"}, (binary, "", live.digest(binary)))


if __name__ == "__main__":
    unittest.main()
