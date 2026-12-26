"""In-memory request validation and normal retry-fixture behavior."""

import io
import json
import runpy
import tempfile
import unittest
from email.message import Message
from pathlib import Path
from unittest.mock import Mock, patch


class RetryProxyTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.counts = Path(directory.name) / "counts"
        self.proxy = self.load()
        self.connection = Mock()
        response = self.connection.getresponse.return_value
        response.status = 200
        response.read.return_value = b'{"bugs": []}'
        response.getheader.return_value = "application/json"
        factory = patch("http.client.HTTPConnection", return_value=self.connection)
        self.factory = factory.start()
        self.addCleanup(factory.stop)

    def load(self, *mode):
        argv = [
            "proxy",
            "http://example.test",
            "GET",
            "/rest/bug",
            str(self.counts.with_name("port")),
            str(self.counts),
            *mode,
        ]
        with (
            patch("sys.argv", argv),
            patch("signal.alarm"),
            patch("http.server.HTTPServer"),
        ):
            return runpy.run_path(
                str(Path(__file__).with_name("retry-status-proxy.py"))
            )

    def handler(self, headers=(), body=b"", command="POST", proxy=None):
        handler_class = (proxy or self.proxy)["Handler"]
        handler = handler_class.__new__(handler_class)
        handler.headers = Message()
        for name, value in headers:
            handler.headers[name] = value
        handler.rfile = Mock(wraps=io.BytesIO(body))
        handler.wfile = io.BytesIO()
        handler.command = command
        handler.path = "/rest/bug"
        handler.send_error = Mock()
        handler.send_response = Mock()
        handler.send_header = Mock()
        handler.end_headers = Mock()
        return handler

    def test_rejects_unsupported_and_ambiguous_framing(self):
        cases = [
            [("Transfer-Encoding", "chunked")],
            [("transfer-encoding", "identity"), ("Content-Length", "0")],
            [("Content-Length", "0"), ("content-length", "0")],
            [("Content-Length", "1"), ("Content-Length", "2")],
        ]
        for headers in cases:
            with self.subTest(headers=headers):
                handler = self.handler(headers)
                handler.forward()
                handler.send_error.assert_called_once()
                self.assertEqual(handler.send_error.call_args.args[0], 400)
                self.factory.assert_not_called()
                handler.rfile.read.assert_not_called()

    def test_rejects_invalid_lengths_before_reading(self):
        for value in ("", "-1", "+1", "1, 1", "1_0", "1.0", "abc", "١", "²"):
            with self.subTest(value=value):
                handler = self.handler([("Content-Length", value)])
                handler.forward()
                self.assertEqual(handler.send_error.call_args.args[0], 400)
                self.factory.assert_not_called()
                handler.rfile.read.assert_not_called()

    def test_rejects_oversized_lengths_before_reading(self):
        for value, statuses in (
            (str(self.proxy["MAX_BODY_BYTES"] + 1), (413,)),
            ("9" * 5000, (400, 413)),
        ):
            with self.subTest(value_length=len(value)):
                handler = self.handler([("Content-Length", value)])
                handler.forward()
                self.assertIn(handler.send_error.call_args.args[0], statuses)
                self.factory.assert_not_called()
                handler.rfile.read.assert_not_called()

    def test_rejects_incomplete_body_before_forwarding(self):
        handler = self.handler([("Content-Length", "4")], b"abc")
        handler.forward()
        self.assertEqual(handler.send_error.call_args.args[0], 400)
        self.factory.assert_not_called()

    def test_forwards_validated_length_and_preserves_other_headers(self):
        handler = self.handler(
            [
                ("content-length", " 0003\t"),
                ("hOsT", "fixture.test"),
                ("Content-Type", "application/json"),
            ],
            b"abc",
        )
        handler.forward()
        self.connection.request.assert_called_once_with(
            "POST",
            "/rest/bug",
            b"abc",
            {"Content-Type": "application/json", "Content-Length": "3"},
        )
        handler.send_error.assert_not_called()
        self.connection.close.assert_called_once()

    def test_accepts_empty_and_maximum_bodies(self):
        maximum = self.proxy["MAX_BODY_BYTES"]
        for headers, body in (
            ([], b""),
            ([("Content-Length", "0")], b""),
            ([("Content-Length", str(maximum))], b"x" * maximum),
        ):
            with self.subTest(length=len(body)):
                self.connection.reset_mock()
                handler = self.handler(headers, body)
                handler.forward()
                self.assertEqual(self.connection.request.call_args.args[2], body)
                self.assertEqual(
                    self.connection.request.call_args.args[3],
                    {"Content-Length": str(len(body))},
                )
                handler.send_error.assert_not_called()

    def test_normal_get_injects_once_then_succeeds(self):
        for expected in (429, 200):
            handler = self.handler(command="GET")
            handler.forward()
            handler.send_response.assert_called_once_with(expected)
        self.assertEqual(json.loads(self.counts.read_text()), [200, 200])

    def test_normal_xmlrpc_read_injects_once_then_succeeds(self):
        globals_ = self.proxy["Handler"].forward.__globals__
        globals_.update(
            target_method="POST", xmlrpc_method="Bug.get", xmlrpc_class="read"
        )
        self.connection.getresponse.return_value.read.return_value = (
            b"<methodResponse/>"
        )
        body = b"<methodName>Bug.get</methodName>"
        for expected in (429, 200):
            handler = self.handler([("Content-Length", str(len(body)))], body)
            handler.forward()
            handler.send_response.assert_called_once_with(expected)
        self.assertEqual(json.loads(self.counts.read_text()), [200, 200])

    def test_status_mode_answers_without_upstream(self):
        proxy = self.load("status", "503")
        for path, expected in (("/rest/bug?a=b", 503), ("/rest/version", 200)):
            handler = self.handler(command="GET", proxy=proxy)
            handler.path = path
            handler.forward()
            handler.send_response.assert_called_once_with(expected)
        self.assertEqual(self.connection.request.call_count, 1)
        self.assertEqual(json.loads(self.counts.read_text()), [503])


if __name__ == "__main__":
    unittest.main()
