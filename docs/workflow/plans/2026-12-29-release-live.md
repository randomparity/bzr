# Verify the tagged archive before publication

Gate the tag workflow for #1520. A read-only Ubuntu job feeds the extracted
binary to the Python canonical runner. Release compares SHA-256 in its upload
step. Use GitHub Actions, Python's standard library and the Bash/awk guard.

Expected implementation size: 335–400 changed lines (M) — 95–110 helper, 120–140 offline cases, 90–110 workflow and guards, 30–40 guide

Includes streamed identity, alias rejection and disconnected-output controls.

## Global Constraints

Keep the seven release targets, stable release compiler, vendored Linux bottle
keyring, tag/version check, attestations, installer smoke, release-note checks,
functional matrix and ADR 0140 publisher policy. Use the existing Ubuntu, Docker,
Python, uv and pinned action setup. Keep the pinned fixture and private state
lifecycle of the canonical runner. No remote tag or publication in rehearsal.

## File map

Extend `.github/workflows/release.yml` and `tools/check-release-workflow-gates.sh`
with the job and dependency. Add `tests/live/packaged.py` for selection and
digest binding, leaving `tests/live/live_test.py` in charge of the replay.
Add `tests/live/test_packaged.py` and run it with the graph negatives in
`tools/check-release-workflow-gates-tests.sh`. Update `RELEASING.md`. No migration.

## Task 1. Bind the replay to the upload

### Interfaces

`python3 -B tests/live/packaged.py replay` reads the named tarball in
`artifacts/`, takes the tag and commit from Actions and emits `sha256` to
`GITHUB_OUTPUT`. The same script's `check` takes `TESTED_SHA256` from the
upstream output and checks the staged archive before release creation.

### Verification

- Mode: focused-test. `python3 -B tests/live/test_packaged.py` initially lacks
  the module. Expect OK for extraction, identity, missing or failed verification,
  bad outputs and rerun mismatch. Remove the final digest comparison to see red.
- Mode: focused-test. `bash tools/check-release-workflow-gates-tests.sh` must
  initially accept a broken chain and fail its negative. Expect OK for the
  graph, both tags and publisher ordering after wiring the gate.
- Mode: focused-test. The rehearsal in step 5 initially lacks the entry point.
  Expect all four boundaries, the canonical marker and matching digest.
- Mode: task-test-not-applicable. The operator recovery prose has no parser.
  Follow the nonpublishing instructions and review them against the graph.

### Steps

1. Write the offline module tests, then run the first focused command.

```python
import hashlib
import io
import os
import tarfile
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import MagicMock, patch

import packaged


class PackageTest(unittest.TestCase):
    def setUp(self):
        capture = redirect_stdout(io.StringIO())
        capture.__enter__()
        self.addCleanup(capture.__exit__, None, None, None)
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.output = self.root / "output"
        self.sha = "a" * 40
        env = patch.dict(os.environ, GITHUB_SHA=self.sha, GITHUB_OUTPUT=str(self.output))
        env.start()
        self.addCleanup(env.stop)
        self.data = b"\x7fELF\x02\x01" + bytes(12) + b"\x3e\0"
        self.data += b"/lib64/ld-linux-x86-64.so.2\0"
        self.archive = self.root / "bzr-v1.0.0-x86_64-unknown-linux-gnu.tar.gz"

    def pack(self, count=1, kind=tarfile.REGTYPE, alias=False):
        with tarfile.open(self.archive, "w:gz") as package:
            for _ in range(count):
                info = tarfile.TarInfo(self.archive.name[:-7] + "/bzr")
                info.size = len(self.data)
                info.mode = 0o755
                info.type = kind
                package.addfile(info, io.BytesIO(self.data))
            if alias:
                second = tarfile.TarInfo("./" + self.archive.name[:-7] + "/bzr")
                second.size = 5
                package.addfile(second, io.BytesIO(b"other"))

    def test_member(self):
        for count, kind in (
            (0, tarfile.REGTYPE),
            (2, tarfile.REGTYPE),
            (1, tarfile.SYMTYPE),
        ):
            self.pack(count, kind)
            with self.assertRaises(RuntimeError):
                packaged.extract(self.archive, self.root / "bzr")
        self.pack(alias=True)
        with self.assertRaises(RuntimeError):
            packaged.extract(self.archive, self.root / "bzr")
        self.data = b"wrong target"
        self.pack()
        with self.assertRaises(RuntimeError):
            packaged.extract(self.archive, self.root / "bzr")

    def test_input(self):
        for tag in ("v../1", "v1.0.0"):
            with (
                patch.dict(os.environ, GITHUB_REF_NAME=tag),
                self.assertRaises(RuntimeError),
            ):
                packaged.gate("replay", self.root)
        self.data = self.data[:20]
        self.pack()
        with self.assertRaises(RuntimeError):
            packaged.extract(self.archive, self.root / "bzr")

    def test_replay(self):
        def runner(command, *, env, **kwargs):
            self.assertEqual(command, ["make", "live-canonical"])
            binary = Path(env["BZR_LIVE_BZR"])
            self.assertTrue(binary.is_absolute() and os.access(binary, os.X_OK))
            self.assertEqual(binary.read_bytes(), self.data)
            process = MagicMock()
            process.__enter__.return_value = process
            process.wait.return_value = code
            process.stdout = io.StringIO(result)
            return process

        for tag in ("v1.0.0", "v1.0.0-rc1"):
            self.archive = self.root / f"bzr-{tag}-x86_64-unknown-linux-gnu.tar.gz"
            os.environ["GITHUB_REF_NAME"] = tag
            self.pack()
            with (
                patch("subprocess.Popen", side_effect=runner),
                patch("subprocess.check_output", return_value=self.sha),
            ):
                with (
                    patch.dict(os.environ, GITHUB_SHA="b" * 40),
                    self.assertRaises(RuntimeError),
                ):
                    packaged.gate("replay", self.root)
                sha = hashlib.sha256(self.data).hexdigest()
                good = f"bzr {tag[1:]} (aaaaaaaa) sha256={sha}\nlive-canonical passed\n"
                for code, result in (
                    (0, ""),
                    (0, good.replace("canonical", "test")),
                    (0, good.replace(sha, "b" * 64)),
                    (0, good.replace(tag[1:], "1.1.0")),
                    (1, good),
                    (-15, good),
                ):
                    with self.assertRaises(RuntimeError):
                        packaged.gate("replay", self.root)
                    self.assertFalse(self.output.exists())
                code, result = 0, good
                packaged.gate("replay", self.root)
            digest = self.output.read_text().strip().removeprefix("sha256=")
            self.output.unlink()
            for wrong in ("", "bad", "a" * 64):
                with (
                    patch.dict(os.environ, TESTED_SHA256=wrong),
                    self.assertRaises(RuntimeError),
                ):
                    packaged.gate("check", self.root)
            with patch.dict(os.environ, TESTED_SHA256=digest):
                packaged.gate("check", self.root)
                self.archive.write_bytes(b"replacement")
                with self.assertRaises(RuntimeError):
                    packaged.gate("check", self.root)


if __name__ == "__main__":
    unittest.main()
```

2. Replace the fake release job and add negatives before existing positives.

```yaml
  build:
    needs: preflight
    steps:
      - run: echo fake-build
  packaged-live:
    needs: build
    outputs:
      sha256: ${{ steps.replay.outputs.sha256 }}
    steps:
      - id: replay
        run: |
          python3 -B tests/live/packaged.py replay
  release:
    needs: packaged-live
    runs-on: ubuntu-latest
    steps:
      - name: Fake release
        env:
          TESTED_SHA256: ${{ needs.packaged-live.outputs.sha256 }}
        run: |
          set -euo pipefail
          python3 -B tests/live/packaged.py check
          gh release create fake
```

```bash
dir=$(new_fixture detached)
replace_line "$dir/release.yml" "    needs: packaged-live" "    needs: build"
expect_rejected "detached replay" "$dir" "release must wait for packaged-live"
dir=$(new_fixture detached-build)
replace_line "$dir/release.yml" "    needs: build" "    needs: preflight"
expect_rejected "missing build" "$dir" "packaged-live must wait for build"
dir=$(new_fixture allow-skip)
insert_after "$dir/release.yml" "  packaged-live:" "    if: false"
expect_rejected "conditional replay" "$dir" "unconditional"
dir=$(new_fixture ignored)
insert_after "$dir/release.yml" "  packaged-live:" "    continue-on-error: true"
expect_rejected "ignored replay" "$dir" "sets continue-on-error"
dir=$(new_fixture disconnected)
replace_line "$dir/release.yml" '          TESTED_SHA256: ${{ needs.packaged-live.outputs.sha256 }}' \
  "          TESTED_SHA256: missing"
expect_rejected "disconnected digest" "$dir" "missing replay digest binding"
dir=$(new_fixture late)
replace_line "$dir/release.yml" "          python3 -B tests/live/packaged.py check" \
  "          echo before"
insert_after "$dir/release.yml" "          gh release create fake" \
  "          python3 -B tests/live/packaged.py check"
expect_rejected "late digest check" "$dir" "check staged digest before upload"
python3 -B "$SCRIPT_DIR/../tests/live/test_packaged.py"
```

3. Add the helper. Run the module tests and mutation check the digest comparison.

```python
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
            matched = False
            last = ""
            for line in result.stdout:
                print(line, end="", flush=True)
                last = line.rstrip("\n")
                if last.startswith(f"bzr {tag[1:]} (") and last.endswith(f") sha256={checksum}"):
                    matched = True
            require(result.wait() == 0, "canonical replay failed")
            require(
                matched and last == "live-canonical passed",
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
```

4. Add the job before release. Replace release's `needs: build` with
   `needs: packaged-live`. In Create GitHub Release add the env value
   `TESTED_SHA256: ${{ needs.packaged-live.outputs.sha256 }}`. Start that
   step's script with `set -euo pipefail` and
   `python3 -B tests/live/packaged.py check` before the existing tag logic.
   Use `      - name: Fake release` as the test anchor instead of the
   old `      - run: echo fake-release`.

```yaml
  packaged-live:
    name: Replay packaged Linux candidate
    needs: build
    runs-on: ubuntu-24.04
    timeout-minutes: 180
    permissions:
      contents: read
    outputs:
      sha256: ${{ steps.replay.outputs.sha256 }}
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1  # v7.0.1
        with:
          persist-credentials: false
      - uses: actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333  # v8
        with:
          name: bzr-x86_64-unknown-linux-gnu
          path: artifacts
      - uses: astral-sh/setup-uv@36300bab3f61b84e19f32b6bd26b7897f3c7e951  # v10.4.2
        with:
          version: '0.14.0'
          checksum: 5ef099434875a9c9178db4c6d058b829f9b0619aaf9258ee38dec848acc216b9
          enable-cache: false
      - id: replay
        run: |
          set -euo pipefail
          python3 -B tests/live/packaged.py replay 2>&1 | tee -a "$GITHUB_STEP_SUMMARY"
```

   In the guard add `packaged-live` to both job lists and insert these awk
   rules before the existing needs parser and inside its END block respectively.

```awk
  job == "packaged-live" || job == "release" {
    if (/^ +(- )?if:/) print job " must be unconditional"
    if (/^ +(- run: )?python3 -B tests\/live\/packaged\.py replay( |$)/) replay[job]++
    if (job == "packaged-live" && $0 == "      sha256: ${{ steps.replay.outputs.sha256 }}") output++
    if ($0 == "          TESTED_SHA256: ${{ needs.packaged-live.outputs.sha256 }}") bound = step
    if (/^      - /) step++
    if (/^          python3 -B tests\/live\/packaged\.py check$/) {
      check[job]++
      checked_step = step
    }
    if (job == "release" && /^          gh release create /) {
      uploads++
      if (output != 1 || bound != step) print "missing replay digest binding"
      if (check[job] != 1 || checked_step != step)
        print "check staged digest before upload"
    }
  }
```

```awk
    if (needs["packaged-live"] != "build") print "packaged-live must wait for build"
    if (needs["release"] != "packaged-live") print "release must wait for packaged-live"
    if (replay["packaged-live"] != 1 || check["release"] != 1 || uploads != 1)
      print "missing packaged replay or release digest check"
```

   Run `make check-release-workflow` for green graph and policy controls,
   then `make check-actionlint check-zizmor` for clean workflow lint.

5. Update the tag sequence, automation, retry and final checklist in the guide.
   Document the read-only job, both digests, checkout and fixture revisions,
   the exact check commands below and the need to repeat replay for changed
   bytes. Missing evidence stops manual recovery too on tags with this gate.

   In a disposable Linux x86_64 GNU environment, with Docker Compose and uv
   available, rehearse on an isolated checkout with no publisher credentials.
   Use its actual version, build the binary and manpages before packaging,
   and run the gate without publishing. Run from the checkout root.

```bash
set -euo pipefail
GITHUB_SHA=$(git rev-parse HEAD)
GITHUB_REF_NAME="v$(awk -F'"' '/^version = / { print $2; exit }' Cargo.toml)"
GITHUB_OUTPUT=$(mktemp)
export GITHUB_OUTPUT GITHUB_SHA GITHUB_REF_NAME
export RUSTUP_TOOLCHAIN=stable
export CARGO_TARGET_DIR="$PWD/target"
target=x86_64-unknown-linux-gnu
stage="bzr-$GITHUB_REF_NAME-$target"
cargo run -p xtask --no-default-features --release --locked -- man --out man/man1
cargo build --release --locked --target "$target" --features vendored-keyring
mkdir -p "$stage/man/man1" artifacts
cp "target/$target/release/bzr" LICENSE README.md "$stage/"
cp man/man1/*.1 "$stage/man/man1/"
tar czf "artifacts/$stage.tar.gz" "$stage"
python3 -B tests/live/packaged.py replay
TESTED_SHA256=$(sed -n 's/^sha256=//p' "$GITHUB_OUTPUT") python3 -B tests/live/packaged.py check
```

   Check the four reports, successful cleanup, identity and matching archive.
   Change one byte in the disposable archive. Repeat the last command and
   expect rejection. Remove only rehearsal resources. Run `make lint && make test`
   and `make functional-test` for zero failures before delivery. Commit the
   gate and its checks together. Roll back with a revert before tagging.
