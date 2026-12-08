"""Exercise interactive credential helpers in an isolated controlling terminal."""

import errno
import os
import pty
import select
import signal
import subprocess
import sys
import termios
import time

binary, marker, mode = sys.argv[1:]
pid, fd = pty.fork()
if pid == 0:
    if mode == "foreign":
        with subprocess.Popen(["/bin/sleep", "6"], preexec_fn=os.setpgrp) as other:
            with subprocess.Popen(
                [binary, "--server", "dynamic", "whoami"], stdin=subprocess.PIPE
            ) as lookup:
                deadline = time.monotonic() + 3
                while os.tcgetpgrp(0) == os.getpgrp() and time.monotonic() < deadline:
                    time.sleep(0.01)
                assert os.tcgetpgrp(0) != os.getpgrp(), (
                    "helper did not acquire foreground"
                )
                signal.pthread_sigmask(signal.SIG_BLOCK, [signal.SIGTTOU])
                os.tcsetpgrp(0, other.pid)
                lookup.communicate(b"hello fixture\n", timeout=3)
                kept = os.tcgetpgrp(0) == other.pid
                os.tcsetpgrp(0, os.getpgrp())
            other.terminate()
        os._exit(0 if kept and lookup.returncode == 3 else 1)
    result = subprocess.run(
        [binary, "--server", "dynamic", "whoami"],
        timeout=35 if mode == "suspend" else 6,
    )
    restored = os.tcgetpgrp(0) == os.getpgrp()
    os._exit(0 if result.returncode == 3 and restored else 1)
transcript = b""
handed = mode in ("spawn-failure", "foreign")
answered = False
status = None
end = time.monotonic() + (40 if mode == "suspend" else 8)
while time.monotonic() < end:
    ready, _, _ = select.select([fd], [], [], 0.05)
    if ready:
        try:
            transcript += os.read(fd, 4096)
        except OSError as error:
            if error.errno != errno.EIO:  # Linux signals slave closure with EIO.
                raise
    if b"fixture ready" in transcript and not answered and mode != "foreign":
        with open(marker) as stream:
            helper = int(stream.read())
        handed = os.tcgetpgrp(fd) == helper
        if mode == "suspend":
            os.write(fd, termios.tcgetattr(fd)[6][termios.VSUSP])
            deadline = time.monotonic() + 3
            while time.monotonic() < deadline:
                state = subprocess.check_output(
                    ["ps", "-o", "stat=", "-p", str(helper)]
                )
                if state.strip().startswith(b"T"):
                    break
                time.sleep(0.02)
            else:
                raise AssertionError("Ctrl-Z did not suspend the foreground helper")
        else:
            os.write(fd, b"hello fixture\n")
        answered = True
    done, status = os.waitpid(pid, os.WNOHANG)
    if done:
        break
else:
    # This is our unreaped PTY harness, never an unowned numeric process.
    os.kill(pid, 9)
    os.waitpid(pid, 0)
    raise AssertionError("PTY fixture exceeded its deadline")
os.close(fd)
assert status == 0, transcript.decode(errors="replace")
assert handed, "helper did not own foreground: " + transcript.decode(errors="replace")
if mode in ("prompt", "foreign"):
    assert b"prompt read: hello fixture" in transcript
elif mode == "suspend":
    assert b"timed out" in transcript
else:
    assert b"start program" in transcript
