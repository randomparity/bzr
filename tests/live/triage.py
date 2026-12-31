"""Exercise one selected bzr against the disposable triage scenario."""

import argparse
import re
import signal
import subprocess
import sys
import tempfile
from pathlib import Path

import live_test as live

LAUNCHER = Path(__file__).resolve().with_name("triage_profile.py")
BOUNDARY = "restrict-blocker"
DIGEST = "da91edc2887800ba3b59f6817cf80391b2cf7d29ffb5e1641a189ca119ace906"
ACCEPT = f"acceptance passed: triage {BOUNDARY} {DIGEST}"


def exercise(fixture, env, version, *, queues=False):
    case = "tests.triage_live.TriageLive.test_triage"
    command = ["uv", "run", "--locked", "--python", "3.11", "python", "-B"]
    if queues:
        command.append(str(LAUNCHER.with_name("flag_queues.py")))
    else:
        command.extend(["-m", "unittest", case])
    result = subprocess.run(
        command,
        cwd=fixture,
        env=env,
        capture_output=True,
        start_new_session=True,
    )
    error = result.stderr.decode(errors="replace").strip()
    if result.returncode:
        if queues:
            phase = re.search(
                r"^RuntimeError: ((?:attachment|pending queues|(?:grant|clear)(?: queues)?)"
                r"(?: and rollback)?|rollback|blocker visibility)$",
                error,
                re.MULTILINE,
            )
            raise RuntimeError(phase[1] if phase else "triage baseline or checkpoint")
        frames = re.findall(r'/tests/triage_live\.py", line ([0-9]{1,4}),', error)
        site = f" at triage_live.py:{frames[-1]}" if frames else ""
        raise RuntimeError(f"fixture test failed{site}")
    lines = result.stdout.decode(errors="replace").splitlines()
    live.require(error.endswith("\nOK") or error == "OK", "missing test completion")
    if queues:
        live.require(
            lines.count("checked blocker visibility") == 1, "missing blocker visibility"
        )
        live.require(
            lines.count("checked flag queues and rollback") == 1, "missing queues"
        )
    for label, expected in (
        ("revision", live.PIN),
        ("version", version),
        ("baseline", ACCEPT),
    ):
        live.require(lines.count(expected) == 1, f"missing or repeated {label}")


def check(binary, root, *, selected=None, stage=live.stage):
    fixture = root / "fixture"
    with stage("candidate"):
        checksum = live.digest(binary)
        env = live.environment(root, LAUNCHER)
        sha = live.run("git", "rev-parse", "HEAD", env=env)
        env["TRIAGE_BINARY"] = str(binary)
        version = live.run(LAUNCHER, "--version", env=env)
        match = re.fullmatch(r"bzr [\w.+-]+ \(([0-9a-f]{8,40})\)", version)
        live.require(re.fullmatch("[0-9a-f]{40}", sha), "invalid checkout revision")
        live.require(
            match and sha.startswith(match[1]), "candidate must match checkout HEAD"
        )
        if selected is not None:
            live.require(selected == (binary, version, checksum), "candidate changed")
        print(f"bzr={sha} bzr-live={live.PIN} {version} sha256={checksum}", flush=True)
        print(f"boundary={BOUNDARY} scenario_sha256={DIGEST}", flush=True)
    with stage("fixture"):
        live.checkout(fixture, env)
        project = live.check_project(fixture, env)
        live.run("make", "init", cwd=fixture, env=env)
        live.require((fixture / ".env").is_file(), "missing fixture configuration")
    try:
        with stage("up"):
            output = live.run("make", "up", cwd=fixture, env=env)
            ready = "Bugzilla is ready on the configured loopback URL."
            live.require(ready in output.splitlines(), "missing startup confirmation")
            endpoint = live.run(
                "docker",
                "compose",
                "--project-name",
                project,
                "port",
                "bugzilla",
                "80",
                cwd=fixture,
                env=env,
            )
            live.require(
                endpoint == "127.0.0.1:" + env["BZ_PORT"], "wrong loopback mapping"
            )
        with stage("triage"):
            live.require(
                live.digest(binary) == checksum, "candidate changed before test"
            )
            exercise(fixture, env, version, queues=selected is not None)
            live.require(
                live.digest(binary) == checksum, "candidate changed during test"
            )
    finally:
        with stage("clean"):
            env["CONFIRM_CLEAN"] = "1"
            live.run("make", "clean", cwd=fixture, env=env)
            live.require(not (fixture / ".env").exists(), "incomplete cleanup")


def main(binary):
    try:
        with tempfile.TemporaryDirectory(prefix="triage-") as temp:
            check(binary.absolute(), Path(temp).resolve())
    except OSError as error:
        print(f"FAILED workspace: {type(error).__name__}", file=sys.stderr)
        return 1
    except RuntimeError:
        # live.stage has already printed the safe diagnostic.
        return 1
    if live.CANCELLED:
        print("FAILED cancellation during cleanup", file=sys.stderr)
        return 1
    print("triage passed")
    return 0


def handle_signals():
    for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        signal.signal(sig, live.cancel)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    handle_signals()
    sys.exit(main(parser.parse_args().candidate))
