#!/usr/bin/env python3
"""TLS-terminating reverse proxy for bzr functional tests.

Fronts the HTTP-only Bugzilla functional container with HTTPS so the ad-hoc
``--server-tls-*`` trust flags can be exercised against a real Bugzilla server.
Terminates TLS with the supplied cert/key and forwards each request verbatim to
the plaintext HTTP backend.

Usage:
    tls-proxy.py <listen_port> <backend_host> <backend_port> <certfile> <keyfile> [request_log]

When ``request_log`` is given, each forwarded request appends ``METHOD PATH`` to
it (query string dropped), so a phase can assert the request sequence a command
sent.

Stdlib only (ssl, http.server, http.client) so it runs anywhere python3 does,
with no third-party packages.
"""

import errno
import http.client
import http.server
import socket
import ssl
import sys
import threading
import time
import typing

# Hop-by-hop headers must not be forwarded across a proxy (RFC 7230 6.1).
# Content-Length is recomputed; Transfer-Encoding/Connection are connection-scoped.
_HOP_BY_HOP = frozenset(
    {
        "connection",
        "keep-alive",
        "proxy-authenticate",
        "proxy-authorization",
        "te",
        "trailers",
        "transfer-encoding",
        "upgrade",
        "host",
        "content-length",
    }
)

_LOG_LOCK = threading.Lock()


def _record_request(log_path, method, path):
    with _LOG_LOCK, open(log_path, "a", encoding="utf-8") as log:
        log.write(f"{method} {path}\n")


# Ruff aggregates the nested handler methods; each method is within complexity 8.
def _make_handler(backend_host, backend_port, request_log):  # noqa: C901
    class Handler(http.server.BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def _forward(self, method):
            if request_log is not None:
                # Drop the query string so a query-parameter API key never lands on disk.
                _record_request(request_log, method, self.path.partition("?")[0])
            server = typing.cast(http.server.HTTPServer, self.server)
            request_path, query_separator, query = self.path.partition("?")
            redirects = {
                "/redirect-same": f"https://127.0.0.1:{server.server_port}",
                "/redirect-scheme": f"http://127.0.0.1:{server.server_port}",
                "/redirect-port": f"https://127.0.0.1:{backend_port}",
            }
            for prefix, target in redirects.items():
                if request_path == prefix or request_path.startswith(prefix + "/"):
                    if prefix != "/redirect-same":
                        separator = "&" if query else ""
                        query += separator + "redirect-probe=harmless(value)"
                    query_suffix = f"?{query}" if query or query_separator else ""
                    path_suffix = request_path[len(prefix) :] or "/"
                    location = target + path_suffix + query_suffix
                    self.send_response(302)
                    self.send_header("Connection", "close")
                    self.send_header("Location", location)
                    self.send_header("Content-Length", "0")
                    self.end_headers()
                    return
            length = int(self.headers.get("Content-Length", 0) or 0)
            body = self.rfile.read(length) if length else None
            headers = {
                k: v for k, v in self.headers.items() if k.lower() not in _HOP_BY_HOP
            }
            conn = http.client.HTTPConnection(backend_host, backend_port, timeout=30)
            try:
                conn.request(method, self.path, body=body, headers=headers)
                resp = conn.getresponse()
                data = resp.read()
            finally:
                conn.close()
            self.send_response(resp.status)
            for key, value in resp.getheaders():
                if key.lower() in _HOP_BY_HOP:
                    continue
                self.send_header(key, value)
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            if method != "HEAD":
                self.wfile.write(data)

        def do_GET(self):
            self._forward("GET")

        def do_HEAD(self):
            self._forward("HEAD")

        def do_POST(self):
            self._forward("POST")

        def do_PUT(self):
            self._forward("PUT")

        def log_message(self, format: str, *args: object) -> None:
            pass

    return Handler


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
                while True:
                    remaining = deadline - time.monotonic()
                    if remaining <= 0:
                        break
                    request.settimeout(remaining)
                    try:
                        if not socket.socket.recv(request, 65536):
                            break
                    except (ConnectionError, socket.timeout):
                        break
        finally:
            super().shutdown_request(request)


def main():
    if len(sys.argv) not in (6, 7):
        sys.stderr.write(
            "usage: tls-proxy.py <listen_port> <backend_host> "
            "<backend_port> <certfile> <keyfile> [request_log]\n"
        )
        return 2
    listen_port = int(sys.argv[1])
    backend_host = sys.argv[2]
    backend_port = int(sys.argv[3])
    certfile, keyfile = sys.argv[4], sys.argv[5]
    request_log = sys.argv[6] if len(sys.argv) == 7 else None

    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.load_cert_chain(certfile, keyfile)

    httpd = ProxyServer(
        ("127.0.0.1", listen_port), _make_handler(backend_host, backend_port, request_log)
    )
    httpd.socket = ctx.wrap_socket(httpd.socket, server_side=True)
    print(f"BZR_PROXY_READY {httpd.server_port}", flush=True)
    try:
        httpd.serve_forever()
    except KeyboardInterrupt:
        pass
    return 0


if __name__ == "__main__":
    sys.exit(main())
