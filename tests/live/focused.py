"""Run one local check with explicit consent to discard active fixture data."""

import argparse
import fcntl
import json
import os
import signal
import stat
import sys
import tempfile
import time
from contextlib import contextmanager
from pathlib import Path

import collision
import live_test as live
import receipts
import undo
from live_test import require, run
from release_checks import duplicates, intake

EVENT = "intake-closed"
CHECKS = {
    "intake-search": EVENT,
    "intake-update": EVENT,
    "duplicates": collision.EVENT,
    "collision": collision.EVENT,
    "undo": collision.EVENT,
    "receipts": receipts.EVENT,
}
SAFE_ASSERTIONS = {
    *live.DUPLICATE_FAILURES,
    *live.RECEIPT_FAILURES,
    *live.COLLISION_FAILURES,
    *live.UNDO_FAILURES,
    "cancelled",
    "wrong root",
    "wrong fixture revision",
    "dirty fixture",
    "need owner-only store and state",
    "wrong project",
    "wrong journal",
    "missing actor",
    "candidate changed",
    "partial result",
    "expected records",
    "invalid or duplicate ID",
    "invalid depth",
    "wrong report",
    "wrong status",
    "wrong view",
    "wrong milestone",
}


@contextmanager
def stage(label, *, cancellable=False):
    try:
        if cancellable:
            require(not live.CANCELLED, "cancelled")
        yield
    except (Exception, KeyboardInterrupt) as error:
        reason = type(error).__name__
        if type(error) is RuntimeError and str(error) in SAFE_ASSERTIONS:
            reason = str(error)
        print(f"FAILED {label} ({reason})", file=sys.stderr, flush=True)
        raise


class Selection(argparse.ArgumentParser):
    def error(self, message):
        super().error(
            "Select a prepared checkpoint and its matching check. "
            "Use --replace only to discard both volumes and active state."
        )


def options(argv):
    parser = Selection(allow_abbrev=False)
    parser.add_argument("--fixture", type=Path, required=True, action="append")
    parser.add_argument("--checkpoint", choices=CHECKS.values(), required=True, action="append")
    parser.add_argument(
        "--check",
        choices=CHECKS,
        required=True,
        action="append",
    )
    parser.add_argument(
        "--replace",
        action="store_true",
        required=True,
        help="discard both active volumes and runner state",
    )
    args = parser.parse_args(argv)
    for name in ("fixture", "checkpoint", "check"):
        values = getattr(args, name)
        if len(values) != 1:
            parser.error(f"select --{name} exactly once")
        setattr(args, name, values[0])
    if CHECKS[args.check] != args.checkpoint:
        parser.error("wrong checkpoint")
    return args


class CheckoutRefusal(RuntimeError):
    """A fixed, public remedy for a failed checkout preflight."""


@contextmanager
def exclusive(root):
    remedy = "Invalid checkout path. Set --fixture to the absolute physical checkout root."
    try:
        physical = root.is_absolute() and root == root.resolve(strict=True)
    except (OSError, RuntimeError) as error:
        raise CheckoutRefusal(remedy) from error
    if not physical:
        raise CheckoutRefusal(remedy)
    fd = os.open(root, os.O_RDONLY | os.O_DIRECTORY)
    try:
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError as error:
            raise CheckoutRefusal(
                "Checkout lock busy. Wait for the other writer to finish and retry."
            ) from error
        yield
    finally:
        os.close(fd)


def check_checkout(root, env):
    def git(*args):
        return run("git", *args, cwd=root, env=env)

    require(git("rev-parse", "--show-toplevel") == str(root), "wrong root")
    require(git("rev-parse", "HEAD") == live.PIN, "wrong fixture revision")
    require(not git("status", "--porcelain"), "dirty fixture")
    store = root.with_name(root.name + "-checkpoints")
    for directory in (store, root / "state"):
        info = directory.lstat()
        require(
            info.st_uid == os.getuid() and info.st_mode == stat.S_IFDIR | 0o700,
            "need owner-only store and state",
        )
    return store


def milestone(read, number, expected):
    bug = read("view", str(number))["data"]
    require(type(bug["id"]) is int and bug["id"] == number, "wrong view")
    require(bug["target_milestone"] == expected, "wrong milestone")


def exercise(check, restore, number):
    def baseline():
        read = restore()
        with stage("search"):
            intake(read, number)
        with stage("milestone"):
            milestone(read, number, "---")
        print(f"baseline id={number} status=CONFIRMED milestone=---")
        return read

    with stage("restore and baseline", cancellable=True):
        read = baseline()
    if check == "intake-update":
        try:
            with stage("update", cancellable=True):
                read("update", "--target-milestone", "store-m-4-0", "--", str(number))
            with stage("readback", cancellable=True):
                milestone(read, number, "store-m-4-0")
        finally:
            with stage("cleanup"):
                baseline()


def prepare(root, fixture, store, candidate, env, *, event=EVENT):
    """Validate the archived journal before returning the selected check."""
    from bzr_live import checkpoint, demo
    from bzr_live.provision import KeyStore
    from bzr_live.scenario import JournalStore, load_scenario
    from bzr_live.verify import canonical
    from payments import ROSA

    binary, _, checksum = candidate
    state = fixture / "state"
    scenario = load_scenario(fixture / "scenarios/canonical")
    print(f"scenario_sha256={scenario.digest}")
    paths = checkpoint.validate_paths("restore", fixture, event, str(store), str(state))
    fingerprint = checkpoint.stack_fingerprint(fixture, state)
    checkpoint.validate_bundle(paths.final, name=event, revision=live.PIN, fingerprint=fingerprint)
    archived = root / "archive"
    checkpoint.extract_runner_archive(paths.final / "runner-state.tar", archived)

    def resolve(directory):
        with JournalStore(directory / "journal/canonical") as journal:
            return canonical.resolve(scenario, journal, event)

    with stage("archived journal"):
        ids = resolve(archived)
    project = demo.compose_project_name(str(fixture))
    port = str(demo.endpoint()[1])
    address = "127.0.0.1:" + port

    restore_args = [Path(sys.executable), "-B", "-m", "bzr_live.demo", "restore", event]
    compose = ["docker", "compose", "--project-name", project, "--file", "compose.yaml"]
    server = ["--server-url", f"http://{address}/"]
    actor = ["--server-api-key-env", "ROSA_KEY", "--server-email", ROSA]
    cli = [binary, "--json", "--no-input", *server, *actor, "bug"]

    def restore():
        with stage("fixture restore"):
            python_env = dict(env, PYTHONPATH=str(fixture / "src"))
            run(*restore_args, "--replace", cwd=fixture, env=python_env)
        with stage("project port"):
            published = run(*compose, "port", "bugzilla", "80", cwd=fixture, env=env)
            require(published == address, "wrong project")
        with stage("restored journal"):
            require(resolve(state) == ids, "wrong journal")

    def intake_restore():
        restore()
        with stage("actor"):
            key = KeyStore(state).actor_key("rosa-marin")
            require(key, "missing actor")
            profile = dict(env, ROSA_KEY=key)

        def read(*args):
            require(live.digest(binary) == checksum, "candidate changed")
            output = run(*cli, *args, env=profile)
            require(live.digest(binary) == checksum, "candidate changed")
            return json.loads(output)

        return read

    def check(name):
        if event == EVENT:
            exercise(name, intake_restore, ids[canonical.REPORT])
            return
        with stage(name, cancellable=True):
            restore()
            profile = dict(env, BZ_PORT=port)
            if name == "duplicates":
                result = duplicates(candidate, fixture, profile, ids)
                require(result == "duplicates", "missing duplicates check")
            else:
                probe = {"collision": collision, "undo": undo, "receipts": receipts}[name]
                probe.exercise(candidate, fixture, profile, ids, restore)

    return check


def main(argv):
    args = options(argv)
    start = time.monotonic()
    print(f"focused check={args.check} boundary={args.checkpoint}")
    try:
        with tempfile.TemporaryDirectory() as tmp, exclusive(args.fixture):
            root = Path(tmp).resolve()
            with stage("candidate", cancellable=True):
                candidate = live.build(root, canonical=True)
                env = live.environment(root, candidate[0])
                del env["BZ_PORT"]
            with stage("fixture revision and private paths"):
                store = check_checkout(args.fixture, env)
            sys.path.insert(0, str(args.fixture / "src"))
            with stage("bundle and archived canonical journal"):
                check = prepare(root, args.fixture, store, candidate, env, event=args.checkpoint)
            check(args.check)
            require(not live.CANCELLED, "cancelled")
    except CheckoutRefusal as refusal:
        print(refusal, file=sys.stderr)
        return 1
    except (Exception, KeyboardInterrupt) as error:
        print(
            f"Focused failure ({type(error).__name__}). Stop writers. Check pin, "
            "port and permissions. Retry restore or prepare a fresh dedicated "
            "checkout per docs/demo-runbook.md.",
            file=sys.stderr,
        )
        return 1
    finally:
        print(f"duration={time.monotonic() - start:.2f}s")
    print("focused only: passed")
    return 0


if __name__ == "__main__":
    for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        signal.signal(sig, live.cancel)
    sys.exit(main(sys.argv[1:]))
