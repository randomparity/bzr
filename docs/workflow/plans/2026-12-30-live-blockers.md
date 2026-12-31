# Check blocker decisions on the selected release candidate

Help people judge readiness from a Bugzilla dependency report (#1530).
Use Python subprocesses in the existing private triage project and the canonical
replay. Let the shared runner and packaged caller require evidence from each.

Expected implementation size: 300–520 changed lines (M) — 110–160 probe, 40–80 runner and guide, 150–280 controls.

## Global Constraints

Use one selected executable, pinned bzr-live, existing uv Python 3.11 triage
and 3.13 canonical environments, and local Docker Compose on macOS and Linux.
Keep Rust 1.89.0, the packaged x86_64 Linux executable and both 180-minute
job limits. Add no dependencies or public options.

## File map

Under `tests/live/`, add `blockers.py` and `test_blockers.py` for both views.
Extend `flag_queues.py` and `triage.py` at the verified baseline, `release_checks.py`
for the extra resume points and `live_test.py` and `packaged.py` for admission.
Adapt `test_flag_queues.py`, `test_query_diff.py`, `test_receipts.py` and
`test_packaged.py` at those boundaries. No caller migration. Keep standalone
triage and links unchanged. Register the controls under Makefile check-shell
and describe the case in `tests/functional/README.md`.

## Task 1. Require visibility and traversal on the same binary

One case protects all three success criteria of the
[spec](../specs/2026-12-30-live-blockers-design.md). #1514 must catch a false
clear result on a proposed binary before a user acts on it. Reuse #1522 access
controls and the four strict stops. Avoid an additional replay or fixture edit.

**Interfaces** — In the files above, add `visibility(context, roles, ids, binary)`
after `baseline()` in the queue exercise. Add `traversal(read, ids, resume)`
using `collision.actor(candidate, state, env, login)` as read and a callback
`resume(event)` on the same canonical replay. The calls print distinct success
markers or raise. The package must see the two corresponding runner lines once.

### Verification

For each named offline file below the exact focused command is
`uv run --no-project --python 3.11 python -B tests/live/test_blockers.py`
with the named filename substituted. Expect unittest OK after the fixes.

- Mode: focused-test. Visibility in test_blockers.py and test_flag_queues.py.
  Red before the new case and marker checks exist.
  Observations: existing reader proofs, member, proven nonmember, same key
  without email, then nonmember clear. Agreement: compare each report to the
  journal IDs, known roles and scenario state. Invalidated by: wrong key or
  invocation, missing path, wrong kind, complete partial view, unknown clear,
  hidden data, command failure, malformed or repeated data. Object order is
  immaterial. Refusal: alter each response in isolation, including the last
  clear result. Check a private config, REST read, no email and environment key.
- Mode: focused-test. Traversal in test_blockers.py. Red before the probe exists.
  Observations: active IDs, first resume, depth two, depth three, second resume,
  inventory read, depth three again. Agreement: same IDs, exact prefix paths,
  claimed child states, inventory FIXED and then omitted. Invalidated by:
  wrong boundary or read, exit, path, duplicate, unknown or stale child.
  Refusal: fail each resume or disagree on each later read independently.
- Mode: focused-test. Admission in test_flag_queues.py, test_query_diff.py,
  test_receipts.py and test_packaged.py. Red on acceptance without evidence.
  Observations: existing binary and strict proof, visibility marker, cleanup,
  restored active triage, traversal marker, remaining strict stops and final
  package output. Agreement: one success per case on the selected binary.
  Invalidated by: omitted or repeated evidence, failed process or cleanup.
  Refusal: omit or repeat each new marker alone, reject both for both package
  tag kinds, preserve first failure and keep existing binary and cleanup controls.
- Mode: task-test-not-applicable. Operator prose has no executable reader.
  Follow its instructions during the real check.

### Steps

1. Add focused controls from the verification inventory. Model the pinned
   reports independently, e.g. for the proven denial use
   `dict(root=4, complete=False, blockers=[], issues=[dict(kind="inaccessible", path=[4, 5], detail="Bugzilla 102")])`.
   Run each focused command to observe red.
2. Add the probe in `tests/live/blockers.py`. Reuse exact typed JSON comparison.
   The pinned chain has one open child at each hop before resolution.

```python
"""Check the selected binary's blocker reports against the two live scenarios."""

import os
import subprocess
import sys
import tempfile
from pathlib import Path

import collision
from live_test import require
from receipts import exact

LINKED = "link-2-warehouse-priority-orders-wait-behind-st"
FIXED = "resolve-inventory-overselling-during-flash-sales"
CHAIN = (
    "shipping-carrier-outage-blocks-order-con",
    "warehouse-priority-orders-wait-behind-st",
    "cart-cart-page-times-out-with-more-than",
    "inventory-overselling-during-flash-sales",
)
SUMMARIES = (
    "Priority orders wait behind standard orders",
    "Cart page times out with more than a hundred lines",
    "Overselling during flash sales",
)


def check(data, path, summaries, issue=None):
    rows = []
    for depth, summary in enumerate(summaries, 1):
        children = True if depth < len(summaries) else (None if issue else False)
        rows.append(dict(id=path[depth], path=path[: depth + 1], summary=summary,
                         status="CONFIRMED", has_open_blockers=children))
    issues = []
    if issue:
        kind, detail = issue
        issues.append(dict(kind=kind, detail=detail, path=path))
    exact(data, dict(root=path[0], complete=not issues, blockers=rows, issues=issues))


def payload(raw):
    reply = collision.decode(raw)
    require(reply.keys() == {"data", "schema_version"}, "unexpected envelope")
    require(isinstance(reply["schema_version"], str), "missing version")
    return reply["data"]


def unproven(binary, key, root):
    require(key, "missing actor")
    with tempfile.TemporaryDirectory() as home:
        url = f"http://127.0.0.1:{int(os.environ['BZ_PORT'])}/"
        env = dict(HOME=home, PATH=os.environ["PATH"], READER_KEY=key, TMPDIR=home)
        command = [binary, "--config", Path(home) / "config.toml", "--json", "--no-input"]
        subprocess.run(
            [*command, "config", "set-server", "reader", "--url", url,
             "--api-key-env", "READER_KEY", "--auth-method", "query_param"],
            env=env, capture_output=True, check=True,
        )
        result = subprocess.run(
            [*command, "--server", "reader", "--api", "rest", "bug", "blockers", str(root)],
            env=env, capture_output=True, check=True,
        )
        return payload(result.stdout)


def visibility(context, roles, ids, binary):
    member, other = [context.client(role) for role in roles]
    root, hidden, clear = [ids["bug:" + name] for name in ("root", "blocker", "clear")]
    path = [root, hidden]

    def report(client, number):
        return payload(client.read_bytes(["bug", "blockers", str(number)]))

    check(report(member, root), path, ["Inspect failed upload logs"])
    check(report(other, root), path, [], ("inaccessible", "Bugzilla 102"))
    data = unproven(binary, context.actor_key(roles[1]), root)
    check(data, path, [], ("undetermined", "Bugzilla 102, credential proof failed (auth)"))
    check(report(other, clear), [clear], [])
    print("checked blocker visibility")


def traversal(read, ids, resume):
    path = [ids[name] for name in CHAIN]

    def report(depth):
        return read("bug", "blockers", str(path[0]), "--depth", str(depth))

    print("open blockers", file=sys.stderr)
    resume(LINKED)
    check(report(2), path, SUMMARIES[:2], ("depth_limit", "Stopped at 2 hops"))
    check(report(3), path, SUMMARIES)
    print("resolved blocker", file=sys.stderr)
    resume(FIXED)
    leaf = read("bug", "view", str(path[-1]))
    exact([leaf["id"], leaf["resolution"]], [path[-1], "FIXED"])
    check(report(3), path, SUMMARIES[:2])
    print("checked blocker traversal")
```

3. In flag_queues.py import blockers. After the initial baseline in exercise,
   call the probe with the selected binary. Map exceptions to a safe label
   accepted by triage.py's phase regex. In triage.exercise require one new
   line in the queues arm. After triage cleanup emit the public line in live.

```python
try:
    blockers.visibility(context, roles, ids, candidate[0])
except (Exception, KeyboardInterrupt):
    raise RuntimeError("blocker visibility") from None
```

4. In release_checks.py import blockers and route a dedicated invocation
   before normal boundary processing, just after selecting the binary and
   address. Resolve aliases at the original active boundary in that invocation.

```python
with JournalStore(Path("state/journal/canonical")) as store:
    boundary = collision.EVENT if event == "blockers" else event
    ids = canonical.resolve(scenario, store, boundary)
# After binary and base selection:
if event == "blockers":
    def resume(name):
        command = [sys.executable, "-m", "bzr_live.replay", "resume", "scenarios/canonical",
                   "--base-url", base, "--bzr", binary, "--through", name]
        subprocess.run(command, capture_output=True, check=True)

    candidate = (binary, "", digest(binary))
    reader = collision.actor(candidate, Path("state"), os.environ, "rosa-marin")
    blockers.traversal(reader, ids, resume)
    return
```

5. In live_test.walkthrough after the exact duplicates/collision/undo result,
   keep the four strict boundaries. Include both static traversal diagnostic
   names in PROBES. In packaged.replay count both success lines alongside
   the queue line and require each count to equal one before admission.

```python
result = python(helper, "blockers", scenario_hash)
require(result == "checked blocker traversal", "missing blocker traversal")
print("blocker traversal passed", flush=True)
```

   Use `blocker visibility passed` for the earlier case. Document these lines
   and the two extra reads in the functional guide and register
   `python3 -B tests/live/test_blockers.py` beside the queue test in Makefile.
6. Run the focused commands again. Expect OK and confirm failures on removing
   an assertion and each marker gate, then restore. Run `make lint && make test`
   and expect zero failures. Commit the case. Run `make functional-test` with
   the approved 5.0 image and expect zero failures. On a fresh private triage
   project use a wrapper altering one denial to complete and expect refusal
   and cleanup. Run `make live-canonical` and expect both lines and
   `live-canonical passed` after cleanup. Keep raw results private.
