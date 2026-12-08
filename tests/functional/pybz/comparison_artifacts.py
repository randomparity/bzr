"""Prepare and verify the two executables used by one comparison invocation."""

import errno
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import tempfile

# The sidecar copy lives outside its writable /work mount (compare-lib.sh run_bzr_in_pybz).
SIDECAR_DIRECTORY = "/tmp/bzr-compare"
SIDECAR_BZR = f"{SIDECAR_DIRECTORY}/bzr"
SIDECAR_PUBLISH = (
    f"umask 077 && mkdir -p {SIDECAR_DIRECTORY} && cat > {SIDECAR_BZR}.new"
    f" && chmod 700 {SIDECAR_BZR}.new && mv -f {SIDECAR_BZR}.new {SIDECAR_BZR}"
)
BUILD_INPUTS = (
    "Makefile",
    "tests/functional/pybz/native-release.mk",
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    "build.rs",
    "src",
    "content",
    "schemas",
    "xtask",
)
# Project Cargo configuration counts only when the repository tracks it.
TRACKED_BUILD_INPUTS = (".cargo",)
SNAPSHOT_MOUNT = "/src"


def output(*args, cwd=None):
    value = subprocess.check_output(args, cwd=cwd).decode()
    return value[:-1] if value.endswith("\n") else value


def container(args, operation, remedy, **kwargs):
    """Run a container command; on failure name the operation and its remedy."""
    try:
        return subprocess.run(args, check=True, **kwargs)
    except subprocess.CalledProcessError as error:
        raise ValueError(
            f"{operation} failed with exit status {error.returncode}; {remedy}"
        ) from None


def checkout_root():
    return Path(__file__).resolve().parents[3]


def input_names(root):
    listed = subprocess.check_output(
        [
            "git",
            "ls-files",
            "-cz",
            "--others",
            "--exclude-standard",
            "--",
            *BUILD_INPUTS,
        ],
        cwd=root,
    ) + subprocess.check_output(
        ["git", "ls-files", "-cz", "--", *TRACKED_BUILD_INPUTS], cwd=root
    )
    return sorted(set(listed.split(b"\0")) - {b""})


def input_digest(root, names=None):
    digest = hashlib.sha256()
    for name in input_names(root) if names is None else names:
        path = root / os.fsdecode(name)
        digest.update(name + b"\0")
        if path.is_symlink():
            digest.update(b"link\0" + os.fsencode(os.readlink(path)) + b"\0")
        if path.is_file():
            digest.update(b"file\0" + hashlib.sha256(path.read_bytes()).digest())
        elif path.exists():
            digest.update(b"special\0")
        else:
            digest.update(b"missing\0")
    return digest.digest()


def require_private_directory(path):
    info = os.lstat(path)
    if (
        not stat.S_ISDIR(info.st_mode)
        or info.st_uid != os.getuid()
        or stat.S_IMODE(info.st_mode) & 0o077
    ):
        raise ValueError(
            f"{path} must be a directory owned by this user with mode 0700; "
            "rerun the comparison so it creates fresh private staging"
        )


def write_new(destination, stream, mode):
    flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW
    with os.fdopen(os.open(destination, flags, mode), "wb") as target:
        shutil.copyfileobj(stream, target)


def copy_executable(source, destination):
    with open(source, "rb") as stream:
        write_new(destination, stream, 0o700)


def copy_entry(source, destination, name):
    info = os.lstat(source)
    if stat.S_ISLNK(info.st_mode):
        os.symlink(os.readlink(source), destination)
    elif stat.S_ISREG(info.st_mode):
        with open(source, "rb") as stream:
            write_new(destination, stream, 0o700 if info.st_mode & 0o111 else 0o600)
    else:
        raise ValueError(f"build input is not a regular file or link: {name}")


def capture(root, revision, snapshot):
    """Copy the build inputs once; both builds compile only this copy."""
    names = input_names(root)
    before = input_digest(root, names)
    for name in names:
        source = root / os.fsdecode(name)
        if not os.path.lexists(source):
            continue
        destination = snapshot / os.fsdecode(name)
        destination.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
        copy_entry(source, destination, os.fsdecode(name))
    contained = snapshot.resolve()
    for name in names:
        copied = snapshot / os.fsdecode(name)
        if not copied.is_symlink():
            continue
        try:
            target = copied.resolve(strict=True)
        except (OSError, RuntimeError):
            raise ValueError(
                f"build input link does not name another build input: {os.fsdecode(name)}"
            ) from None
        if not target.is_relative_to(contained):
            raise ValueError(
                f"build input link leaves the snapshot: {os.fsdecode(name)}"
            )
    git = snapshot / ".git"
    for directory in (git, git / "objects", git / "refs"):
        directory.mkdir(mode=0o700)
    (git / "HEAD").write_text(revision + "\n")
    if not (
        before == input_digest(snapshot, names)
        and names == input_names(root)
        and before == input_digest(root)
        and revision == output("git", "rev-parse", "--verify", "HEAD", cwd=root)
    ):
        raise ValueError(
            "checkout changed while its build inputs were copied; retry with stable sources"
        )


def exit_reason(code):
    return f"exit status {code}" if code >= 0 else f"signal {-code}"


def selection_remedy(explicit, default):
    """Advice for an explicit BZR_COMPARE_BIN differs from advice for the checkout build."""
    return explicit if os.environ.get("BZR_COMPARE_BIN") else default


def local_probe(binary):
    if not binary.is_file():
        raise FileNotFoundError(binary)
    try:
        return ["version", output(binary, "--version")]
    except subprocess.CalledProcessError as error:
        return ["failed", exit_reason(error.returncode)]
    except OSError as error:
        if error.errno not in (errno.ENOEXEC, errno.ENOENT):
            raise
        return ["incompatible", str(error)]


def sidecar_probe(runtime, sidecar, binary):
    """Send bytes, not host paths: the sidecar's /work mount is writable."""
    remedy = f"check that {runtime} and the sidecar {sidecar} are running, then rerun"
    with open(binary, "rb") as stream:
        container(
            [runtime, "exec", "-i", sidecar, "sh", "-c", SIDECAR_PUBLISH],
            f"copying bzr into {sidecar}",
            remedy,
            stdin=stream,
        )
    with open(__file__, "rb") as script:
        probe = container(
            [runtime, "exec", "-i", sidecar, "python", "-", "probe"],
            f"probing bzr inside {sidecar}",
            remedy,
            stdin=script,
            stdout=subprocess.PIPE,
        )
    return json.loads(probe.stdout)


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


def native_make_settings():
    controls = {
        "MAKEFLAGS",
        "MFLAGS",
        "GNUMAKEFLAGS",
        "MAKEOVERRIDES",
        "MAKEFILES",
        "MAKELEVEL",
        "MAKE_RESTARTS",
        "MAKEFILE_LIST",
        "MAKECMDGOALS",
    }
    env = {
        name: value
        for name, value in os.environ.items()
        if name not in controls and not name.startswith("BZR_NATIVE_")
    }
    assignments = []
    for kind in ("ENV", "RECURSIVE", "SIMPLE"):
        for name in os.environ.get(f"BZR_NATIVE_{kind}", "").split():
            if name in controls or name.startswith("BZR_NATIVE_"):
                continue
            slot = f"BZR_NATIVE_SLOT_{name}"
            value = os.environ[slot]
            if kind == "ENV":
                env[name] = value
            elif kind == "RECURSIVE":
                assignments.append(f"{name}={value}")
            else:
                env[slot] = value
                assignments.append(f"{name}:=$(value {slot})")
    return env, assignments


def native_release(root, target, source):
    """Build the snapshot's bzr with the checkout's own Make and Cargo settings."""
    env, assignments = native_make_settings()
    with tempfile.TemporaryDirectory(prefix="bzr-native-report-") as report:
        command = [
            "make",
            "--no-print-directory",
            "-sf",
            "tests/functional/pybz/native-release.mk",
            "release",
            *assignments,
            f"BZR_NATIVE_TARGET={target}",
            f"BZR_NATIVE_MANIFEST={Path(source) / 'Cargo.toml'}",
            f"BZR_NATIVE_REPORT={report}",
        ]
        if subprocess.run(command, cwd=root, env=env).returncode:
            raise ValueError(
                "native release build failed; check the Cargo diagnostics above"
            )
        result = Path(report, "success")
        if not result.is_file():
            raise ValueError(
                "native build produced no successful Cargo report; check the release recipe"
            )
        artifact = cargo_artifact(result.read_text()).resolve(strict=True)
    if not artifact.is_relative_to(Path(target).resolve()):
        raise ValueError("native Cargo artifact is outside the requested target")
    if not artifact.is_file():
        raise ValueError("native Cargo artifact is not a regular file")
    return artifact


def emit_linux_release(revision):
    root = Path.cwd()
    subprocess.run(
        ["git", "config", "--global", "--add", "safe.directory", root], check=True
    )
    if revision != output("git", "rev-parse", "HEAD", cwd=root):
        raise ValueError("builder snapshot revision differs; rerun the comparison")
    target = ["--release", "--locked", "--target-dir", "/target"]
    # Recompile bzr from this snapshot whatever the cache's timestamps say.
    subprocess.run(
        ["cargo", "clean", *target, "-p", "bzr"],
        cwd=root,
        stdout=sys.stderr,
        check=True,
    )
    built = cargo_artifact(
        output(
            "cargo",
            "build",
            *target,
            "--bin",
            "bzr",
            "--message-format=json-render-diagnostics",
            "--features",
            "vendored-keyring",
            cwd=root,
        )
    )
    with built.open("rb") as stream:
        shutil.copyfileobj(stream, sys.stdout.buffer)


def builder_image(runtime, image, platform):
    """Resolve the builder tag to the immutable image ID that names its caches."""

    def inspect():
        result = subprocess.run(
            [
                runtime,
                "image",
                "inspect",
                "--format",
                "{{.Id}} {{.Os}}/{{.Architecture}}",
                image,
            ],
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
        )
        return result.stdout.split() if result.returncode == 0 else None

    found = inspect()
    if found is None or found[1:] != [platform]:
        container(
            [runtime, "pull", "--platform", platform, image],
            f"pulling builder image {image} for {platform}",
            "allow registry access or pull the image manually, then rerun",
            stdout=sys.stderr,
        )
        found = inspect()
    if found is None:
        raise ValueError(f"builder image {image} is unavailable for {platform}")
    return found[0]


def builder_command(runtime, root, source, platform, image_id, version, revision):
    cache = (
        "bzr-compare-"
        + hashlib.sha256(
            os.fsencode(root) + b"\0" + f"{image_id}/{version}/{platform}".encode()
        ).hexdigest()[:24]
    )
    print(
        f"Building bzr for {platform} with {image_id} (cache {cache})", file=sys.stderr
    )
    return [
        runtime,
        "run",
        "--rm",
        "-i",
        "--platform",
        platform,
        "--workdir",
        SNAPSHOT_MOUNT,
        "--volume",
        f"{source}:{SNAPSHOT_MOUNT}:ro,Z",
        "--volume",
        f"{cache}-target:/target",
        "--volume",
        f"{cache}-registry:/usr/local/cargo/registry",
        "--env",
        f"RUSTUP_TOOLCHAIN={version}",
        image_id,
        "python3",
        "-",
        "linux-build",
        revision,
    ]


def linux_release(runtime, sidecar, root, source, revision, destination):
    image_id = output(
        runtime, "container", "inspect", "--format", "{{.Image}}", sidecar
    )
    platform = output(
        runtime, "image", "inspect", "--format", "{{.Os}}/{{.Architecture}}", image_id
    )
    channel = re.search(
        r'^channel = "([0-9]+\.[0-9]+\.[0-9]+)"$',
        (source / "rust-toolchain.toml").read_text(),
        re.MULTILINE,
    )
    if not channel or not platform.startswith("linux/"):
        raise ValueError(
            f"expected pinned Rust toolchain and Linux sidecar, got {platform}"
        )
    version = channel[1]
    builder = builder_image(
        runtime,
        f"docker.io/library/rust:{version.rsplit('.', 1)[0]}-bookworm",
        platform,
    )
    command = builder_command(
        runtime, root, source, platform, builder, version, revision
    )
    with open(__file__, "rb") as script:
        built = container(
            command,
            f"building bzr for {platform}",
            "fix the Cargo or builder diagnostics above, then rerun",
            stdin=script,
            stdout=subprocess.PIPE,
        ).stdout
    with tempfile.TemporaryFile() as stream:
        stream.write(built)
        stream.seek(0)
        write_new(destination, stream, 0o700)


def version_of(binary):
    version = output(binary, "--version")
    if not re.fullmatch(r"bzr [^\s]+ \([^()\s]+\)", version):
        raise ValueError(f"{binary} did not report a bzr build version")
    return version


def rebuild(runtime, sidecar, stage):
    """Build both executables from one snapshot and stage them privately."""
    root = checkout_root()
    host = stage / "host-bzr"
    revision = output("git", "rev-parse", "--verify", "HEAD", cwd=root)
    with tempfile.TemporaryDirectory(prefix="source-", dir=stage) as snapshot:
        source = Path(snapshot)
        capture(root, revision, source)
        native = native_release(root, root / "target" / "bzr-compare-native", source)
        # A fresh inode preserves macOS executable-signature validity.
        copy_executable(native, host)
        expected = checked_version(
            host, "the native build of this checkout", "fix its error above and rerun"
        )
        if not expected.endswith(f" ({revision[:8]})"):
            raise ValueError(
                f"the native build of this checkout reports {expected!r}, not revision "
                f"{revision[:8]}; check the Cargo configuration for a stale target, then rerun"
            )
        linux_release(runtime, sidecar, root, source, revision, stage / "sidecar-bzr")
    return expected


def checked_version(binary, subject, remedy):
    """Report a host failure against the operator's subject, not the staged copy."""
    try:
        return version_of(binary)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        if isinstance(error, OSError):
            reason = error.strerror
        elif isinstance(error, subprocess.CalledProcessError):
            reason = exit_reason(error.returncode)
        else:
            reason = "no bzr version string"
        raise ValueError(
            f"{subject} did not report a bzr version on this host ({reason}); {remedy}"
        ) from None


def selected_version(selected, candidate):
    remedy = selection_remedy(
        "select a bzr executable built for this host, or unset BZR_COMPARE_BIN to use "
        "the checkout build",
        "fix the checkout build's error above and rerun make release",
    )
    return checked_version(candidate, selected, remedy)


def prepare(runtime, sidecar, stage, selected):
    require_private_directory(stage)
    host = stage / "host-bzr"
    linux = stage / "sidecar-bzr"
    ready = stage / "ready"
    if ready.exists():
        # Executables accepted by an earlier version in this run must still pass.
        recheck = (
            f"check that {sidecar} runs the same python-bugzilla image, then rerun"
        )
        expected = checked_version(
            host,
            "the host executable accepted earlier",
            "rerun the comparison so it prepares the executables again",
        )
        result = sidecar_probe(runtime, sidecar, linux)
        if result != ["version", expected]:
            raise ValueError(
                f"the executable accepted earlier reported {result[1]!r} inside {sidecar}, "
                f"expected {expected!r}; {recheck}"
            )
        return
    candidate = stage / "selected-bzr"
    copy_executable(selected, candidate)
    expected = selected_version(selected, candidate)
    kind, result = sidecar_probe(runtime, sidecar, candidate)
    if kind == "failed":
        remedy = selection_remedy(
            "select one built against the sidecar's C library",
            "select a compatible executable with BZR_COMPARE_BIN",
        )
        raise ValueError(
            f"{selected} failed with {result} inside {sidecar}; see its error above. The "
            f"sidecar can load it but not run it; {remedy}"
        )
    if kind == "incompatible" and os.environ.get("BZR_COMPARE_BIN"):
        raise ValueError(
            f"{selected} cannot run in {sidecar} ({result}); unset BZR_COMPARE_BIN to build "
            "this checkout for both locations, or run the selected release on a compatible "
            "Linux host"
        )
    if kind == "incompatible":
        expected = rebuild(runtime, sidecar, stage)
        kind, result = sidecar_probe(runtime, sidecar, linux)
        subject = "the Linux build of this checkout"
        remedy = "fix the builder diagnostics above, then rerun"
    else:
        candidate.rename(host)
        copy_executable(host, linux)
        subject = selected
        remedy = "select an executable that reports the same version in both locations"
    if (kind, result) != ("version", expected):
        raise ValueError(
            f"{subject} reported {result!r} inside {sidecar}, expected {expected!r}; {remedy}"
        )
    ready.touch(mode=0o600, exist_ok=False)


if __name__ == "__main__":
    try:
        if sys.argv[1:] == ["probe"]:
            print(json.dumps(local_probe(Path(SIDECAR_BZR))))
        elif len(sys.argv) == 3 and sys.argv[1] == "linux-build":
            emit_linux_release(sys.argv[2])
        else:
            runtime, sidecar, stage, selected = sys.argv[1:]
            prepare(runtime, sidecar, Path(stage), Path(selected))
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(f"Comparison executable preflight failed: {error}")
