"""Check the candidate against one strictly verified payments boundary (see payments.md)."""

import argparse
import json
import os
import subprocess
import sys
from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path
from tempfile import TemporaryDirectory

from bzr_live.provision import KeyStore, ProvisionError
from bzr_live.scenario import JournalStore, load_scenario
from bzr_live.verify import VerifyError, canonical

ROSA = "rosa-marin@harborline.test"
ANALYSIS = "release-blocker-analysis-closed"
CLEANUP = "post-release-cleanup-closed"


def check_actor(raw: str) -> None:
    try:
        actor = json.loads(raw)["data"]
        if actor["name"] == ROSA and actor["auth_mode"] == "api_key":
            return
    except (ValueError, TypeError, KeyError):
        raise ValueError("invalid whoami response, check the selected binary") from None
    raise ValueError("whoami expected Rosa Marin using the fixture API key")


def check_rows(raw: str, fmt: str, expected: set[int]) -> set[int]:
    if fmt == "json":
        result = json.loads(raw)
        if result["meta"]["truncated"] is not False:
            raise ValueError("truncated JSON")
        rows = result["data"]
    else:
        rows = [json.loads(line) for line in raw.splitlines()]
    if not isinstance(rows, list):
        raise ValueError("expected projected rows")
    ids = set()
    for row in rows:
        if (
            not isinstance(row, dict)
            or row.keys() != {"id"}
            or type(row["id"]) is not int
        ):
            raise ValueError("expected integer ID projection")
        if row["id"] in ids:
            raise ValueError("duplicate ID")
        ids.add(row["id"])
    if ids != expected:
        raise ValueError(
            f"membership differs ({len(expected - ids)} missing, "
            f"{len(ids - expected)} extra)"
        )
    return ids


def check_moves(before: set[int], kept: set[int], arrivals: set[int]) -> None:
    sizes = len(before), len(kept), len(arrivals)
    if sizes != (37, 27, 10) or before - kept != arrivals:
        raise ValueError("expected the same ten moves from 4.0 to 4.1")


def check_pages(stderr: str, size: int, total: int) -> None:
    events = [json.loads(line) for line in stderr.splitlines() if line.startswith("{")]
    pages = [*range(size, total, size), total] if total else []
    expected = [
        {"event": "page", "n": n, "fetched": count}
        for n, count in enumerate([*pages, total], 1)
    ]
    if events != [*expected, {"event": "done", "fetched": total}]:
        raise ValueError(f"expected pages of {size} through {total} results")


class PaymentMismatch(RuntimeError):
    """The replay consumes the fixed label. Only the standalone check adds context."""

    def __init__(self, label: str, operation: str):
        super().__init__(label)
        self.operation = operation


@contextmanager
def checking(label: str, operation: str) -> Iterator[None]:
    try:
        yield
    except (ValueError, KeyError, TypeError):
        raise PaymentMismatch(label, operation) from None


def query(bzr: Path, port: int, key: str, expected: list[set[int]]) -> None:
    """Run both access paths and require the same reviewed sets in both formats."""
    with TemporaryDirectory() as home:
        env = {
            "HOME": home,
            "PAYMENTS_KEY": key,
            "TMPDIR": os.environ.get("TMPDIR", home),
        }

        def run(*args: str) -> subprocess.CompletedProcess[str]:
            argv = [bzr, "--config", Path(home) / "config.toml", "--no-input", *args]
            try:
                return subprocess.run(
                    argv,
                    check=True,
                    capture_output=True,
                    text=True,
                    env=env,
                )
            except subprocess.CalledProcessError as exc:
                raise ValueError(
                    f"bzr {' '.join(args)} failed with exit {exc.returncode}"
                ) from None
            except UnicodeError:
                raise ValueError(f"invalid text from bzr {' '.join(args)}") from None

        url = f"http://127.0.0.1:{port}/"
        credentials = ["--api-key-env", "PAYMENTS_KEY", "--email", ROSA]
        run("config", "set-server", "rosa", "--url", url, *credentials)
        actor = run("--json", "whoami")
        with checking("payments actor", "whoami"):
            check_actor(actor.stdout)
        paging = ["--paginate", "--fields", "id", "--progress", "ndjson"]
        for milestone, ids in zip(("pay-m-4-0", "pay-m-4-1"), expected, strict=True):
            filters = ["--product", "payments", "--target-milestone", milestone]
            run("query", "save", milestone, *filters, "--limit", "3")
            direct = ["bug", "list", *filters, "--limit", "5"]
            saved = ["query", "run", milestone]
            for command, size, name in ((direct, 5, "direct"), (saved, 3, "saved")):
                for fmt in ("json", "ndjson"):
                    result = run(*command, *paging, "--output", fmt)
                    operation = f"{milestone} {name} {fmt}"
                    with checking("payments rows", operation):
                        check_rows(result.stdout, fmt, ids)
                    with checking("payments pagination", operation):
                        check_pages(result.stderr, size, len(ids))


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("state", type=Path)
    parser.add_argument("bzr", type=Path)
    parser.add_argument("port", type=int)
    parser.add_argument("--before")
    args = parser.parse_args()
    stage = ANALYSIS if args.before is None else CLEANUP
    scenario = load_scenario("scenarios/canonical")
    with JournalStore(args.state / "journal" / scenario.name) as store:
        ids = canonical.resolve(scenario, store, stage)
    expected = [{ids[a] for a in aliases} for aliases in canonical.PAYMENTS[stage]]
    key = KeyStore(args.state).actor_key("rosa-marin")
    if not key:
        raise ValueError("provision Rosa Marin in the matching fixture state")
    query(args.bzr.resolve(strict=True), args.port, key, expected)
    four, next_release = expected
    if stage == ANALYSIS:
        if len(four) != 37 or next_release:
            raise ValueError("expected 37/0 at analysis")
        print(*sorted(four))
    else:
        prior = [int(value) for value in args.before.split()]
        analysis = {ids[a] for a in canonical.PAYMENTS[ANALYSIS][0]}
        if len(prior) != 37 or set(prior) != analysis:
            raise ValueError("supply the analysis IDs from this same replay")
        check_moves(set(prior), four, next_release)
    print(stage, scenario.digest, len(four), len(next_release), file=sys.stderr)


if __name__ == "__main__":
    try:
        main()
    except PaymentMismatch as exc:
        sys.exit(f"payments check failed: {exc.operation}: {exc}")
    except (ValueError, OSError, ProvisionError, VerifyError) as exc:
        sys.exit(f"payments check failed: {exc}")
