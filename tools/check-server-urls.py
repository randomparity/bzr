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
                f"{path}:{locations[key][0]}: independent URL mechanics in {scope}; "
                f"occurrences at lines {', '.join(str(line) for line in locations[key])} "
                f"(actual {count}, reviewed {approved.get(key, 0)}); "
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
        locations.setdefault(key, []).append(line)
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
