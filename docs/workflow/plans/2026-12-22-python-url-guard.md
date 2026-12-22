# Python URL guard implementation (#1435)

Branch: feat/python-url-guard-1435. BASE_BRANCH: main @ 68ccb42561a175e1446e00a4a45f822e56a4e15b.
Expected implementation size: 550–610 changed lines (M).
Basis: 489 candidate Python/policy lines plus UTF-8, policy-location/literal tests, shared target/wiring and docs.
The fixed design denominator remains 250 from the live #1435 conformance slice.
Execute as one coupled Cast unit; no delegated implementers. No deferrals.

## Task 1: AST guard and exact approvals

Creates tools/check-server-urls.py, tools/check-server-urls-tests.py, tools/server-urls-python.tsv.
Interfaces: collect(path, source) -> list[(canonical JSON str, line int)]; check(root,
inventory=False) -> None or ValueError; CLI takes no argument or --inventory.
Tests import only this guard; production scripts are parsed as data.
Verification (Mode: focused-test): GuardTests candidates/identity/aliases/wildcard/exact policy,
missing source/read/traversal, UTF-8 and stale/count cases. Red: tests cannot import absent guard;
UTF-8 tests fail when UnicodeError handling is temporarily removed. Green:
uv run --python 3.13 python tools/check-server-urls-tests.py (all non-wiring cases pass;
test_local_and_ci_entrypoints deliberately remains red until Task 2), then
python3 tools/check-server-urls.py (exit 0). Deliberate new urlparse call must exit nonzero with
location and review remedy; restore source before proceeding. Inventory is not approval.
Implementation follows; policy reasons preserve reviewed collector responsibilities.

### tools/check-server-urls.py

```
"""Check reviewed embedded URL mechanics without importing runtime scripts."""

import ast
from collections import Counter
import json
import os
from pathlib import Path
import sys

OPERATIONS = {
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
}
ATTRIBUTES = {"hostname", "scheme", "netloc", "port", "username", "password", "query"}


def canonical(node, aliases):
    """Keep semantic syntax fields stable across Python's AST display changes."""
    if isinstance(node, ast.AST):
        fields = {
            name: canonical(value, aliases)
            for name, value in ast.iter_fields(node)
            if name != "ctx" and value is not None and value != []
        }
        if isinstance(node, ast.Name) and aliases.get(node.id) in OPERATIONS:
            fields["urllib_operation"] = aliases[node.id]
        return [type(node).__name__, fields]
    if isinstance(node, list):
        return [canonical(value, aliases) for value in node]
    return canonical_literal(node)


def canonical_literal(value):
    if isinstance(value, bytes):
        return ["bytes", value.hex()]
    if isinstance(value, complex):
        return ["complex", value.real, value.imag]
    if value is Ellipsis:
        return ["ellipsis"]
    return value


def parser_aliases(tree, path):
    aliases = {}
    for node in ast.walk(tree):
        if isinstance(node, ast.ImportFrom) and node.module == "urllib.parse":
            for name in node.names:
                if name.name == "*":
                    raise ValueError(
                        f"{path}:{node.lineno}: urllib.parse wildcard import; "
                        "use explicit imports for reviewed URL operations"
                    )
                local = name.asname or name.name
                previous = aliases.get(local, name.name)
                if previous != name.name and {previous, name.name} & OPERATIONS:
                    raise ValueError(
                        f"{path}:{node.lineno}: conflicting urllib.parse alias {local}; "
                        "use distinct aliases for different imported operations"
                    )
                aliases[local] = name.name
    return aliases


def call_candidate(node, aliases):
    if isinstance(node.func, ast.Name):
        return aliases.get(node.func.id, node.func.id) in OPERATIONS
    if isinstance(node.func, ast.Attribute):
        if node.func.attr in OPERATIONS:
            return True
        return node.func.attr in {"rstrip", "lstrip", "strip"} and any(
            isinstance(arg, ast.Constant) and arg.value == "/" for arg in node.args
        )
    return False


def candidate(node, aliases):
    if isinstance(node, ast.Call):
        return call_candidate(node, aliases)
    if isinstance(node, ast.Attribute):
        return node.attr in ATTRIBUTES
    if isinstance(node, ast.Constant) and isinstance(node.value, str):
        return not any(char.isspace() for char in node.value) and any(
            part in node.value
            for part in ("rest/", "/rest", "xmlrpc.cgi", "show_bug.cgi", "buglist.cgi")
        )
    return False


def collect(path, source):
    tree = ast.parse(source, filename=path)
    aliases = parser_aliases(tree, path)
    facts = []

    def walk(node, scope):
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
            scope = scope + [node.name]
        if candidate(node, aliases):
            key = json.dumps(
                [path, "::".join(scope), canonical(node, aliases)], ensure_ascii=True
            )
            facts.append((key, node.lineno))
        for child in ast.iter_child_nodes(node):
            walk(child, scope)

    walk(tree, [])
    return facts


def scan_error(error):
    raise ValueError(
        f"scan {error.filename}: {error}; restore readable covered directory"
    )


def source_paths(scripts):
    paths = []
    for directory, directories, files in os.walk(scripts, onerror=scan_error):
        parts = Path(directory).relative_to(scripts).parts
        excluded = {"__pycache__", "tests"} if len(parts) == 1 else {"__pycache__"}
        directories[:] = sorted(name for name in directories if name not in excluded)
        if "scripts" in parts:
            paths.extend(
                Path(directory) / name for name in files if name.endswith(".py")
            )
    return sorted(paths)


def source_facts(root):
    scripts = root / "content/skills"
    if not scripts.is_dir():
        raise ValueError(
            "content/skills: missing source root; restore embedded sources"
        )
    for path in source_paths(scripts):
        file = path.relative_to(root).as_posix()
        try:
            yield from collect(file, path.read_text(encoding="utf-8"))
        except (OSError, UnicodeError, SyntaxError) as error:
            raise ValueError(
                f"read/parse {file}: {error}; repair covered source"
            ) from error


def policy_rows(path):
    try:
        rows = path.read_text(encoding="utf-8").splitlines()
    except (OSError, UnicodeError) as error:
        raise ValueError(
            f"read {path.name}: {error}; restore reviewed inventory"
        ) from error
    for number, row in enumerate(rows, 1):
        if row and not row.startswith("#"):
            yield number, row.split("\t")


def parse_row(fields, location):
    if (
        len(fields) != 3
        or not fields[0].isascii()
        or not fields[0].isdigit()
        or int(fields[0]) < 1
    ):
        raise ValueError(
            f"{location}: invalid policy; supply positive count, fact and reviewed reason"
        )
    reason = fields[2].strip()
    if not reason or reason == "REVIEW REQUIRED":
        raise ValueError(f"{location}: invalid policy; supply a reviewed reason")
    return fields[1], int(fields[0])


def load_policy(path):
    approved, policy_locations = {}, {}
    for number, fields in policy_rows(path):
        key, count = parse_row(fields, f"{path.name}:{number}")
        if key in approved:
            raise ValueError(
                f"{path.name}:{number}: duplicate policy; consolidate reviewed occurrences"
            )
        approved[key] = count
        policy_locations[key] = number
    return approved, policy_locations


def compare(actual, locations, approved, policy_locations):
    errors = []
    for key, count in actual.items():
        if count > approved.get(key, 0):
            path, scope, _ = json.loads(key)
            errors.append(
                f"{path}:{locations[key]}: independent URL mechanics in {scope}; "
                "use CLI/shared owner or review a specialized exception"
            )
        elif count < approved[key]:
            errors.append(
                f"server-urls-python.tsv:{policy_locations[key]}: stale URL count; "
                "reduce the reviewed occurrence count to match covered source"
            )
    for key in sorted(approved.keys() - actual.keys()):
        errors.append(
            f"server-urls-python.tsv:{policy_locations[key]}: stale URL exception {key}; "
            "remove obsolete reviewed entry"
        )
    if errors:
        raise ValueError("\n".join(errors))


def check(root, inventory=False):
    actual, locations = Counter(), {}
    for key, line in source_facts(root):
        actual[key] += 1
        locations[key] = line
    if inventory:
        for key, count in sorted(actual.items()):
            print(f"{count}\t{key}\tREVIEW REQUIRED")
        return
    approved, policy_locations = load_policy(root / "tools/server-urls-python.tsv")
    compare(actual, locations, approved, policy_locations)


if __name__ == "__main__":
    if sys.argv[1:] not in ([], ["--inventory"]):
        sys.exit("usage: check-server-urls.py [--inventory]")
    try:
        check(Path(__file__).resolve().parents[1], bool(sys.argv[1:]))
    except (OSError, ValueError, SyntaxError) as error:
        sys.exit(str(error))
```

### tools/check-server-urls-tests.py

```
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
                GUARD.compare({key: 1}, {key: line}, {key: 1}, {key: 2})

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
            GUARD.compare({changed_key: 1}, {changed_key: line}, {key: 1}, {key: 1})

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
        workflow = (root / ".github/workflows/ci.yml").read_text(encoding="utf-8")
        commands = [line.strip() for line in workflow.splitlines()]
        self.assertTrue(
            "- run: make check-server-urls" in commands,
            "CI must invoke the canonical URL guard",
        )
        self.assertTrue(
            "test_collect.CollectorTestCase.test_shared_custom_search_urls" in makefile,
            "guard must run the shared collector case",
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
                ValueError, "server-urls-python.tsv:2:.*reduce the reviewed occurrence count"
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
            policy.write_text(row, encoding="utf-8")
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
            with self.assertRaisesRegex(ValueError, "independent URL mechanics"):
                GUARD.check(root)


if __name__ == "__main__":
    unittest.main()
```

### tools/server-urls-python.tsv

```
# count	canonical source/site/expression	reviewed specialized responsibility
1	["content/skills/bzr-dependency-analysis/scripts/collect.py", "validate_custom_url", ["Attribute", {"value": ["Name", {"id": "parsed"}], "attr": "netloc"}]]	collector requires absolute HTTP(S), excludes userinfo and credential query names; preserves original URL for CLI forwarding
1	["content/skills/bzr-dependency-analysis/scripts/collect.py", "validate_custom_url", ["Attribute", {"value": ["Name", {"id": "parsed"}], "attr": "password"}]]	collector requires absolute HTTP(S), excludes userinfo and credential query names; preserves original URL for CLI forwarding
1	["content/skills/bzr-dependency-analysis/scripts/collect.py", "validate_custom_url", ["Attribute", {"value": ["Name", {"id": "parsed"}], "attr": "query"}]]	collector requires absolute HTTP(S), excludes userinfo and credential query names; preserves original URL for CLI forwarding
1	["content/skills/bzr-dependency-analysis/scripts/collect.py", "validate_custom_url", ["Attribute", {"value": ["Name", {"id": "parsed"}], "attr": "scheme"}]]	collector requires absolute HTTP(S), excludes userinfo and credential query names; preserves original URL for CLI forwarding
1	["content/skills/bzr-dependency-analysis/scripts/collect.py", "validate_custom_url", ["Attribute", {"value": ["Name", {"id": "parsed"}], "attr": "username"}]]	collector requires absolute HTTP(S), excludes userinfo and credential query names; preserves original URL for CLI forwarding
1	["content/skills/bzr-dependency-analysis/scripts/collect.py", "validate_custom_url", ["Call", {"func": ["Name", {"id": "parse_qsl", "urllib_operation": "parse_qsl"}], "args": [["Attribute", {"value": ["Name", {"id": "parsed"}], "attr": "query"}]], "keywords": [["keyword", {"arg": "keep_blank_values", "value": ["Constant", {"value": true}]}]]}]]	collector requires absolute HTTP(S), excludes userinfo and credential query names; preserves original URL for CLI forwarding
1	["content/skills/bzr-dependency-analysis/scripts/collect.py", "validate_custom_url", ["Call", {"func": ["Name", {"id": "urlparse", "urllib_operation": "urlparse"}], "args": [["Name", {"id": "url"}]]}]]	collector requires absolute HTTP(S), excludes userinfo and credential query names; preserves original URL for CLI forwarding
1	["content/skills/bzr-dependency-analysis/scripts/collect.py", "validate_scope", ["Attribute", {"value": ["Call", {"func": ["Name", {"id": "urlparse", "urllib_operation": "urlparse"}], "args": [["Name", {"id": "url"}]]}], "attr": "query"}]]	collector classifies allowlisted decoded query names without changing URL or importer metadata rules
1	["content/skills/bzr-dependency-analysis/scripts/collect.py", "validate_scope", ["Call", {"func": ["Name", {"id": "parse_qsl", "urllib_operation": "parse_qsl"}], "args": [["Attribute", {"value": ["Call", {"func": ["Name", {"id": "urlparse", "urllib_operation": "urlparse"}], "args": [["Name", {"id": "url"}]]}], "attr": "query"}]], "keywords": [["keyword", {"arg": "keep_blank_values", "value": ["Constant", {"value": true}]}]]}]]	collector classifies allowlisted decoded query names without changing URL or importer metadata rules
1	["content/skills/bzr-dependency-analysis/scripts/collect.py", "validate_scope", ["Call", {"func": ["Name", {"id": "urlparse", "urllib_operation": "urlparse"}], "args": [["Name", {"id": "url"}]]}]]	collector classifies allowlisted decoded query names without changing URL or importer metadata rules
```

## Task 2: canonical local and CI target

Modifies Makefile, .github/workflows/ci.yml and tools/http-diagnostics/src/main_tests.rs.
Interfaces: check-server-urls depends on check-http-diagnostics; lint and CI call shared target.
Verification (Mode: focused-test): GuardTests.test_local_and_ci_entrypoints and existing
canonical_guard_is_wired_to_local_lint_and_ci. Red: added tests fail before target migration.
Green: make check-server-urls; expect existing diagnostics, Python tests/check and one shared
collector unittest to pass. Existing Rust assertion switches its two expected strings to
check-server-urls; its HTTP checks remain in the dependency. No Rust URL subcommand is added.

Makefile replacement:
```
lint: fmt clippy check-server-urls check-build-script check-test-layout check-functional-test-ids check-no-spawn check-release-security-notes check-release-workflow check-shell
.PHONY: check-server-urls
check-server-urls: check-http-diagnostics
	python3 tools/check-server-urls-tests.py
	python3 tools/check-server-urls.py
	cd content/skills/bzr-dependency-analysis/tests && python3 -m unittest test_collect.CollectorTestCase.test_shared_custom_search_urls
```
CI test-layout replaces its make check-http-diagnostics step with make check-server-urls.
The existing Rust wiring test replaces check-http-diagnostics with check-server-urls.

## Task 3: evidence and delivery

Create docs/dev/python-url-conformance.md describing finite candidate set, TSV review/remedies,
source traversal, decoding errors and named shared target; preserve specialized distinctions.
Verification (Mode: task-test-not-applicable): human-readable explanation has no executable
consumer; review it against implemented guard rather than testing prose wording.
Run ruff check/format and ty check for new Python files; make check-commit, make lint,
make skills-test, make check-actionlint and make check-zizmor sequentially. Green exits required.
Review every changed path. Archive then retire this transient plan after Forge, preserving
its committed history; verify no dangling links. Default full functional run tests committed
release after retirement, with allocated image and unchanged SHA/binary digest checks.
Commit each logical fix after green relevant checks. Rollback is reverting this new guard/wiring;
synthetic fixtures clean themselves with TemporaryDirectory. No runtime payload changes.
