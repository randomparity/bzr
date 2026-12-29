# Paginated payments checks

Verify #1517 against the exact IDs from a canonical replay.
One Python script consumes the pinned fixture's journal and runs the candidate.
The caller retains the first result in memory until cleanup.
Use the Python standard library, uv, bzr-live and the existing CLI.
Expected implementation size: 190–260 changed lines (M) — checker 120–150, tests 45–80, guide 25–30

## Global Constraints

Use Python 3.13 via uv with the prepared local bzr-live checkout at
`251783b3ed2a90a2eeaa6be1b7f169bf2fa8154f` and its existing dependencies.
Keep the CLI, Rust 1.89.0, release targets and functional matrix unchanged.
Use the selected executable and private state on one local loopback fixture.
Keep keys out of arguments and diagnostics. Leave replay and scheduling to the caller.

## File map

Add `tests/live/payments.py` for the prepared-state assertions, `tests/live/test_payments.py`
for controls and `tests/live/payments.md` for both calls. No migrations, old paths or
shared runner changes. The pinned fixture owns alias review and journal resolution.

## Task 1 — Check both paths and the ten moves

### Interfaces

No earlier or later task. Run from the fixture checkout as shown in the guide.
Use `load_scenario(path)`, `JournalStore(state_dir)`, `canonical.resolve(scenario, store, through)`,
`canonical.PAYMENTS[through]` and `KeyStore(state_root).actor_key(name)` from the pin.

### Verification

Set `BZR_ROOT` to the bzr checkout, `LIVE` to the dedicated fixture and use the guide's variables.

- Mode: focused-test. Run `uv run --directory "$LIVE" --locked --python 3.13 python "$BZR_ROOT/tests/live/test_payments.py"`.
  The malformed whoami case must identify the command and keep raw output private.
  The cases below first fail to import the missing checker. Removing the membership,
  duplicate, page or move checks individually must fail the related cases. Restore for OK.
- Mode: focused-test. Exercise both calls in the guide against strict acceptance of the
  respective stages. A missing checker fails before queries. Expect 37/0 then 27/10 and
  the same digest. Confirm a wrong actor key or missing analysis input at cleanup fails.
  Keep a sentinel BZR_CONFIG and check that the file stays untouched after success and failure.
- Mode: task-test-not-applicable. The guide's explanation of ownership and recovery has no
  executable consumer. Exercise its commands above.

### Steps

1. Create `tests/live/test_payments.py` and observe the focused failure.

```python
import json
import unittest

from payments import check_actor, check_moves, check_pages, check_rows


class PaymentsTest(unittest.TestCase):
    def test_actor(self):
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

    def test_pages(self):
        with self.assertRaisesRegex(ValueError, "pages"):
            check_pages('{"event":"done","fetched":37}', 5, 37)

    def test_moves(self):
        before = set(range(37))
        kept = set(range(27))
        arrivals = before - kept
        check_moves(before, kept, arrivals)
        with self.assertRaisesRegex(ValueError, "moves"):
            check_moves(before, kept, arrivals - {36} | {40})


if __name__ == "__main__":
    unittest.main()
```

2. Create `tests/live/payments.py` and run focused verification. No raw candidate logs
   or credentials in diagnostics. Check results before converting to sets.

```python
import argparse
import json
import os
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

from bzr_live.provision import KeyStore
from bzr_live.scenario import JournalStore, load_scenario
from bzr_live.verify import canonical

ANALYSIS = "release-blocker-analysis-closed"
CLEANUP = "post-release-cleanup-closed"


def check_actor(raw: str) -> None:
    try:
        actor = json.loads(raw)["data"]
        if actor["name"] == "rosa-marin@harborline.test" and actor["auth_mode"] == "api_key":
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
        if not isinstance(row, dict) or row.keys() != {"id"} or type(row["id"]) is not int:
            raise ValueError("expected integer ID projection")
        if row["id"] in ids:
            raise ValueError("duplicate ID")
        ids.add(row["id"])
    if ids != expected:
        raise ValueError(f"membership differs ({len(expected - ids)} missing, "
                         f"{len(ids - expected)} extra)")
    return ids


def check_moves(before: set[int], kept: set[int], arrivals: set[int]) -> None:
    if (len(before), len(kept), len(arrivals)) != (37, 27, 10) or before - kept != arrivals:
        raise ValueError("expected the same ten moves from 4.0 to 4.1")


def check_pages(stderr: str, size: int, total: int) -> None:
    events = [json.loads(line) for line in stderr.splitlines() if line.startswith("{")]
    pages = [*range(size, total, size), total] if total else []
    expected = [{"event": "page", "n": n, "fetched": count}
                for n, count in enumerate([*pages, total], 1)]
    if events != [*expected, {"event": "done", "fetched": total}]:
        raise ValueError(f"expected pages of {size} through {total} results")


def query(bzr: Path, port: int, key: str, expected: list[set[int]]) -> list[set[int]]:
    with TemporaryDirectory() as home:
        def run(*args: str) -> subprocess.CompletedProcess[str]:
            env = {"HOME": home, "PAYMENTS_KEY": key, "TMPDIR": os.environ.get("TMPDIR", home)}
            try:
                return subprocess.run(
                    [bzr, "--config", Path(home) / "config.toml", "--no-input", *args],
                    check=True, capture_output=True, text=True, env=env,
                )
            except UnicodeError:
                raise ValueError(f"invalid text from bzr {' '.join(args)}") from None

        run("config", "set-server", "rosa", "--url", f"http://127.0.0.1:{port}/",
            "--api-key-env", "PAYMENTS_KEY", "--email", "rosa-marin@harborline.test")
        check_actor(run("--server", "rosa", "--json", "whoami").stdout)
        found = []
        for milestone, ids in zip(("pay-m-4-0", "pay-m-4-1"), expected, strict=True):
            filters = ["--product", "payments", "--target-milestone", milestone]
            run("--server", "rosa", "query", "save", milestone, *filters, "--limit", "3")
            direct = ["bug", "list", *filters, "--limit", "5"]
            saved = ["query", "run", milestone]
            for command, size in ((direct, 5), (saved, 3)):
                for fmt in ("json", "ndjson"):
                    result = run("--server", "rosa", *command, "--paginate", "--fields", "id",
                                 "--output", fmt, "--progress", "ndjson")
                    try:
                        actual = check_rows(result.stdout, fmt, ids)
                        check_pages(result.stderr, size, len(ids))
                    except (ValueError, KeyError, TypeError) as exc:
                        raise ValueError(f"{milestone} {command[0]} {fmt}: {exc}") from None
                    if command == direct and fmt == "json":
                        found.append(actual)
        return found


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
    four, next_release = query(args.bzr.resolve(strict=True), args.port, key, expected)
    if stage == ANALYSIS:
        if len(four) != 37 or next_release:
            raise ValueError("expected 37/0 at analysis")
        print(*sorted(four))
    else:
        prior = [int(value) for value in args.before.split()]
        if len(prior) != 37 or set(prior) != {ids[a] for a in canonical.PAYMENTS[ANALYSIS][0]}:
            raise ValueError("supply the analysis IDs from this same replay")
        check_moves(set(prior), four, next_release)
    print(stage, scenario.digest, len(four), len(next_release), file=sys.stderr)


if __name__ == "__main__":
    try:
        main()
    except subprocess.CalledProcessError as exc:
        sys.exit(f"payments command failed ({exc.returncode}): {exc.cmd}")
    except ValueError as exc:
        sys.exit(f"payments check failed: {exc}")
```

3. Add `tests/live/payments.md` and execute the example against the same prepared fixture.

#### Run the payments checks

Use the disposable fixture at `251783b3ed2a90a2eeaa6be1b7f169bf2fa8154f`.
Use a dedicated uv environment in that checkout. Use absolute paths for
`BZR`, `STATE` and `CHECK` (`$BZR_ROOT/tests/live/payments.py` in the bzr checkout).
Use the fixture's numeric loopback port for `PORT`.

Follow the fixture's demo runbook through strict acceptance of
`release-blocker-analysis-closed`. Keep the database and journal together,
writers stopped, and the same binary, state root, port and shell throughout.

```sh
before=$(uv run --locked --python 3.13 python "$CHECK" "$STATE" "$BZR" "$PORT") || exit 1
```

Expect 37/0 on stderr. Resume the same replay through
`post-release-cleanup-closed` and pass strict acceptance there before continuing.

```sh
uv run --locked --python 3.13 python "$CHECK" "$STATE" "$BZR" "$PORT" --before "$before"
```

Expect 27/10. An error invalidates the comparison. After a reset use a fresh
state root and repeat both checks. Follow the runbook's cleanup steps.

4. Return with `cd "$BZR_ROOT"`. Check Python files with `ruff format --check tests/live`, `ruff check tests/live`
   and `ty check --python "$LIVE/.venv" tests/live` (no findings). Run
   `make lint && make test` (zero failures), inspect the diff and commit the three files.
   Run `make functional-test` before opening the PR. On failure retain diagnostics,
   stop advancing the replay and investigate. Tear down only this run's disposable fixture.
