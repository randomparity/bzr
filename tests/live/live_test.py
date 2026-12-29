"""Run the checkout against a disposable bzr-live fixture."""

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


def run(*args, cwd=ROOT, env=None):
    result = subprocess.run(args, cwd=cwd, env=env, capture_output=True, start_new_session=True)
    require(result.returncode == 0, f"{Path(args[0]).name} exited {result.returncode}")
    return result.stdout.decode(errors="replace").strip()


def digest(binary):
    require(binary.is_file() and not binary.is_symlink(), "missing or linked candidate")
    return hashlib.sha256(binary.read_bytes()).hexdigest()


def build(root):
    sha = run("git", "rev-parse", "HEAD")
    require(re.fullmatch("[0-9a-f]{40}", sha), "invalid checkout revision")
    print(f"bzr={sha} bzr-live={PIN}", flush=True)
    require("BZR_LIVE_BZR" not in os.environ, "unset BZR_LIVE_BZR to test this checkout")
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
    binary = install / "bin/bzr"
    checksum = digest(binary)
    version = run(binary, "--version")
    short = run("git", "rev-parse", "--short=8", "HEAD")
    require(sha.startswith(short) and len(short) >= 8, "checkout revision changed")
    require(re.fullmatch(rf"bzr [\w.+-]+ \({short}\)", version), "wrong candidate version")
    print(f"{version} sha256={checksum}", flush=True)
    return binary, version, checksum


def checkout(fixture, env):
    require(re.fullmatch("[0-9a-f]{40}", PIN), "expected full fixture commit")
    fixture.mkdir()
    run("git", "init", "-q", cwd=fixture, env=env)
    run("git", "fetch", "--depth=1", URL, PIN, cwd=fixture, env=env)
    run("git", "checkout", "--detach", PIN, cwd=fixture, env=env)
    require(run("git", "rev-parse", "HEAD", cwd=fixture, env=env) == PIN, "wrong fixture revision")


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
    checks = (("smoke", "smoke scenario"), ("search-policy-smoke", "search policy smoke"))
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


def live(root):
    fixture = root / "fixture"
    with stage("build"):
        candidate = build(root)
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
        with stage("scenario"):
            expected = scenario(fixture, env)
        exercise(make, candidate, expected)
    finally:
        with stage("clean"):
            env["CONFIRM_CLEAN"] = "1"
            make("clean")
            require(not (fixture / ".env").exists(), "incomplete cleanup")


def main():
    started = time.monotonic()
    operation = "setup"
    try:
        with tempfile.TemporaryDirectory(prefix="bzr-live-") as temp:
            root = Path(temp).resolve()
            operation = "cleanup"
            try:
                live(root)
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
    print("live-test passed")
    return 0


if __name__ == "__main__":
    for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        signal.signal(sig, cancel)
    sys.exit(main())
