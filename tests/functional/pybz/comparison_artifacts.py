"""Prepare and verify the two executables used by one comparison invocation."""

import errno
import filecmp
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile


def output(*args, cwd=None, env=None):
    value = subprocess.check_output(args, cwd=cwd, env=env).decode()
    return value[:-1] if value.endswith("\n") else value


def input_digest(root):
    paths = subprocess.check_output(
        [
            "git",
            "ls-files",
            "-cz",
            "--others",
            "--",
            ".cargo",
            "Cargo.toml",
            "Cargo.lock",
            "rust-toolchain.toml",
            "build.rs",
            "src",
            "content",
            "schemas",
            "xtask/Cargo.toml",
        ],
        cwd=root,
    )
    digest = hashlib.sha256()
    for name in sorted(set(paths.split(b"\0")) - {b""}):
        path = root / os.fsdecode(name)
        digest.update(name + b"\0")
        if path.is_symlink():
            digest.update(b"link\0" + os.fsencode(os.readlink(path)) + b"\0")
        if path.exists():
            digest.update(b"file\0" + hashlib.sha256(path.read_bytes()).digest())
        else:
            digest.update(b"missing\0")
    return digest.digest()


def local_probe(binary):
    if not binary.is_file():
        raise FileNotFoundError(binary)
    try:
        return ["version", output(binary, "--version")]
    except OSError as error:
        if error.errno not in (errno.ENOEXEC, errno.ENOENT):
            raise
        return ["incompatible", str(error)]


def copy_executable(source, destination):
    shutil.copyfile(source, destination)
    destination.chmod(0o700)


def sidecar_probe(runtime, sidecar, binary, exchange):
    copy_executable(binary, exchange / "bzr")
    shutil.copyfile(__file__, exchange / "probe.py")
    return json.loads(
        output(runtime, "exec", sidecar, "python", "/work/compare/probe.py", "probe")
    )


def cargo_artifact(messages):
    records = (json.loads(line) for line in messages.splitlines())
    matches = [
        r["executable"]
        for r in records
        if r["reason"] == "compiler-artifact"
        and r["target"]["name"] == "bzr"
        and r["executable"]
    ]
    if len(matches) != 1:
        raise ValueError(
            "Cargo did not identify one bzr release executable; check its build output"
        )
    return Path(matches[0])


def native_release(root, target=None):
    recipe = Path(__file__).with_name("native-release.mk")
    goal = "native-reference" if target is not None else "native"
    env = dict(
        os.environ,
        BZR_COMPARE_REFERENCE_DIR=os.fspath(target) if target is not None else "",
    )
    messages = output(
        "make", "--no-print-directory", "-sf", recipe, goal, cwd=root, env=env
    )
    return cargo_artifact(messages)


def emit_linux_release(revision):
    root = Path.cwd()
    subprocess.run(
        ["git", "config", "--global", "--add", "safe.directory", root], check=True
    )
    if revision != output("git", "rev-parse", "HEAD", cwd=root):
        raise ValueError("builder checkout revision differs; verify worktree mounts")
    built = cargo_artifact(
        output(
            "cargo",
            "build",
            "--locked",
            "--release",
            "--bin",
            "bzr",
            "--message-format=json-render-diagnostics",
            "--features",
            "vendored-keyring",
            "--target-dir",
            "/target",
            cwd=root,
        )
    )
    with built.open("rb") as stream:
        shutil.copyfileobj(stream, sys.stdout.buffer)


def linux_release(runtime, sidecar, root, revision, destination):
    image_id = output(
        runtime, "container", "inspect", "--format", "{{.Image}}", sidecar
    )
    platform = output(
        runtime, "image", "inspect", "--format", "{{.Os}}/{{.Architecture}}", image_id
    )
    channel = re.search(
        r'^channel = "([0-9]+\.[0-9]+\.[0-9]+)"$',
        (root / "rust-toolchain.toml").read_text(),
        re.MULTILINE,
    )
    if not channel or not platform.startswith("linux/"):
        raise ValueError(
            f"expected pinned Rust toolchain and Linux sidecar, got {platform}"
        )
    version = channel[1]
    image = f"docker.io/library/rust:{version.rsplit('.', 1)[0]}-bookworm"
    cache = (
        "bzr-compare-"
        + hashlib.sha256(
            os.fsencode(root) + b"\0" + f"{image}/{version}/{platform}".encode()
        ).hexdigest()[:24]
    )
    mount_paths = {root}
    for directory in ("--git-dir", "--git-common-dir"):
        path = Path(
            output("git", "rev-parse", "--path-format=absolute", directory, cwd=root)
        )
        if path != root and root not in path.parents:
            mount_paths.add(path)
    args = [runtime, "run", "--rm", "--platform", platform, "--workdir", str(root)]
    for path in sorted(mount_paths):
        args.extend(["--volume", f"{path}:{path}:ro"])
    args.extend(
        [
            "--volume",
            f"{cache}-target:/target",
            "--volume",
            f"{cache}-registry:/usr/local/cargo/registry",
            "--env",
            f"RUSTUP_TOOLCHAIN={version}",
            image,
            "python3",
            "tests/functional/pybz/comparison_artifacts.py",
            "linux-build",
            revision,
        ]
    )
    print(f"Building bzr for {platform} with {image} (cache {cache})", file=sys.stderr)
    with destination.open("wb") as stream:
        subprocess.run(args, stdout=stream, check=True)


def version_of(binary):
    version = output(binary, "--version")
    if not re.fullmatch(r"bzr [^\s]+ \([^()\s]+\)", version):
        raise ValueError(f"{binary} did not report a bzr build version")
    return version


def prepare(runtime, sidecar, stage, exchange, selected):
    root = Path(__file__).resolve().parents[3]
    host = stage / "host-bzr"
    linux = stage / "sidecar-bzr"
    ready = stage / "ready"
    if ready.exists():
        expected = version_of(host)
        if sidecar_probe(runtime, sidecar, linux, exchange) != ["version", expected]:
            raise ValueError(f"staged bzr failed the version check inside {sidecar}")
        return
    candidate = stage / "selected-bzr"
    copy_executable(selected, candidate)
    expected = version_of(candidate)
    kind, result = sidecar_probe(runtime, sidecar, candidate, exchange)
    if kind == "incompatible":
        revision = output("git", "rev-parse", "--verify", "HEAD", cwd=root)
        before = input_digest(root)
        explicit = bool(os.environ.get("BZR_COMPARE_BIN"))
        if explicit:
            with tempfile.TemporaryDirectory(prefix="native-", dir=stage) as target:
                reference = native_release(root, target)
                if not filecmp.cmp(reference, candidate, shallow=False):
                    raise ValueError(
                        f"{selected} cannot run in {sidecar} and cannot be verified as this "
                        "checkout's native release; unset BZR_COMPARE_BIN or use a compatible host"
                    )
            candidate.rename(host)
        else:
            # A fresh inode preserves macOS executable-signature validity.
            copy_executable(native_release(root), host)
        expected = version_of(host)
        short = output("git", "rev-parse", "--short=8", "HEAD", cwd=root)
        if not expected.endswith(f" ({short})"):
            raise ValueError(
                f"{host} does not identify checkout {short}; rebuild the native release"
            )
        linux_release(runtime, sidecar, root, revision, linux)
        if before != input_digest(root) or revision != output(
            "git", "rev-parse", "HEAD", cwd=root
        ):
            raise ValueError(
                "checkout changed during comparison build; retry with stable sources"
            )
        kind, result = sidecar_probe(runtime, sidecar, linux, exchange)
    else:
        candidate.rename(host)
        shutil.copyfile(host, linux)
    if (kind, result) != ("version", expected):
        raise ValueError(
            f"{sidecar} executable reported {result!r}; expected {expected!r}"
        )
    ready.touch()


if __name__ == "__main__":
    try:
        if sys.argv[1:] == ["probe"]:
            print(json.dumps(local_probe(Path("/work/compare/bzr"))))
        elif len(sys.argv) == 3 and sys.argv[1] == "linux-build":
            emit_linux_release(sys.argv[2])
        else:
            runtime, sidecar, stage, exchange, selected = sys.argv[1:]
            prepare(runtime, sidecar, Path(stage), Path(exchange), Path(selected))
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(f"Comparison executable preflight failed: {error}")
