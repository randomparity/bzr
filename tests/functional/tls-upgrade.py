#!/usr/bin/env python3
"""Loopback HTTP fixture that redirects to HTTPS on the same port."""

import http.server
import typing


class UpgradeHandler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        server = typing.cast(http.server.HTTPServer, self.server)
        location = (
            f"https://127.0.0.1:{server.server_port}/private"
            "?Bugzilla_api_key=synthetic-redirect-secret#private-fragment"
        )
        self.send_response(302)
        self.send_header("Location", location)
        self.send_header("Content-Length", "0")
        self.send_header("Connection", "close")
        self.end_headers()

    def log_message(self, format, *args):
        pass


if __name__ == "__main__":
    with http.server.HTTPServer(("127.0.0.1", 0), UpgradeHandler) as server:
        print(f"BZR_PROXY_READY {server.server_port}", flush=True)
        server.serve_forever()
