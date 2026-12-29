"""Select and summarize the existing live smoke target for Actions."""

import re
import subprocess
import sys
import time
from os import environ
from pathlib import Path


def report(message):
    line = f"Live smoke attempt {environ['GITHUB_RUN_ATTEMPT']} — {message}"
    print(line)
    with Path(environ["GITHUB_STEP_SUMMARY"]).open("a") as summary:
        print(line, file=summary)


def docs_only():
    base = environ.get("BASE_SHA") or revision("^1")
    if not re.fullmatch("[0-9a-f]{40}", base):
        report("Missing PR base, running smoke")
        return False
    result = subprocess.run(
        ["git", "diff", "--no-renames", "--name-only", "-z", f"{base}...HEAD"],
        capture_output=True,
    )
    if result.returncode or result.stderr:
        report("Uncertain diff, running smoke")
        return False
    paths = result.stdout.split(b"\0")[:-1]
    return bool(paths) and all(
        path in (b"README.md", b"CHANGELOG.md", b"CONTRIBUTING.md", b"RELEASING.md")
        or (path.startswith(b"docs/") and path.endswith(b".md"))
        for path in paths
    )


def smoke(sha):
    start = time.monotonic()
    run = subprocess.run(
        ["make", "live-test"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT
    )
    elapsed = time.monotonic() - start
    lines = run.stdout.decode(errors="replace").splitlines()
    identity = re.compile(rf"bzr={sha} bzr-live=[0-9a-f]{{40}}")
    pair = next((line for line in lines if identity.fullmatch(line)), "")
    failure = next((line for line in lines if line.startswith("FAILED ")), "")
    complete = bool(pair) and lines[-1] == "live-test passed"
    passed = complete and run.returncode == 0 and not failure
    stage = re.match(
        r"FAILED (build|fixture|init|up|scenario|smoke|search-policy-smoke|"
        r"clean|workspace|cancellation)\b",
        failure,
    )
    result = "PASSED" if passed else "FAILED " + (stage[1] if stage else "evidence")
    report(f"{result} {pair or sha} in {elapsed:.1f} seconds")
    return int(not passed)


def revision(parent):
    return subprocess.check_output(
        ["git", "rev-parse", environ["GITHUB_SHA"] + parent], text=True
    ).strip()


def main():
    pr = environ["GITHUB_EVENT_NAME"] == "pull_request"
    selecting = sys.argv[1] == "select"
    sha = (environ.get("HEAD_SHA") or revision("^2")) if pr else environ["GITHUB_SHA"]
    if pr and selecting:
        subprocess.run(["git", "checkout", "--detach", "--quiet", sha], check=True)
    if subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip() != sha:
        report("FAILED checkout")
        return 1
    if selecting:
        skip = pr and docs_only()
        report(f"{sha} SKIPPED documentation" if skip else f"{sha} selected")
        with Path(environ["GITHUB_OUTPUT"]).open("a") as output:
            print("run=false" if skip else "run=true", file=output)
        return 0
    return smoke(sha)


if __name__ == "__main__":
    sys.exit(main())
