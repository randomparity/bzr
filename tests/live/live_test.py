"""Run smoke or the canonical release against a disposable bzr-live fixture."""

import hashlib
import os
import re
import signal
import socket
import subprocess
import sys
import tempfile
import time
from contextlib import contextmanager
from pathlib import Path

PIN = "251783b3ed2a90a2eeaa6be1b7f169bf2fa8154f"
URL = "https://github.com/randomparity/bzr-live.git"
CANCELLED = False
ROOT = Path(__file__).resolve().parents[2]


def cancel(*_):
    global CANCELLED
    CANCELLED = True


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


@contextmanager
def stage(name):
    start = time.monotonic()
    try:
        if name != "clean":
            require(not CANCELLED, "cancelled")
            print(f"starting {name}", flush=True)
        yield
        require(not CANCELLED or name == "clean", "cancelled")
    except (OSError, RuntimeError, KeyboardInterrupt) as error:
        reason = str(error) if isinstance(error, RuntimeError) else type(error).__name__
        print(f"FAILED {name}: {reason}", file=sys.stderr, flush=True)
        raise
    finally:
        print(f"{name} duration={time.monotonic() - start:.2f}s", flush=True)


def verification_failure(stderr):
    report = re.search(
        rb"^verify failed: checks=[0-9]+ minimum=[0-9]+ deficit=([0-9]+) "
        rb"divergences=([0-9]+) unverifiable=([0-9]+)$",
        stderr,
        re.MULTILINE,
    )
    if report:
        for count, reason in zip(report.groups(), ("coverage", "divergence", "unverifiable")):
            if count != b"0":
                return reason
    return "verification"


def run(*args, cwd=ROOT, env=None, probe=False, label=None):
    result = subprocess.run(args, cwd=cwd, env=env, capture_output=True, start_new_session=True)
    if result.returncode:
        if "--acceptance" in args:
            raise RuntimeError(verification_failure(result.stderr))
        if probe:
            for line in reversed(result.stderr.splitlines()):
                if line in PROBES:
                    raise RuntimeError(line.decode())
        name = "candidate" if isinstance(args[0], Path) else args[0]
        raise RuntimeError(f"{label or name} exited {result.returncode}")
    return result.stdout.decode(errors="replace").strip()


def digest(binary):
    require(binary.is_file() and not binary.is_symlink(), "missing or linked candidate")
    return hashlib.sha256(binary.read_bytes()).hexdigest()


def install_candidate(root):
    # Cargo can place release builds under a configured target triple. A private
    # install root keeps the selected executable independent of that layout.
    install = root / "candidate"
    target = root / "target"
    run(
        "cargo",
        "install",
        "--path",
        ".",
        "--locked",
        "--bin",
        "bzr",
        "--root",
        install,
        "--target-dir",
        target,
    )
    return install / "bin/bzr"


def build(root, canonical=False):
    # Hooks can export another repository's GIT_DIR and related selectors.
    git_env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    sha = run("git", "rev-parse", "HEAD", env=git_env)
    require(re.fullmatch("[0-9a-f]{40}", sha), "invalid checkout revision")
    print(f"bzr={sha} bzr-live={PIN}", flush=True)
    if "BZR_LIVE_BZR" in os.environ:
        require(canonical, "unset BZR_LIVE_BZR to test this checkout")
        binary = Path(os.environ["BZR_LIVE_BZR"])
        require(binary.is_absolute(), "supply an absolute candidate path")
    else:
        binary = install_candidate(root)
    checksum = digest(binary)
    version = run(binary, "--version")
    short = run("git", "rev-parse", "--short=8", "HEAD", env=git_env)
    require(sha.startswith(short) and len(short) >= 8, "checkout revision changed")
    pattern = r"[\w.+-]{1,128}"
    if canonical:
        manifest = (ROOT / "Cargo.toml").read_text()
        package = re.search(r'^version = "([\w.+-]{1,128})"', manifest, re.MULTILINE)
        if not package:
            raise RuntimeError("missing package version")
        pattern = re.escape(package[1])
    require(re.fullmatch(rf"bzr {pattern} \({short}\)", version), "wrong candidate version")
    print(f"{version} sha256={checksum}", flush=True)
    return binary, version, checksum


def checkout(fixture, env):
    require(re.fullmatch("[0-9a-f]{40}", PIN), "expected full fixture commit")
    fixture.mkdir()
    run("git", "init", "-q", cwd=fixture, env=env, label="git init")
    run("git", "fetch", "--depth=1", URL, PIN, cwd=fixture, env=env, label="git fetch")
    run("git", "checkout", "--detach", PIN, cwd=fixture, env=env, label="git checkout")
    require(
        run("git", "rev-parse", "HEAD", cwd=fixture, env=env, label="git rev-parse") == PIN,
        "wrong fixture revision",
    )


def environment(root, binary):
    home = root / "home"
    home.mkdir()
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        port = listener.getsockname()[1]
    host = run("docker", "context", "inspect", "--format", "{{.Endpoints.docker.Host}}")
    require(host.startswith("unix:///"), "select local Docker via a Unix socket")
    return {
        "PATH": os.environ["PATH"],
        "DOCKER_HOST": host,
        "HOME": str(home),
        "TMPDIR": str(root),
        "DOCKER_CONFIG": str(Path(os.getenv("DOCKER_CONFIG") or Path.home() / ".docker").resolve()),
        "BZR_LIVE_BZR": str(binary),
        "BZ_PORT": str(port),
        "UV_LINK_MODE": "copy",
        "UV_PYTHON_INSTALL_DIR": run("uv", "python", "dir"),
        "UV_CACHE_DIR": run("uv", "cache", "dir"),
    }


def scenario(fixture, env):
    info = run(
        "uv",
        "run",
        "--python",
        "3.11",
        "python",
        "-c",
        "from bzr_live.scenario import load_scenario; "
        "s=load_scenario('scenarios/smoke'); print(s.events[-1].name, s.digest)",
        cwd=fixture,
        env=env,
    )
    require(re.fullmatch(r"[\w.-]+ [0-9a-f]{64}", info), "invalid smoke boundary or digest")
    event, checksum = info.split()
    print(f"boundary={event} scenario_sha256={checksum}", flush=True)
    env["PATH"] = str(fixture / ".venv/bin") + os.pathsep + env["PATH"]
    return f"acceptance passed: smoke {info}"


def exercise(make, candidate, expected):
    binary, version, checksum = candidate
    checks = (
        ("smoke", "smoke scenario"),
        ("search-policy-smoke", "search policy smoke"),
    )
    for goal, label in checks:
        with stage(goal):
            require(digest(binary) == checksum, "candidate changed before check")
            lines = make(goal).splitlines()
            require(digest(binary) == checksum, "candidate changed during check")
            require(f"{label}: bzr under test: {version}" in lines, "wrong reported version")
            if goal == "smoke":
                matches = [line for line in lines if line.startswith("acceptance passed:")]
                require(matches == [expected, expected], "missing or mismatched acceptance")
            require(lines and lines[-1] == f"{label}: OK", "missing completion marker")


def check_project(fixture, env):
    project = "bzr-live-" + hashlib.sha256(os.fsencode(fixture)).hexdigest()[:12]
    print(f"project={project}", flush=True)
    for resource in ("container", "network", "volume", "image"):
        cmd = ["docker", resource, "ls", "--quiet"]
        if resource == "container":
            cmd.append("--all")
        label = f"label=com.docker.compose.project={project}"
        require(not run(*cmd, "--filter", label, env=env), "Compose project occupied")
    return project


COLLISION_FAILURES = {
    "collision rollback",
    *(
        f"collision {step}{suffix}"
        for step in ("edit", "single", "batch")
        for suffix in ("", " and rollback")
    ),
}
RECEIPT_FAILURES = {
    "receipts rollback",
    *(
        f"receipts {step}{suffix}"
        for step in ("preview", "batch", "requests", "evidence")
        for suffix in ("", " and rollback")
    ),
}
UNDO_FAILURES = {
    "undo rollback",
    *(
        f"undo {step}{suffix}"
        for step in ("setup", "round trip", "stale setup", "stale refusal")
        for suffix in ("", " and rollback")
    ),
}
DUPLICATE_FAILURES = {
    "duplicates journal",
    "duplicates summary",
    "duplicates id",
    "duplicates empty control",
    "duplicates unsupported",
    "invalid duplicate error",
    "missing duplicates check",
}
PROBES = {
    b"installed dependencies",
    b"installed readiness",
    b"installed reporting",
    *(reason.encode() for reason in DUPLICATE_FAILURES),
    b"duplicates",
    *(reason.encode() for reason in UNDO_FAILURES),
    b"undo baseline",
    *(reason.encode() for reason in RECEIPT_FAILURES),
    b"query snapshots",
    b"query control",
    b"query control and rollback",
    b"query rollback",
    b"query comparisons",
    b"query visibility",
    b"query visibility and rollback",
    b"query visibility rollback",
    b"query history",
    b"receipts checkpoint",
    b"receipts baseline",
    *(reason.encode() for reason in COLLISION_FAILURES),
    b"collision checkpoint",
    b"collision baseline",
    b"intake",
    b"wrong report",
    b"wrong status",
    b"wrong assignment",
    b"triage history",
    b"partial result",
    b"expected records",
    b"invalid or duplicate ID",
    b"invalid depth",
    b"wrong payments baseline",
    b"wrong walk",
    b"missing export",
    b"wrong tracker",
    b"tracker already resolved",
    b"open resolution",
    b"missing sign-off",
    b"missing tracker",
    b"tracker resolution",
    b"missing or repeated history",
    b"missing time",
    b"time zone missing",
    b"reversed sign-off",
    b"ID drift",
    b"incomplete journal",
    b"missing actor",
    b"scenario changed",
    b"wrong event count",
    b"wrong bug count",
    b"assignment",
    b"history",
    b"payments",
    b"payments actor",
    b"payments rows",
    b"payments pagination",
    b"links",
    b"open blockers",
    b"resolved blocker",
    b"tracker",
    b"moves",
    b"journal",
    *(f"open grant {i}".encode() for i in range(1, 7)),
}
STOPS = {
    "intake-closed": 722,
    "active-triage-closed": 998,
    "release-blocker-analysis-closed": 1130,
    "post-release-cleanup-closed": 1174,
}


def accepted(output, event, checksum):
    lines = output.splitlines()
    require(len(lines) == 2, "incomplete or ambiguous verification")
    report = re.fullmatch(r"verify: ([0-9]{1,8}) checks, 0 divergences, 0 unverifiable", lines[0])
    require(report and int(report[1]) >= STOPS[event], "coverage or verification failure")
    marker = f"acceptance passed: canonical {event} {checksum}"
    require(lines[1] == marker, "wrong acceptance marker")
    print(lines[0], marker, flush=True)


def walkthrough(fixture, env, candidate):
    binary, _, checksum = candidate
    base = "http://127.0.0.1:" + env["BZ_PORT"] + "/"
    args = ["scenarios/canonical", "--state-root", "state", "--base-url", base, "--bzr", binary]
    interpreter = ["uv", "run", "--locked", "--python", "3.13", "python", "-B"]
    helper = ROOT / "tests/live/release_checks.py"

    def python(*parts):
        require(digest(binary) == checksum, "candidate changed")
        result = run(*interpreter, *parts, cwd=fixture, env=env, probe=parts[0] == helper)
        require(digest(binary) == checksum, "candidate changed")
        return result

    with stage("canonical scenario"):
        scenario_hash = python(helper, "scenario")
        require(re.fullmatch("[0-9a-f]{64}", scenario_hash), "invalid scenario")
        print(f"scenario_sha256={scenario_hash} bugs=301 events=1396", flush=True)
    with stage("provision"):
        python("-m", "bzr_live.provision", *args)
    before = ""
    completed = 0
    for event in STOPS:
        through = [*args, "--through", event]
        with stage(event + " replay"):
            python("-m", "bzr_live.replay", "resume" if completed else "replay", *through)
        with stage(event + " strict acceptance"):
            output = python("-m", "bzr_live.replay", "verify", "--acceptance", *through)
            accepted(output, event, scenario_hash)
        with stage(event + " candidate reads"):
            result = python(helper, event, scenario_hash, before)
            if event == "release-blocker-analysis-closed":
                prefix = "checked receipts snapshots visibility dependencies reports "
                require(
                    re.fullmatch(prefix + r"[a-f0-9]{64} [a-f0-9]{64}( [1-9][0-9]*){37}", result),
                    "missing receipts, snapshots, visibility, dependencies or reporting baseline",
                )
                before = result.removeprefix(prefix)
                print("receipts passed and restored", flush=True)
                print("query snapshots passed and restored", flush=True)
                print("query visibility passed and restored", flush=True)
                print("installed dependencies passed", flush=True)
                print("installed reporting baseline passed", flush=True)
                print("payments 37/0, six open sign-offs", flush=True)
            elif event == "active-triage-closed":
                require(
                    result == "checked duplicates collision undo",
                    "missing duplicates, collision or undo check",
                )
                print("duplicates passed", flush=True)
                print("collision passed and restored", flush=True)
                print("undo passed and restored", flush=True)
                with stage("blocker traversal"):
                    result = python(helper, "blockers", scenario_hash)
                    require(result == "checked blocker traversal", "missing blocker traversal")
                print("blocker traversal passed", flush=True)
            elif event == "post-release-cleanup-closed":
                require(
                    result == "checked comparisons history readiness reports",
                    "missing comparisons, history, readiness or reporting",
                )
                print("installed readiness passed", flush=True)
                print("installed reporting comparison passed", flush=True)
                print("weekly status: 10 moves, 3 closures, 0 reopenings", flush=True)
                print("query comparisons and history passed", flush=True)
                print("payments 27/10, six resolved trackers", flush=True)
            else:
                require(result == "checked", "missing checks")
            completed += 1
    require(completed == 4 and before, "incomplete walkthrough")


def live(root, canonical=False):
    fixture = root / "fixture"
    with stage("build"):
        candidate = build(root, canonical)
    if canonical:
        import triage

        with stage("flag queues"):
            isolated = root / "triage"
            isolated.mkdir(mode=0o700)
            triage.check(candidate[0], isolated, selected=candidate, stage=stage)
            require(digest(candidate[0]) == candidate[2], "candidate changed")
        print("flag queues passed and restored", flush=True)
        print("blocker visibility passed", flush=True)
    with stage("fixture"):
        env = environment(root, candidate[0])
        checkout(fixture, env)
        project = check_project(fixture, env)

    def make(goal):
        return run("make", goal, cwd=fixture, env=env)

    with stage("init"):
        make("init")
        require((fixture / ".env").is_file(), "missing fixture configuration")
    try:
        with stage("up"):
            require(
                "Bugzilla is ready on the configured loopback URL." in make("up").splitlines(),
                "missing startup confirmation",
            )
            endpoint = run(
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
            require(endpoint == "127.0.0.1:" + env["BZ_PORT"], "wrong loopback mapping")
        if canonical:
            walkthrough(fixture, env, candidate)
        else:
            with stage("scenario"):
                expected = scenario(fixture, env)
            exercise(make, candidate, expected)
    finally:
        with stage("clean"):
            env["CONFIRM_CLEAN"] = "1"
            make("clean")
            require(not (fixture / ".env").exists(), "incomplete cleanup")


def main(canonical=False):
    started = time.monotonic()
    operation = "setup"
    try:
        with tempfile.TemporaryDirectory(prefix="bzr-live-") as temp:
            root = Path(temp).resolve()
            operation = "cleanup"
            try:
                live(root, canonical)
            except (OSError, RuntimeError, KeyboardInterrupt):
                # The stage already reported the failure without raw child output.
                return 1
    except OSError as error:
        print(f"FAILED workspace {operation}: {type(error).__name__}", file=sys.stderr)
        return 1
    finally:
        print(f"total duration={time.monotonic() - started:.2f}s")
    if CANCELLED:
        print("FAILED cancellation during cleanup", file=sys.stderr)
        return 1
    print("live-canonical passed" if canonical else "live-test passed")
    return 0


if __name__ == "__main__":
    for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        signal.signal(sig, cancel)
    if sys.argv[1:] not in ([], ["canonical"]):
        sys.exit("expected no argument or canonical")
    sys.exit(main(sys.argv[1:] == ["canonical"]))
