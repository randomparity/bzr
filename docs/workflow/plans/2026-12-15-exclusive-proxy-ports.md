# Exclusive proxy ports for #1245

Goal — prevent an explicit listener from sharing a port with a competing bind.
Both standalone Python scripts set their own socket policy. Red Hat drain mode
inherits its script's policy. The Bash comparison fixture runs the actual scripts.

Expected implementation size: 115–155 changed lines (M) — two server classes and socket fixtures for collisions and restart

## Global Constraints

Keep the Python standard library, standalone sidecar staging, and Bash harness.
Preserve loopback, port zero, explicit overrides and readiness under ADR 0137.

## File map

- `tests/functional/tls-proxy.py` and `tests/functional/redhat-shape-proxy.py`
  retain ownership of startup, replacing permissive server selection (C1).
- `tests/functional/pybz/container-tests.sh` extends the isolated reuse fixture
  for collisions and keeps its positive controls (C2, C3). No caller migration.

## Task 1 — enforce and prove exclusive explicit binding

### Interfaces

No predecessor or downstream task. Preserve the existing script arguments,
`BZR_PROXY_READY <port>` on stdout and the address conflict text recognized by
`compare-lib.sh`. The fixture runs inside the existing Linux network namespace.

### Verification

Mode: focused-test — C1 and C2, explicit port conflict for TLS, plain and drain.
Run `bash tests/functional/pybz/container-tests.sh` with Docker or Podman.
Expect the old scripts to time out after accepting a conflicting bind or fail
the diagnostic check. The fixed commands must exit with the port diagnostic
and no stdout.

Mode: focused-test — C3, rapid restart with real traffic and bounded cleanup.
The same command must exercise TLS redirects and drain requests on pinned ports.
With exclusive binding alone, expect a busy port after the server closes first.
With bounded teardown, expect both restarts and EOF for a client waiting for the
server to close. The existing rollback case also exercises plain Red Hat success.

### Steps

1. In `run_controlled_proxy_reuse`, immediately after the first
   `redhat_shape_start 1`, reuse the live TLS fixture's certificate and key.

```bash
    python3 - "$SCRIPT_DIR" "$TLS_FIXTURE_DIR" <<'PYBUSY'
import socket
import subprocess
import sys
from pathlib import Path

scripts, tls = map(Path, sys.argv[1:])
commands = [
    ("tls-proxy.py", "127.0.0.1", "1", tls / "server.crt", tls / "server.key"),
    ("redhat-shape-proxy.py", "1"),
    ("redhat-shape-proxy.py", "1", "--drain-auth"),
]

# Linux can admit a second reuse-enabled bind before the first listen().
for listening in (False, True):
    with socket.socket() as owner:
        owner.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        if listening:
            owner.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEPORT, 1)
        owner.bind(("127.0.0.1", 0))
        if listening:
            owner.listen()
        port = str(owner.getsockname()[1])
        for script, *args in commands:
            result = subprocess.run(
                [sys.executable, scripts / script, port, *args],
                capture_output=True, text=True, timeout=5,
            )
            expected = f"port {port}: Address already in use"
            if not result.returncode or result.stdout or expected not in result.stderr:
                raise SystemExit(f"{script} {args[-1]}: expected {expected} ({listening=})")
PYBUSY
```

   Replace the final explicit start-through-cleanup block in the same function.

```bash
    local attempt
    for attempt in restart slow; do
        BZR_FUNC_TLS_PORT=$tls_port tls_fixture_start 1
        BZR_FUNC_REDHAT_PORT=$redhat_port redhat_shape_start 1 --drain-auth
        [[ $TLS_PORT == "$tls_port" && $REDHAT_SHAPE_PORT == "$redhat_port" &&
            $REDHAT_SHAPE_LOG != "$previous_log" && -f $previous_log ]] || return 1
        python3 - "$tls_port" "$redhat_port" "$TLS_CA_CERT" "$attempt" <<'PYCLOSE'
import socket
import ssl
import sys

tls, redhat, ca, attempt = sys.argv[1:]
context = ssl.create_default_context(cafile=ca)
for port, path, status in (
    (tls, "/redirect-same/rest/version", b"302"),
    (redhat, "/_bzr_drain", b"204"),
):
    with socket.create_connection(("127.0.0.1", int(port)), timeout=5) as client:
        if port == tls:
            client = context.wrap_socket(client, server_hostname="localhost")
        with client, client.makefile("rb") as response:
            client.sendall(f"GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n".encode())
            if response.readline().split()[1:2] != [status]:
                raise SystemExit(f"unexpected response for {path}")
            while (line := response.readline()) != b"\r\n":
                if not line:
                    raise SystemExit(f"truncated headers for {path}")
            if attempt == "slow" and response.read(1):
                raise SystemExit(f"unexpected body for {path}")
PYCLOSE
        redhat_shape_stop
        _tls_cleanup
    done
```

2. Run the focused command and confirm the expected failure. The socket context
   closes the owner and the subprocess timeout kills and reaps a stuck child.
   The existing EXIT trap cleans up the original fixtures.
3. Add `import errno` to each script. TLS also needs `import socket` and
   `import time`, already present in Red Hat. In TLS before `main`, and in Red Hat before
   `DrainServer`, insert the same standalone class.

```python
class ProxyServer(http.server.ThreadingHTTPServer):
    def __init__(self, address, handler):
        if address[1]:
            self.allow_reuse_address = False
            self.allow_reuse_port = False
        try:
            super().__init__(address, handler)
        except OSError as error:
            if not address[1] or error.errno != errno.EADDRINUSE:
                raise
            sys.exit(f"port {address[1]}: Address already in use. Choose another port.")

    def shutdown_request(self, request):
        # Let the client close first so TIME_WAIT does not block the next pinned fixture.
        # Discard trailing transport bytes without interpreting another request.
        try:
            if not self.allow_reuse_address:
                deadline = time.monotonic() + 1
                while (remaining := deadline - time.monotonic()) > 0:
                    request.settimeout(remaining)
                    try:
                        if not socket.socket.recv(request, 65536):
                            break
                    except (ConnectionError, socket.timeout):
                        break
        finally:
            super().shutdown_request(request)
```

4. In TLS replace the constructor call with

```python
    httpd = ProxyServer(
        ("127.0.0.1", listen_port), _make_handler(backend_host, backend_port, request_log)
    )
```

   In Red Hat change the class declaration and the selection in `main`, respectively.

```python
class DrainServer(ProxyServer):
```

```python
    server_type = DrainServer if options else ProxyServer
```

5. Verify C3 fails without the new shutdown method, then restore it.
   Re-run the focused command and `python3 tests/functional/redhat-shape-proxy.py --self-test`.
   Both must exit zero. Run `make lint` and `make test` and require zero failures
   before committing the three files together. Run `make functional-test`
   for live Bugzilla coverage and require zero failures before delivery.
