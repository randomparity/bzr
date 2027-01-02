import json
import runpy
import subprocess
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

from payments import check_actor, check_moves, check_pages, check_rows, query


class PaymentsTest(unittest.TestCase):
    def test_actor(self):
        check_actor(
            '{"data":{"name":"rosa-marin@harborline.test","auth_mode":"api_key"}}'
        )
        for raw in ('{"other":"secret"}', "secret", '{"data":{"name":"other"}}'):
            with self.assertRaisesRegex(ValueError, "whoami") as error:
                check_actor(raw)
            self.assertNotIn("secret", str(error.exception))

    def test_rows(self):
        expected = set(range(1, 11))
        for fmt in ("json", "ndjson"):
            for ids, fault in (
                (list(expected), ""),
                (list(range(1, 6)), "membership"),
                ([*expected, 1], "duplicate"),
                (list(range(2, 12)), "membership"),
                ([True, *range(2, 11)], "projection"),
            ):
                with self.subTest(fmt=fmt, fault=fault):
                    rows = [{"id": i} for i in ids]
                    raw = json.dumps({"data": rows, "meta": {"truncated": False}})
                    if fmt == "ndjson":
                        raw = "".join(json.dumps(row) + "\n" for row in rows)
                    if fault:
                        with self.assertRaisesRegex(ValueError, fault):
                            check_rows(raw, fmt, expected)
                    else:
                        self.assertEqual(check_rows(raw, fmt, expected), expected)

    def test_projection(self):
        for raw in ("{}", '{"id":1,"status":"NEW"}', '{"id":"1"}', "[]"):
            with self.assertRaisesRegex(ValueError, "projection"):
                check_rows(raw, "ndjson", {1})
        with self.assertRaisesRegex(ValueError, "truncated"):
            check_rows('{"meta":{"truncated":true},"data":[]}', "json", set())
        with self.assertRaisesRegex(ValueError, "rows"):
            check_rows('{"meta":{"truncated":false},"data":{}}', "json", set())
        self.assertEqual(check_rows("", "ndjson", set()), set())

    def test_pages(self):
        check_pages(
            '{"event":"page","n":1,"fetched":0}\n{"event":"done","fetched":0}', 3, 0
        )
        with self.assertRaisesRegex(ValueError, "pages"):
            check_pages('{"event":"done","fetched":37}', 5, 37)

    def test_payment_failures(self):
        rosa = '{"data":{"name":"rosa-marin@harborline.test","auth_mode":"api_key"}}'
        rows = '{"meta":{"truncated":false},"data":[{"id":1}]}'
        progress = (
            '{"event":"page","n":1,"fetched":1}\n'
            '{"event":"page","n":2,"fetched":1}\n'
            '{"event":"done","fetched":1}'
        )
        for label, actor, result, pages in (
            ("actor", rosa.replace("rosa-marin", "private"), rows, progress),
            ("rows", rosa, rows.replace('"id":1', '"id":2'), progress),
            ("rows", rosa, '{"private":true}', progress),
            ("rows", rosa, "null", progress),
            ("pagination", rosa, rows, progress.split("\n", 1)[1]),
            ("pagination", rosa, rows, "{private"),
        ):

            def candidate(args, **_):
                if "whoami" in args:
                    return subprocess.CompletedProcess(args, 0, actor, "")
                if "--output" in args:
                    return subprocess.CompletedProcess(args, 0, result, pages)
                return subprocess.CompletedProcess(args, 0, "", "")

            with (
                self.subTest(label=label),
                patch("subprocess.run", side_effect=candidate),
                self.assertRaisesRegex(RuntimeError, f"^payments {label}$"),
            ):
                query(Path("/private/bzr"), 1234, "private", [{1}, set()])

    def test_standalone_keeps_query_context(self):
        script = Path(__file__).with_name("payments.py")
        rosa = '{"data":{"name":"rosa-marin@harborline.test","auth_mode":"api_key"}}'
        empty = '{"meta":{"truncated":false},"data":[]}'
        progress = '{"event":"page","n":1,"fetched":0}\n{"event":"done","fetched":0}'

        def candidate(args, **_):
            out = rosa if "whoami" in args else ""
            if "--output" in args:
                out = empty if args[-1] == "json" else ""
                if ("run" in args) == saved and args[-1] == fmt:
                    out = "private-response"
            return subprocess.CompletedProcess(args, 0, out, progress)

        for saved, fmt, name in ((False, "json", "direct"), (True, "ndjson", "saved")):
            with (
                self.subTest(name=name),
                patch.object(sys, "argv", [str(script), "private", __file__, "1234"]),
                patch("bzr_live.scenario.load_scenario"),
                patch("bzr_live.scenario.JournalStore"),
                patch("bzr_live.verify.canonical.resolve", return_value={}),
                patch(
                    "bzr_live.verify.canonical.PAYMENTS",
                    {"release-blocker-analysis-closed": ([], [])},
                ),
                patch("bzr_live.provision.KeyStore") as keys,
                patch("subprocess.run", side_effect=candidate),
                self.assertRaises(SystemExit) as error,
            ):
                keys.return_value.actor_key.return_value = "private"
                runpy.run_path(str(script), run_name="__main__")
            self.assertEqual(
                str(error.exception),
                f"payments check failed: pay-m-4-0 {name} {fmt}: payments rows",
            )

    def test_moves(self):
        before = set(range(37))
        kept = set(range(27))
        arrivals = before - kept
        check_moves(before, kept, arrivals)
        with self.assertRaisesRegex(ValueError, "moves"):
            check_moves(before, kept, arrivals - {36} | {40})


if __name__ == "__main__":
    unittest.main()
