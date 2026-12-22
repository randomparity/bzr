import contextlib
import importlib.util
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest import mock

SPEC = importlib.util.spec_from_file_location(
    "url_guard", Path(__file__).with_name("check-server-urls.py")
)
assert SPEC is not None and SPEC.loader is not None
GUARD = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(GUARD)


class GuardTests(unittest.TestCase):
    def test_canonical_key(self):
        key, _ = GUARD.collect(
            "f.py", "from urllib.parse import urlparse\nurlparse(base)"
        )[0]
        self.assertEqual(
            json.loads(key),
            [
                "f.py",
                "",
                [
                    "Call",
                    {
                        "func": [
                            "Name",
                            {"id": "urlparse", "urllib_operation": "urlparse"},
                        ],
                        "args": [["Name", {"id": "base"}]],
                    },
                ],
            ],
        )

    def test_non_json_literals_have_stable_distinct_keys(self):
        for source in [
            "parse_qs(...)",
            "urlparse(urls[..., 0])",
            "urlencode({'size': 2j})",
        ]:
            with self.subTest(source=source):
                facts = GUARD.collect("fixture.py", source)
                key, line = facts[0]
                self.assertEqual(facts, GUARD.collect("fixture.py", source))
                self.assertNotEqual(
                    key, GUARD.collect("fixture.py", "parse_qs(None)")[0][0]
                )
                json.loads(key)
                GUARD.compare({key: 1}, {key: [line]}, {key: 1}, {key: 2})

    def test_candidates_and_shared_use(self):
        for source in [
            "from urllib.parse import urlparse as p\np(base)",
            "import urllib.parse as u\nu.urlparse(base)",
            "urllib.parse.urljoin(base, path)",
            "base.rstrip('/')",
        ]:
            self.assertTrue(GUARD.collect("fixture.py", source))
        self.assertFalse(GUARD.collect("fixture.py", "# urlparse(base)\ncli(base)"))
        with self.assertRaises(SyntaxError):
            GUARD.collect("fixture.py", "def {")

    def test_agreed_python_operations_and_endpoints(self):
        for name in [
            "urlparse",
            "urlsplit",
            "urljoin",
            "urlunparse",
            "urlunsplit",
            "quote",
            "quote_plus",
            "unquote",
            "unquote_plus",
            "urlencode",
            "parse_qsl",
            "parse_qs",
        ]:
            for source in [
                f"from urllib.parse import {name} as parser\nparser(value)",
                f"import urllib.parse as u\nu.{name}(value)",
            ]:
                with self.subTest(source=source):
                    self.assertTrue(GUARD.collect("fixture.py", source))
        for attribute in [
            "hostname",
            "scheme",
            "netloc",
            "port",
            "username",
            "password",
            "query",
        ]:
            self.assertTrue(GUARD.collect("fixture.py", f"parsed.{attribute}"))
        for endpoint in [
            "rest/bug",
            "/rest",
            "xmlrpc.cgi",
            "show_bug.cgi",
            "buglist.cgi",
        ]:
            with self.subTest(endpoint=endpoint):
                source = f'def build(base): return f"{{base}}/{endpoint}?id=1"'
                self.assertTrue(GUARD.collect("fixture.py", source))
                self.assertFalse(
                    GUARD.collect("fixture.py", repr(f"failed {endpoint} request"))
                )

    def test_wildcard_imports_require_explicit_imports(self):
        wildcard = "from urllib.parse import *"
        for source, line in (
            [(wildcard, 1)]
            + [
                (f"from urllib.parse import {name}\n{wildcard}\nurlparse(base)", 2)
                for name in ["urlparse", "urlsplit as urlparse", "unwrap as urlparse"]
            ]
            + [
                (f"{wildcard}\nfrom urllib.parse import {name}\nurlparse(base)", 1)
                for name in ["urlparse", "urlsplit as urlparse", "unwrap as urlparse"]
            ]
        ):
            with self.subTest(source=source):
                with self.assertRaisesRegex(
                    ValueError, f"fixture.py:{line}:.*use explicit imports"
                ):
                    GUARD.collect("fixture.py", source)

    def test_imported_operation_is_part_of_approval(self):
        source = "from urllib.parse import urlparse\nurlparse(base)"
        key, _ = GUARD.collect("fixture.py", source)[0]
        changed = source.replace("import urlparse", "import urlsplit as urlparse")
        changed_key, line = GUARD.collect("fixture.py", changed)[0]
        with self.assertRaisesRegex(ValueError, "independent URL mechanics"):
            GUARD.compare({changed_key: 1}, {changed_key: [line]}, {key: 1}, {key: 1})

    def test_conflicting_imports_fail_with_remedy(self):
        for first, second in [
            ("urlsplit as urlparse", "urlparse"),
            ("urlparse", "unwrap as urlparse"),
            ("unwrap as urlparse", "urlparse"),
        ]:
            source = (
                f"from urllib.parse import {first}\n"
                f"def local():\n    from urllib.parse import {second}\n"
                "urlparse(base)"
            )
            with self.assertRaisesRegex(
                ValueError, "fixture.py:3:.*urlparse.*use distinct aliases"
            ):
                GUARD.collect("fixture.py", source)
        self.assertTrue(
            GUARD.collect(
                "fixture.py",
                "from urllib.parse import urlparse\n"
                "def local():\n    from urllib.parse import urlparse\nurlparse(base)",
            )
        )

    def test_packaged_nested_tests_are_scanned(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for relative in [
                "example/tests/skipped.py",
                "example/scripts/tests/shipped.py",
                "example/scripts/__pycache__/skipped.py",
            ]:
                path = root / relative
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text("urlparse(base)", encoding="utf-8")
            self.assertEqual(
                [
                    path.relative_to(root).as_posix()
                    for path in GUARD.source_paths(root)
                ],
                ["example/scripts/tests/shipped.py"],
            )

    def test_local_and_ci_entrypoints(self):
        root = Path(__file__).resolve().parents[1]
        makefile = (root / "Makefile").read_text(encoding="utf-8")
        lint = next(line for line in makefile.splitlines() if line.startswith("lint:"))
        self.assertIn("check-server-urls", lint.split())
        self.assertIn("check-server-urls: check-http-diagnostics", makefile)
        target = makefile.split("check-server-urls:", 1)[1].partition("\n")[2]
        recipe = []
        for line in target.splitlines():
            if line and not line.startswith(("\t", "#")):
                break
            recipe.append(line)
        self.assertIn("\tpython3 -B tools/check-server-urls.py", recipe)
        workflow = (root / ".github/workflows/ci.yml").read_text(encoding="utf-8")
        commands = [line.strip() for line in workflow.splitlines()]
        self.assertTrue(
            "- run: make check-server-urls" in commands,
            "CI must invoke the canonical URL guard",
        )
        collector = [
            "\tcd content/skills/bzr-dependency-analysis/tests && \\",
            "\t  python3 -B -m unittest test_collect.CollectorTestCase.test_shared_custom_search_urls",
        ]
        self.assertIn(
            collector, [recipe[index : index + 2] for index in range(len(recipe) - 1)]
        )

    def test_missing_policy_and_covered_source_errors(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "content/skills/example/scripts/collect.py"
            source.parent.mkdir(parents=True)
            source.write_text("pass", encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "restore reviewed inventory"):
                GUARD.check(root)
            source.write_text("def {", encoding="utf-8")
            with self.assertRaisesRegex(
                ValueError, "read/parse.*repair covered source"
            ):
                GUARD.check(root)
            with mock.patch.object(
                Path, "read_text", side_effect=OSError("synthetic read denial")
            ):
                with self.assertRaisesRegex(
                    ValueError, "read/parse.*repair covered source"
                ):
                    GUARD.check(root)

    def test_invalid_utf8_names_source_and_policy_with_remedy(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "content/skills/example/scripts/collect.py"
            source.parent.mkdir(parents=True)
            policy = root / "tools/server-urls-python.tsv"
            policy.parent.mkdir()
            policy.write_text("", encoding="utf-8")
            source.write_bytes(b"\xff")
            with self.assertRaisesRegex(
                ValueError,
                "read/parse content/skills/example/scripts/collect.py:.*repair covered source",
            ):
                GUARD.check(root)
            source.write_text("pass", encoding="utf-8")
            policy.write_bytes(b"\xff")
            with self.assertRaisesRegex(
                ValueError, "read server-urls-python.tsv:.*restore reviewed inventory"
            ):
                GUARD.check(root)

    def test_exact_policy_and_errors(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            with self.assertRaisesRegex(ValueError, "missing source root"):
                GUARD.check(root)
            source = root / "content/skills/example/scripts/collect.py"
            source.parent.mkdir(parents=True)
            source.write_text(
                "from urllib.parse import urlparse\nurlparse(base)", encoding="utf-8"
            )
            policy = root / "tools/server-urls-python.tsv"
            policy.parent.mkdir()
            output = io.StringIO()
            with contextlib.redirect_stdout(output):
                GUARD.check(root, True)
            row = output.getvalue().replace(
                "REVIEW REQUIRED", "specialized fixture parser"
            )
            policy.write_text(row, encoding="utf-8")
            GUARD.check(root)
            policy.write_text(
                "# reviewed fixture\n" + row.replace("1\t", "2\t", 1), encoding="utf-8"
            )
            with self.assertRaisesRegex(
                ValueError,
                "server-urls-python.tsv:2:.*reduce the reviewed occurrence count",
            ):
                GUARD.check(root)
            policy.write_text(row, encoding="utf-8")

            def broken_walk(path, onerror):
                onerror(OSError(13, "synthetic scan denial", str(path / "new/scripts")))

            with mock.patch.object(GUARD.os, "walk", side_effect=broken_walk):
                with self.assertRaisesRegex(ValueError, "scan.*restore readable"):
                    GUARD.check(root)
            for bad in [
                row + row,
                row.replace("1\t", "0\t", 1),
                row.replace("1\t", "²\t", 1),
                row.replace("specialized fixture parser", "REVIEW REQUIRED"),
                row.replace("specialized fixture parser", "   "),
            ]:
                policy.write_text(bad, encoding="utf-8")
                with self.assertRaisesRegex(
                    ValueError, r"server-urls-python\.tsv:.*(supply|consolidate)"
                ):
                    GUARD.check(root)
            policy.write_text("# reviewed fixture\n" + row, encoding="utf-8")
            source.write_text("", encoding="utf-8")
            with self.assertRaisesRegex(
                ValueError, "server-urls-python.tsv:2:.*remove obsolete reviewed entry"
            ):
                GUARD.check(root)
            source.write_text(
                "from urllib.parse import urlparse\nurlparse(base)\nurlparse(base)",
                encoding="utf-8",
            )
            with self.assertRaisesRegex(
                ValueError, "collect.py:2:.*lines 2, 3.*actual 2, reviewed 1"
            ):
                GUARD.check(root)


if __name__ == "__main__":
    unittest.main()
