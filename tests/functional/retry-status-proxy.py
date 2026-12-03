"""Forward to real Bugzilla, then inject 429 after successful target requests."""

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
attempts: "list[int]" = []
MAX_BODY_BYTES = 1024 * 1024


class Handler(http.server.BaseHTTPRequestHandler):
    def forward(self) -> None:
        """Record successful upstream execution before returning an injected error."""
        try:
            length = int(self.headers.get("Content-Length", "0"))
        except ValueError:
            self.send_error(400, "invalid fixture request length")
            return
        if length < 0:
            self.send_error(400, "negative fixture request length")
            return
        if length > MAX_BODY_BYTES:
            self.send_error(413, "fixture request body exceeds limit")
            return
        body = self.rfile.read(length)
        headers = dict(self.headers)
        headers.pop("Host", None)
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
        if self.command == target_method and urlsplit(self.path).path == target_path:
            attempts.append(status)
            counts_file.write_text(json.dumps(attempts), encoding="utf-8")
            succeeded = 200 <= status < 300 and not json.loads(data).get("error", False)
            if succeeded and (self.command != "GET" or len(attempts) == 1):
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
