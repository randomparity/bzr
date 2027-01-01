"""Bind package verification to the release job's staged archive."""

import hashlib
import os
import re
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path


def require(condition, reason):
    if not condition:
        raise RuntimeError(reason)


def extract(archive, binary):
    """Copy the one executable by content, ignoring archive-controlled paths."""
    with tarfile.open(archive, "r:gz") as package:
        root = archive.name.removesuffix(".tar.gz")
        members = []
        for entry in package:
            path = Path(entry.name)
            require(str(path) == entry.name and ".." not in path.parts, "ambiguous member")
            require(path.parts[:1] == (root,), "wrong archive root")
            require(entry.isfile() or entry.isdir(), "unexpected link or special file")
            if entry.name == f"{root}/bzr":
                members.append(entry)
        require(len(members) == 1, "expected one tagged bzr executable")
        item = members[0]
        require(item.isfile() and item.mode & 0o111, "expected regular executable")
        source = package.extractfile(item)
        if source is None:
            raise RuntimeError("missing binary data")
        with source:
            data = source.read()
    require(
        data.startswith(b"\x7fELF\x02\x01") and data[18:20] == b"\x3e\0",
        "wrong ELF target",
    )
    require(b"/lib64/ld-linux-x86-64.so.2\0" in data, "expected GNU loader")
    binary.write_bytes(data)
    binary.chmod(0o700)


def replay(archive, tag):
    with tempfile.TemporaryDirectory() as temp:
        binary = Path(temp).resolve() / "bzr"
        extract(archive, binary)
        checksum = hashlib.sha256(binary.read_bytes()).hexdigest()
        # The runner validates the embedded short revision against this checkout.
        with subprocess.Popen(
            ["make", "live-canonical"],
            env={**os.environ, "BZR_LIVE_BZR": str(binary)},
            stdout=subprocess.PIPE,
            text=True,
        ) as result:
            if result.stdout is None:
                raise RuntimeError("missing replay output")
            required = {
                "flag queues passed and restored": 0,
                "blocker visibility passed": 0,
                "blocker traversal passed": 0,
                "installed dependencies passed": 0,
                "installed readiness passed": 0,
                "installed reporting baseline passed": 0,
                "installed reporting comparison passed": 0,
            }
            matched = False
            last = ""
            for line in result.stdout:
                print(line, end="", flush=True)
                last = line.rstrip("\n")
                if last in required:
                    required[last] += 1
                if last.startswith(f"bzr {tag[1:]} (") and last.endswith(f") sha256={checksum}"):
                    matched = True
            require(result.wait() == 0, "canonical replay failed")
            require(
                set(required.values()) == {1} and matched and last == "live-canonical passed",
                "missing or mismatched replay",
            )


def gate(mode, directory):
    tag = os.environ["GITHUB_REF_NAME"]
    require(re.fullmatch(r"v[\w.+-]+", tag), "invalid tag")
    archive = directory / f"bzr-{tag}-x86_64-unknown-linux-gnu.tar.gz"
    require(archive.is_file() and not archive.is_symlink(), "missing tagged archive")
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    print(f"{archive.name} sha256={digest}", flush=True)
    if mode == "check":
        require(digest == os.environ.get("TESTED_SHA256"), "untested release archive")
        return
    require(mode == "replay", "expected replay or check")
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    require(head == os.environ["GITHUB_SHA"], "wrong tag checkout")
    replay(archive, tag)
    with Path(os.environ["GITHUB_OUTPUT"]).open("a") as output:
        print(f"sha256={digest}", file=output)


if __name__ == "__main__":
    try:
        gate(sys.argv[1], Path("artifacts"))
    except (
        RuntimeError,
        OSError,
        tarfile.TarError,
        subprocess.CalledProcessError,
    ) as error:
        sys.exit(f"Release gate failed ({error}). Check the build and rerun verification.")
