#!/usr/bin/env python3
"""Run the selected bzr with the fixture login's own temporary home."""

import hashlib
import os
import sys
from pathlib import Path

binary = os.environ["TRIAGE_BINARY"]
env = {"PATH": os.environ["PATH"], "HOME": os.environ["HOME"]}
if "TMPDIR" in os.environ:
    env["TMPDIR"] = os.environ["TMPDIR"]
if sys.argv[1:] != ["--version"]:
    email = sys.argv[sys.argv.index("--server-email") + 1]
    home = Path(env["HOME"]) / hashlib.sha256(email.encode()).hexdigest()
    home.mkdir(mode=0o700, exist_ok=True)
    env["HOME"] = str(home)
    env["BZR_LIVE_API_KEY"] = os.environ["BZR_LIVE_API_KEY"]
os.execve(binary, [binary, *sys.argv[1:]], env)
