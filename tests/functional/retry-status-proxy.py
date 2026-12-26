"""Forward to real Bugzilla, then inject 429 after successful target requests.

Usage: retry-status-proxy.py UPSTREAM METHOD PATH PORT_FILE COUNTS_FILE
       [XMLRPC_METHOD read|write | status CODE]

With XMLRPC_METHOD, only POSTs whose body names that XML-RPC method count as
targets; `read` injects on the first attempt only, like a GET, so a retry can
succeed, and `write` injects on every applied attempt.

With `status CODE`, each target request gets that HTTP status and is not forwarded.
"""

import http.client
import http.server
import json
import signal
import sys
from pathlib import Path
from urllib.parse import urlsplit

upstream = urlsplit(sys.argv[1])
if upstream.hostname is None:
    raise ValueError(f"proxy upstream {sys.argv[1]!r} needs an HTTP hostname")
upstream_host = upstream.hostname
target_method, target_path = sys.argv[2:4]
port_file, counts_file = map(Path, sys.argv[4:6])
xmlrpc_method, xmlrpc_class = (sys.argv[6:8] + [None, None])[:2]
fixed_status = None
if xmlrpc_method == "status":
    fixed_status, xmlrpc_method, xmlrpc_class = int(xmlrpc_class or ""), None, None
if xmlrpc_method is not None and xmlrpc_class not in ("read", "write"):
    raise ValueError(f"XML-RPC replay class {xmlrpc_class!r} must be read or write")
attempts: "list[int]" = []
MAX_BODY_BYTES = 1024 * 1024


def is_target(command: str, path: str, body: bytes) -> bool:
    if command != target_method or urlsplit(path).path != target_path:
        return False
    if xmlrpc_method is None:
        return True
    return f"<methodName>{xmlrpc_method}</methodName>".encode() in body


def upstream_succeeded(status: int, data: bytes) -> bool:
    if not 200 <= status < 300:
        return False
    if xmlrpc_method is not None:
        return b"<fault>" not in data
    return not json.loads(data).get("error", False)


class Handler(http.server.BaseHTTPRequestHandler):
    def validated_body(self):
        """Read only a single, bounded fixed-length fixture body."""
        lengths = self.headers.get_all("Content-Length", [])
        if "Transfer-Encoding" in self.headers or len(lengths) > 1:
            self.send_error(400, "unsupported fixture request framing")
            return None
        value = lengths[0].strip(" \t") if lengths else "0"
        if not value.isascii() or not value.isdecimal():
            self.send_error(400, "invalid fixture request length")
            return None
        try:
            length = int(value)
        except ValueError:
            self.send_error(400, "invalid fixture request length")
            return None
        if length > MAX_BODY_BYTES:
            self.send_error(413, "fixture request body exceeds limit")
            return None
        body = self.rfile.read(length)
        if len(body) != length:
            self.send_error(400, "incomplete fixture request body")
            return None
        return body

    def forward(self) -> None:
        """Record successful upstream execution before returning an injected error."""
        body = self.validated_body()
        if body is None:
            return
        if fixed_status is not None and is_target(self.command, self.path, body):
            attempts.append(fixed_status)
            counts_file.write_text(json.dumps(attempts), encoding="utf-8")
            self.send_response(fixed_status)
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        headers = {
            name: value
            for name, value in self.headers.items()
            if name.lower() not in ("host", "content-length")
        }
        headers["Content-Length"] = str(len(body))
        connection = http.client.HTTPConnection(
            upstream_host, upstream.port, timeout=15
        )
        try:
            connection.request(self.command, self.path, body, headers)
            response = connection.getresponse()
            data = response.read(MAX_BODY_BYTES + 1)
            if len(data) > MAX_BODY_BYTES:
                self.send_error(502, "fixture upstream body exceeds limit")
                return
            status = response.status
            content_type = response.getheader("Content-Type", "application/json")
        finally:
            connection.close()
        if is_target(self.command, self.path, body):
            attempts.append(status)
            counts_file.write_text(json.dumps(attempts), encoding="utf-8")
            replay_safe = self.command == "GET" or xmlrpc_class == "read"
            if upstream_succeeded(status, data) and (
                not replay_safe or len(attempts) == 1
            ):
                status, data, content_type = (
                    429,
                    b"post-application rate limit",
                    "text/plain",
                )
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Retry-After", "0")
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(data)

    do_HEAD = forward
    do_GET = forward
    do_POST = forward
    do_PUT = forward

    def log_message(self, format: str, *args: object) -> None:
        pass


signal.alarm(60)
with http.server.HTTPServer(("127.0.0.1", 0), Handler) as server:
    port_file.write_text(str(server.server_port), encoding="utf-8")
    server.serve_forever()
