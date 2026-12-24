#!/usr/bin/env python3
"""Proxy observed Bugzilla response variants for functional conformance tests.

Add a rewrite to ``REWRITE_HOOKS`` as a ``(matcher, transformer)`` pair. A
matcher receives ``method, path, enabled_modes``; its transformer receives the
same request metadata and response bytes and returns ``(bytes, evidence)``.
Evidence is emitted after all matching hooks, preserving registry order.
"""

import contextlib
import errno
import http.client
import http.server
import io
import json
import os
import re
import selectors
import signal
import socket
import sys
import threading
import time
import unittest
import unittest.mock
import urllib.error
import urllib.parse
import urllib.request
from typing import Dict, cast

_HOP_BY_HOP = frozenset(
    {"connection", "keep-alive", "proxy-authenticate", "proxy-authorization",
     "te", "trailers", "transfer-encoding", "upgrade", "host", "content-length"}
)
_MAX_REQUEST_BODY = 1024 * 1024
RED_HAT_EXTENSION = "RedHat"


def is_termless_bug_search(path):
    """Return whether a REST bug search has no Bugzilla search criterion."""
    parsed = urllib.parse.urlsplit(path)
    if parsed.path != "/rest/bug":
        return False
    ignored = {
        "bugzilla_api_key", "include_fields", "exclude_fields", "limit", "offset", "order"
    }
    return not any(
        name.casefold() not in ignored and value
        for name, value in urllib.parse.parse_qsl(parsed.query, keep_blank_values=True)
    )


def _saved_search_fixture():
    """Return (name, ids, sharer) for the saved-search fixture, or None when unusable.

    A malformed value disables the fixture instead of being coerced: filtering to
    an empty set on a typo would turn a harness mistake into a plausible-looking
    result, which is the exact failure this fixture exists to make visible.
    """
    name = os.environ.get("BZR_FUNC_SAVED_SEARCH_NAME", "")
    raw_ids = os.environ.get("BZR_FUNC_SAVED_SEARCH_IDS", "")
    sharer = os.environ.get("BZR_FUNC_SAVED_SEARCH_SHARER", "")
    if not name or not raw_ids:
        return None
    fields = raw_ids.split(",")
    # `.isascii()` before `.isdigit()`: str.isdigit() is true for characters int()
    # rejects (superscripts, for one), so the bare form raises out of the handler
    # thread instead of disabling the fixture. Other Unicode digits int() *accepts*
    # would be taken as ids.
    if not all(field.isascii() and field.isdigit() and int(field) > 0 for field in fields):
        return None
    if sharer and not (sharer.isascii() and sharer.isdigit() and int(sharer) > 0):
        return None
    return name, {int(field) for field in fields}, sharer


def shape_saved_search_extensions(path, data):
    """Return JSON bytes advertising the Red Hat extension at /rest/extensions."""
    if urllib.parse.urlsplit(path).path != "/rest/extensions":
        return data, {}
    value = json.loads(data)
    extensions = value.get("extensions") if isinstance(value, dict) else None
    if not isinstance(extensions, dict) or RED_HAT_EXTENSION in extensions:
        return data, {}
    extensions[RED_HAT_EXTENSION] = {"version": "1.0"}
    return json.dumps(value, separators=(",", ":")).encode(), {"extensions": 1}


def shape_saved_search_response(path, data, fixture):
    """Return JSON bytes with `bugs` resolved as a Red Hat saved search would.

    Filtering only when the parameter is present is what makes a client that
    stops sending it fail.
    """
    parsed = urllib.parse.urlsplit(path)
    if parsed.path != "/rest/bug":
        return data, {}
    query = urllib.parse.parse_qs(parsed.query, keep_blank_values=True)
    requested = query.get("savedsearch")
    if not requested:
        return data, {}

    name, ids, sharer = fixture
    sharer_values = query.get("sharer_id") or []
    resolved = requested == [name] and (
        not sharer_values or (bool(sharer) and sharer_values == [sharer])
    )

    value = json.loads(data)
    bugs = value.get("bugs") if isinstance(value, dict) else None
    if not isinstance(bugs, list):
        return data, {}
    kept = [
        bug for bug in bugs
        if resolved and isinstance(bug, dict) and bug.get("id") in ids
    ]
    value["bugs"] = kept
    return json.dumps(value, separators=(",", ":")).encode(), {"bug-search": len(kept)}


def shape_bug_response(data):
    """Return JSON bytes with bug component/version values represented as arrays."""
    value = json.loads(data)
    bugs = value.get("bugs") if isinstance(value, dict) else None
    if isinstance(bugs, list):
        for bug in bugs:
            if not isinstance(bug, dict):
                continue
            for field in ("component", "version"):
                field_value = bug.get(field)
                if isinstance(field_value, str):
                    values = [] if field_value == "" else [field_value]
                    if values:
                        values.append(f"{field_value}-redhat-secondary")
                    bug[field] = values
    return json.dumps(value, separators=(",", ":")).encode()


def shape_cc_objects_response(data):
    """Return JSON bytes with bug `cc` list members rewritten to user objects.

    bugzilla.redhat.com serves the `cc` list to authenticated REST clients as
    the same user objects documented under ``cc_detail`` ({name, email,
    real_name, id, ...}) instead of the login-name strings upstream Bugzilla
    sends. This rewrites each string ``cc`` member to such an object so the
    client is exercised against the live Red Hat wire shape. Returns
    (body, changed_count).
    """
    value = json.loads(data)
    bugs = value.get("bugs") if isinstance(value, dict) else None
    changed = 0
    if isinstance(bugs, list):
        for bug in bugs:
            if not isinstance(bug, dict):
                continue
            cc = bug.get("cc")
            if not isinstance(cc, list):
                continue
            shaped = []
            for index, member in enumerate(cc, start=1):
                if isinstance(member, str):
                    shaped.append({
                        "id": index,
                        "name": member,
                        "email": member,
                        "real_name": member,
                    })
                    changed += 1
                else:
                    shaped.append(member)
            if changed:
                bug["cc"] = shaped
    return json.dumps(value, separators=(",", ":")).encode(), changed


def shape_product_ids_response(data):
    """Return JSON bytes with product IDs represented as decimal strings.

    Some Bugzilla stacks (e.g. bugzilla.kernel.org) serialize
    `get_{accessible,selectable,enterable}_products` ids as strings rather than
    numbers. This rewrites every `ids` element to its decimal string form so the
    client is exercised against the string wire shape the same endpoint serves
    in the wild.
    """
    value = json.loads(data)
    if isinstance(value, dict) and isinstance(value.get("ids"), list):
        value["ids"] = [str(item) for item in value["ids"]]
    return json.dumps(value, separators=(",", ":")).encode()


def shape_metadata_sort_keys_response(path, data):
    """Return production-shaped signed metadata ordering weights and count."""
    parsed_path = urllib.parse.urlsplit(path).path
    is_field = parsed_path.startswith("/rest/field/bug")
    is_product = parsed_path == "/rest/product" or parsed_path.startswith(
        "/rest/product/"
    )
    if not is_field and not is_product:
        return data, 0

    value = json.loads(data)
    candidates = []
    if is_field and isinstance(value, dict):
        fields = value.get("fields")
        if isinstance(fields, list):
            for field in fields:
                values = field.get("values") if isinstance(field, dict) else None
                if isinstance(values, list):
                    candidates.extend(values)
    elif is_product and isinstance(value, dict):
        products = value.get("products")
        if isinstance(products, list):
            for product in products:
                if not isinstance(product, dict):
                    continue
                for name in ("versions", "milestones"):
                    items = product.get(name)
                    if isinstance(items, list):
                        candidates.extend(items)

    changed = 0
    cycle = (-1, 0, 1)
    for candidate in candidates:
        if isinstance(candidate, dict) and "sort_key" in candidate:
            metadata = cast(Dict[str, object], candidate)
            metadata["sort_key"] = cycle[changed % len(cycle)]
            changed += 1
    if changed == 0:
        return data, 0
    return json.dumps(value, separators=(",", ":")).encode(), changed


def shape_user_group_response(method, path, data):
    """Return explicit user/group production shapes, route, and changed count."""
    route_path = urllib.parse.urlsplit(path).path
    route = None
    if method == "GET" and route_path == "/rest/whoami":
        route = "whoami"
    elif method == "GET" and (
        route_path == "/rest/user" or route_path.startswith("/rest/user/")
    ):
        route = "user-read"
    elif method == "GET" and (
        route_path == "/rest/group" or route_path.startswith("/rest/group/")
    ):
        route = "group-read"
    elif method == "POST" and route_path == "/rest/user":
        route = "user-create"
    elif method == "POST" and route_path == "/rest/group":
        route = "group-create"
    else:
        return data, None, 0

    value = json.loads(data)
    changed = 0

    def stringify_id(item):
        nonlocal changed
        if (
            isinstance(item, dict)
            and isinstance(item.get("id"), int)
            and not isinstance(item.get("id"), bool)
        ):
            item["id"] = str(item["id"])
            changed += 1

    if route in ("whoami", "user-create", "group-create"):
        stringify_id(value)
    elif route == "user-read":
        users = value.get("users") if isinstance(value, dict) else None
        if isinstance(users, list):
            for user in users:
                stringify_id(user)
                if not isinstance(user, dict):
                    continue
                can_login = user.get("can_login")
                if isinstance(can_login, bool):
                    user["can_login"] = int(can_login)
                    changed += 1
                groups = user.get("groups")
                if isinstance(groups, list):
                    for group in groups:
                        stringify_id(group)
    elif route == "group-read":
        groups = value.get("groups") if isinstance(value, dict) else None
        if isinstance(groups, list):
            for group in groups:
                stringify_id(group)
                if not isinstance(group, dict):
                    continue
                is_active = group.get("is_active")
                if isinstance(is_active, bool):
                    group["is_active"] = int(is_active)
                    changed += 1
                membership = group.get("membership")
                if isinstance(membership, list):
                    for member in membership:
                        stringify_id(member)

    if changed == 0:
        return data, route, 0
    return json.dumps(value, separators=(",", ":")).encode(), route, changed


def shape_server_capabilities_response(path, data, *, enabled):
    """Return opt-in production shapes used by the capability functional proof."""
    if not enabled:
        return data, {}

    route = urllib.parse.urlsplit(path).path
    if route not in {
        "/rest/version",
        "/rest/extensions",
        "/rest/parameters",
        "/rest/field/bug/bug%5Fstatus",
        "/rest/field/bug",
    }:
        return data, {}

    value = json.loads(data)
    if not isinstance(value, dict):
        return data, {}

    if route == "/rest/version":
        value["version"] = "5.2+"
        evidence = {"version": 1}
    elif route == "/rest/extensions":
        if not isinstance(value.get("extensions"), dict):
            return data, {}
        value["extensions"] = {"ZuluOrder": {"version": "2.0"}, "AlphaOrder": {"version": "1.0"}}
        evidence = {"extensions": 1}
    elif route == "/rest/parameters":
        parameters = value.get("parameters")
        if not isinstance(parameters, dict) or "maxattachmentsize" not in parameters:
            return data, {}
        parameters["maxattachmentsize"] = str(parameters["maxattachmentsize"])
        evidence = {"parameters": 1}
    elif route == "/rest/field/bug/bug%5Fstatus":
        fields = value.get("fields")
        if not isinstance(fields, list):
            return data, {}
        status_field = next(
            (field for field in fields if isinstance(field, dict)), None
        )
        values = status_field.get("values") if status_field is not None else None
        if not isinstance(values, list):
            return data, {}
        values.insert(0, {"name": "", "can_change_to": []})
        evidence = {"status": 1}
    else:
        fields = value.get("fields")
        if not isinstance(fields, list):
            return data, {}
        fields.append({
            "name": "cf_bzr_proxy_probe",
            "type": "2",
            "is_custom": True,
            "values": [],
        })
        evidence = {"field-type": 1}

    return json.dumps(value, separators=(",", ":")).encode(), evidence


def shape_attachment_comment_response(method, path, data):
    """Return opt-in attachment/comment shapes and credential-free evidence."""
    parsed = urllib.parse.urlsplit(path)
    route = parsed.path
    is_upload = method == "POST" and re.fullmatch(
        r"/rest/bug/[0-9]+/attachment", route
    )
    is_by_id = method == "GET" and re.fullmatch(
        r"/rest/bug/attachment/[0-9]+", route
    )
    is_list = method == "GET" and re.fullmatch(
        r"/rest/bug/[0-9]+/attachment", route
    )
    is_comments = method == "GET" and re.fullmatch(
        r"/rest/bug/[0-9]+/comment", route
    )
    if not any((is_upload, is_by_id, is_list, is_comments)):
        return data, {}

    value = json.loads(data)
    evidence = {}

    if is_upload:
        ids = value.get("ids") if isinstance(value, dict) else None
        if isinstance(ids, list):
            for index, attachment_id in enumerate(ids):
                if isinstance(attachment_id, int) and not isinstance(
                    attachment_id, bool
                ):
                    ids[index] = str(attachment_id)
            observed = sum(isinstance(attachment_id, str) for attachment_id in ids)
            if observed:
                evidence["attachment-upload"] = observed

    elif is_by_id:
        attachments = value.get("attachments") if isinstance(value, dict) else None
        if isinstance(attachments, dict):
            value["attachments"] = list(attachments.values())
            attachments = value["attachments"]
        if isinstance(attachments, list):
            exclusion = urllib.parse.parse_qs(parsed.query).get("exclude_fields")
            evidence[
                "attachment-by-id-metadata"
                if exclusion == ["data"]
                else "attachment-by-id-body"
            ] = len(attachments)

    elif is_list:
        exclusion = urllib.parse.parse_qs(parsed.query).get("exclude_fields")
        if exclusion == ["data"]:
            attachment_lists = []
            bugs = value.get("bugs") if isinstance(value, dict) else None
            if isinstance(bugs, dict):
                attachment_lists.extend(
                    attachments for attachments in bugs.values()
                    if isinstance(attachments, list)
                )
            attachments = value.get("attachments") if isinstance(value, dict) else None
            if isinstance(attachments, list):
                attachment_lists.append(attachments)
            for attachments in attachment_lists:
                for attachment in attachments:
                    if isinstance(attachment, dict):
                        attachment.pop("data", None)
            evidence["attachment-list-excludes-body"] = 1

    else:
        comments = []
        if isinstance(value, dict) and isinstance(value.get("comments"), list):
            comments.extend(value["comments"])
        bugs = value.get("bugs") if isinstance(value, dict) else None
        if isinstance(bugs, dict):
            for bug in bugs.values():
                if isinstance(bug, dict) and isinstance(bug.get("comments"), list):
                    comments.extend(bug["comments"])
        observed = 0
        for comment in comments:
            if not isinstance(comment, dict):
                continue
            privacy = comment.get("is_private")
            if isinstance(privacy, bool):
                privacy = int(privacy)
                comment["is_private"] = privacy
            if type(privacy) is int:
                observed += 1
        if observed:
            evidence["comment-privacy"] = observed

    if not evidence:
        return data, {}
    return json.dumps(value, separators=(",", ":")).encode(), evidence


def _hook_matches(prefixes=(), *, method=None, mode=None):
    def matches(request_method, path, enabled_modes):
        route = urllib.parse.urlsplit(path).path
        return (
            (method is None or request_method == method)
            and (not prefixes or route.startswith(prefixes))
            and (mode is None or mode in enabled_modes)
        )

    return matches


def _run_bug_hook(_method, _path, body):
    return shape_bug_response(body), []


def _run_product_ids_hook(_method, _path, body):
    return shape_product_ids_response(body), []


def _run_server_hook(_method, path, body):
    shaped, evidence = shape_server_capabilities_response(
        path, body, enabled=True
    )
    return shaped, [
        ("server-capability", route, count) for route, count in evidence.items()
    ]


def _run_saved_search_hook(_method, path, body):
    body, evidence = shape_saved_search_extensions(path, body)
    fixture = _saved_search_fixture()
    if fixture is not None:
        body, search_evidence = shape_saved_search_response(path, body, fixture)
        evidence = {**evidence, **search_evidence}
    return body, [
        ("saved-search", route, count) for route, count in evidence.items()
    ]


def _run_attachment_hook(method, path, body):
    shaped, evidence = shape_attachment_comment_response(method, path, body)
    return shaped, [
        ("attachment-comment", route, count) for route, count in evidence.items()
    ]


def _attachment_hook_matches(method, path, enabled_modes):
    if "attachment-comment" not in enabled_modes:
        return False
    route = urllib.parse.urlsplit(path).path
    return (
        (method == "POST" and re.fullmatch(
            r"/rest/bug/[0-9]+/attachment", route
        ))
        or (method == "GET" and re.fullmatch(
            r"/rest/bug/attachment/[0-9]+", route
        ))
        or (method == "GET" and re.fullmatch(
            r"/rest/bug/[0-9]+/attachment", route
        ))
        or (method == "GET" and re.fullmatch(
            r"/rest/bug/[0-9]+/comment", route
        ))
    )


def _run_metadata_hook(_method, path, body):
    shaped, changed = shape_metadata_sort_keys_response(path, body)
    if not changed:
        return shaped, []
    route = (
        "field"
        if urllib.parse.urlsplit(path).path.startswith("/rest/field/bug")
        else "product"
    )
    return shaped, [("metadata-sort-keys", route, changed)]


def _run_cc_objects_hook(_method, path, body):
    shaped, changed = shape_cc_objects_response(body)
    if not changed:
        return shaped, []
    route = urllib.parse.urlsplit(path).path
    return shaped, [("cc-objects", route, changed)]


def _history_hook_matches(method, path, enabled_modes):
    route = urllib.parse.urlsplit(path).path
    return (
        "empty-history-rows" in enabled_modes
        and method == "GET"
        and re.fullmatch(r"/rest/bug/[0-9]+/history", route) is not None
    )


def _run_history_hook(_method, path, _body):
    """Answer without a row for the requested bug."""
    route = urllib.parse.urlsplit(path).path
    return b'{"bugs":[]}', [("empty-history-rows", route, 1)]


def _attachment_list_hook(mode):
    """Answer a bug's attachment list without that bug, or as another bug's."""

    def matches(method, path, enabled_modes):
        route = urllib.parse.urlsplit(path).path
        return (
            mode in enabled_modes
            and method == "GET"
            and re.fullmatch(r"/rest/bug/[0-9]+/attachment", route) is not None
        )

    def run(_method, path, body):
        value = json.loads(body)
        if mode == "attachment-list-no-entry":
            value["bugs"] = {}
        else:
            for records in value["bugs"].values():
                for record in records:
                    record["bug_id"] += 1
        route = urllib.parse.urlsplit(path).path
        return json.dumps(value).encode(), [(mode, route, 1)]

    return matches, run


def _run_user_group_hook(method, path, body):
    shaped, route, changed = shape_user_group_response(method, path, body)
    return shaped, [("user-group-shaped", route, changed)] if changed else []


# Each entry has one matcher and one transformer. Transformers return
# (body, evidence), so adding a production shape never edits the forwarding loop.
REWRITE_HOOKS = (
    (_hook_matches(("/rest/bug",)), _run_bug_hook),
    (
        _hook_matches((
            "/rest/product_accessible",
            "/rest/product_selectable",
            "/rest/product_enterable",
        )),
        _run_product_ids_hook,
    ),
    (_hook_matches(mode="server-capabilities"), _run_server_hook),
    (_hook_matches(mode="saved-search"), _run_saved_search_hook),
    (_attachment_hook_matches, _run_attachment_hook),
    (_hook_matches(("/rest/bug",), method="GET", mode="cc-objects"), _run_cc_objects_hook),
    (_history_hook_matches, _run_history_hook),
    _attachment_list_hook("attachment-list-no-entry"),
    _attachment_list_hook("attachment-list-other-bug"),
    (_hook_matches(), _run_metadata_hook),
    (_hook_matches(), _run_user_group_hook),
)


def apply_rewrite_hooks(method, path, body, enabled_modes):

    """Apply every matching hook in registry order and return body plus evidence."""
    evidence = []
    for matches, transform in REWRITE_HOOKS:
        if matches(method, path, enabled_modes):
            body, hook_evidence = transform(method, path, body)
            evidence.extend(hook_evidence)
    return body, evidence


def emit_rewrite_evidence(evidence):
    for marker, route, count in evidence:
        if marker == "metadata-sort-keys":
            sys.stderr.write(f"metadata-sort-keys shaped route={route} count={count}\n")
        elif marker == "user-group-shaped":
            sys.stderr.write(f"user-group-shaped route={route} count={count}\n")
        else:
            sys.stderr.write(f"{marker} shaped route={route} count={count}\n")
    if evidence:
        sys.stderr.flush()


def prepare_auth_forward(path, headers):
    query_key = any(
        name.casefold() == "bugzilla_api_key"
        for name, _value in urllib.parse.parse_qsl(
            urllib.parse.urlsplit(path).query, keep_blank_values=True
        )
    )
    api_key_header = next(
        (key for key in headers if key.casefold() == "x-bugzilla-api-key"), None
    )
    authorization = next(
        (key for key in headers if key.casefold() == "authorization"), None
    )
    bearer_value = None
    if authorization is not None:
        scheme, separator, value = headers[authorization].partition(" ")
        if scheme.casefold() != "bearer" or not separator or not value.strip():
            raise ValueError("invalid bearer credential")
        bearer_value = value

    kinds = (query_key, api_key_header is not None, bearer_value is not None)
    if sum(kinds) > 1:
        raise ValueError("ambiguous credentials")
    if bearer_value is not None:
        del headers[authorization]
        headers["X-BUGZILLA-API-KEY"] = bearer_value
        return "bearer"
    if api_key_header is not None:
        return "header"
    if query_key:
        return "query"
    return None


def emit_auth_evidence(kind):
    if kind is not None:
        print(f"auth-kind {kind} count=1", file=sys.stderr, flush=True)


class DrainWaiter:
    def __init__(self):
        self.deadline = time.monotonic() + 30
        self.done = threading.Event()
        self.ready = False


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


class DrainServer(ProxyServer):
    def __init__(self, address, handler):
        self.drain_lock = threading.Lock()
        self.active_connections = 0
        self.pending_drain = None
        super().__init__(address, handler)

    def process_request(self, request, client_address):
        with self.drain_lock:
            self.active_connections += 1
        try:
            super().process_request(request, client_address)
        except BaseException:
            with self.drain_lock:
                self.active_connections -= 1
            raise

    def process_request_thread(self, request, client_address):
        try:
            super().process_request_thread(request, client_address)
        finally:
            with self.drain_lock:
                self.active_connections -= 1

    def service_actions(self):
        # The accept loop alone checks the queue, between dispatches.
        with self.drain_lock:
            waiter = self.pending_drain
            if waiter is None:
                return
            idle = self.active_connections == 1
            if idle:
                with selectors.DefaultSelector() as selector:
                    selector.register(self, selectors.EVENT_READ)
                    idle = not selector.select(timeout=0)
            expired = time.monotonic() >= waiter.deadline
            if expired or idle:
                waiter.ready = not expired
                self.pending_drain = None
                waiter.done.set()

    def drain(self):
        waiter = DrainWaiter()
        with self.drain_lock:
            if self.pending_drain is not None:
                return 409
            self.pending_drain = waiter
        waiter.done.wait(max(0, waiter.deadline - time.monotonic()))
        with self.drain_lock:
            if self.pending_drain is waiter:
                self.pending_drain = None
            return 204 if waiter.ready else 503


def make_handler(backend_port):
    server_capability_mode = os.environ.get("BZR_FUNC_REDHAT_MODE") == (
        "server-capabilities"
    )
    attachment_comment_mode = os.environ.get("BZR_FUNC_REDHAT_MODE") == (
        "attachment-comment"
    )
    cc_objects_mode = os.environ.get("BZR_FUNC_REDHAT_MODE") == "cc-objects"
    bearer_auth_mode = os.environ.get("BZR_FUNC_REDHAT_MODE") == "bearer-auth"
    saved_search_mode = os.environ.get("BZR_FUNC_REDHAT_MODE") == "saved-search"
    empty_history_mode = os.environ.get("BZR_FUNC_REDHAT_MODE") == "empty-history-rows"
    no_attachment_entry_mode = (
        os.environ.get("BZR_FUNC_REDHAT_MODE") == "attachment-list-no-entry"
    )
    other_attachment_bug_mode = (
        os.environ.get("BZR_FUNC_REDHAT_MODE") == "attachment-list-other-bug"
    )

    class Handler(http.server.BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def do_GET(self):
            if self.path == "/_bzr_drain" and isinstance(self.server, DrainServer):
                self.close_connection = True
                self.send_response(self.server.drain())
                self.send_header("Connection", "close")
                self.send_header("Content-Length", "0")
                self.end_headers()
                return
            if self.path == "/_bzr_ready":
                self.send_response(204)
                self.send_header("Content-Length", "0")
                self.end_headers()
                return

            if is_termless_bug_search(self.path):
                body = json.dumps({"code": 1000, "error": True,
                                   "message": "You may not search without any search terms."},
                                  separators=(",", ":")).encode()
                self.send_response(400)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
                return

            self._forward("GET")

        def do_POST(self):
            self._forward("POST")

        def do_PUT(self):
            if attachment_comment_mode:
                self._forward("PUT")
            else:
                self.send_error(501, "Unsupported method ('PUT')")

        def _forward(self, method):
            headers = {key: value for key, value in self.headers.items()
                       if key.lower() not in _HOP_BY_HOP}
            credential_kind = None
            if bearer_auth_mode:
                try:
                    credential_kind = prepare_auth_forward(self.path, headers)
                except ValueError:
                    self.send_error(400, "Invalid authentication credentials")
                    return
            raw_content_length = self.headers.get("Content-Length", "0")
            try:
                content_length = int(raw_content_length)
            except ValueError:
                self.send_error(400, "Invalid Content-Length")
                return
            if content_length < 0:
                self.send_error(400, "Invalid Content-Length")
                return
            if content_length > _MAX_REQUEST_BODY:
                self.send_error(413, "Request body exceeds 1 MiB limit")
                return
            request_body = self.rfile.read(content_length) if content_length else None
            conn = http.client.HTTPConnection("127.0.0.1", backend_port, timeout=30)
            try:
                conn.request(method, self.path, body=request_body, headers=headers)
                response = conn.getresponse()
                body = response.read()
                response_headers = response.getheaders()
                status = response.status
            except (OSError, http.client.HTTPException) as error:
                self.send_error(502, f"Bugzilla backend unavailable: {error}")
                return
            finally:
                conn.close()

            emit_auth_evidence(credential_kind)

            if 200 <= status < 300:
                try:
                    body, evidence = apply_rewrite_hooks(
                        method,
                        self.path,
                        body,
                        {mode for mode, enabled in (
                            ("server-capabilities", server_capability_mode),
                            ("attachment-comment", attachment_comment_mode),
                            ("cc-objects", cc_objects_mode),
                            ("saved-search", saved_search_mode),
                            ("empty-history-rows", empty_history_mode),
                            ("attachment-list-no-entry", no_attachment_entry_mode),
                            ("attachment-list-other-bug", other_attachment_bug_mode),
                        ) if enabled},
                    )
                except (UnicodeDecodeError, json.JSONDecodeError) as error:
                    self.send_error(502, f"Bugzilla returned malformed JSON: {error}")
                    return
                emit_rewrite_evidence(evidence)

            self.send_response(status)
            for key, value in response_headers:
                if key.lower() not in _HOP_BY_HOP:
                    self.send_header(key, value)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self._write_response_body(body)

        def _write_response_body(self, body):
            self.wfile.write(body)

        def log_message(self, format, *args):
            pass

    return Handler


class ShapeTests(unittest.TestCase):
    def test_records_query_api_key_without_exposing_value(self):
        status, captured, evidence = self._credential_round_trip(
            "/rest/version?Bugzilla_api_key=query-secret"
        )
        self.assertEqual(status, 200)
        self.assertEqual(captured["path"], "/rest/version?Bugzilla_api_key=query-secret")
        self.assertEqual(evidence, "auth-kind query count=1\n")

    def test_records_api_key_header_without_exposing_value(self):
        status, captured, evidence = self._credential_round_trip(
            "/rest/version", {"X-BUGZILLA-API-KEY": "header-secret"}
        )
        self.assertEqual(status, 200)
        self.assertEqual(captured["headers"]["X-BUGZILLA-API-KEY"], "header-secret")
        self.assertEqual(evidence, "auth-kind header count=1\n")

    def test_translates_bearer_without_forwarding_authorization_or_exposing_value(self):
        status, captured, evidence = self._credential_round_trip(
            "/rest/version", {"Authorization": "Bearer bearer-secret"}
        )
        self.assertEqual(status, 200)
        self.assertNotIn("Authorization", captured["headers"])
        self.assertEqual(captured["headers"]["X-BUGZILLA-API-KEY"], "bearer-secret")
        self.assertEqual(evidence, "auth-kind bearer count=1\n")

    def test_rejects_empty_bearer_before_forwarding(self):
        status, captured, evidence = self._credential_round_trip(
            "/rest/version", {"Authorization": "Bearer "}
        )
        self.assertEqual(status, 400)
        self.assertIsNone(captured)
        self.assertEqual(evidence, "")

    def test_rejects_ambiguous_credentials_before_forwarding(self):
        status, captured, evidence = self._credential_round_trip(
            "/rest/version?Bugzilla_api_key=query-secret",
            {"Authorization": "Bearer bearer-secret"},
        )
        self.assertEqual(status, 400)
        self.assertIsNone(captured)
        self.assertEqual(evidence, "")

    def test_rewrite_hook_registry_has_uniform_entries(self):
        self.assertGreaterEqual(len(REWRITE_HOOKS), 6)
        for matches, transform in REWRITE_HOOKS:
            self.assertTrue(callable(matches))
            self.assertTrue(callable(transform))

    def test_dispatcher_applies_matching_hooks_in_registry_order(self):
        payload = json.dumps({
            "bugs": [{"component": "Backend", "version": "rawhide"}]
        }).encode()
        body, evidence = apply_rewrite_hooks("GET", "/rest/bug", payload, set())
        self.assertEqual(json.loads(body)["bugs"][0]["component"], [
            "Backend", "Backend-redhat-secondary"
        ])
        self.assertEqual(evidence, [])

    def test_empty_history_mode_drops_only_history_rows(self):
        payload = b'{"bugs":[{"id":7,"history":[]}]}'
        modes = {"empty-history-rows"}
        for path, enabled, expected in (
            ("/rest/bug/7/history", modes, b'{"bugs":[]}'),
            ("/rest/bug/7/history", set(), payload),
            ("/rest/bug/7", modes, payload),
        ):
            body, _ = apply_rewrite_hooks("GET", path, payload, enabled)
            self.assertEqual(json.loads(body), json.loads(expected))

    def test_attachment_list_modes_change_only_attachment_lists(self):
        value = {"bugs": {"7": [{"id": 1, "bug_id": 7}]}, "attachments": {}}
        payload = json.dumps(value).encode()
        no_entry = {"bugs": {}, "attachments": {}}
        other = {"bugs": {"7": [{"id": 1, "bug_id": 8}]}, "attachments": {}}
        path = "/rest/bug/7/attachment"
        for route, enabled, expected in (
            (path, {"attachment-list-no-entry"}, no_entry),
            (path, {"attachment-list-other-bug"}, other),
            (path, set(), value),
            ("/rest/bug/attachment/1", {"attachment-list-no-entry"}, value),
        ):
            body, _ = apply_rewrite_hooks("GET", route, payload, enabled)
            self.assertEqual(json.loads(body), expected)

    def test_dispatcher_keeps_mode_hooks_disabled_by_default(self):
        payload = b'{"version":"5.0.6"}'
        body, evidence = apply_rewrite_hooks(
            "GET", "/rest/version", payload, set()
        )
        self.assertEqual(body, payload)
        self.assertEqual(evidence, [])

    def test_shapes_cc_strings_as_user_objects(self):
        payload = json.dumps({
            "bugs": [{"id": 42, "cc": ["airlied", "josef"]}]
        }).encode()
        body, evidence = apply_rewrite_hooks(
            "GET", "/rest/bug/42", payload, {"cc-objects"}
        )
        cc = json.loads(body)["bugs"][0]["cc"]
        self.assertEqual(cc[0], {
            "id": 1, "name": "airlied", "email": "airlied", "real_name": "airlied"
        })
        self.assertEqual(evidence, [("cc-objects", "/rest/bug/42", 2)])

    def test_cc_objects_hook_disabled_by_default(self):
        payload = b'{"bugs":[{"id":42,"cc":["airlied"]}]}'
        body, evidence = apply_rewrite_hooks(
            "GET", "/rest/bug/42", payload, set()
        )
        self.assertEqual(json.loads(body)["bugs"][0]["cc"], ["airlied"])
        self.assertEqual(evidence, [])

    def test_shapes_attachment_upload_ids_as_strings(self):
        body, evidence = shape_attachment_comment_response(
            "POST", "/rest/bug/42/attachment", b'{"ids":[123]}'
        )
        self.assertEqual(json.loads(body), {"ids": ["123"]})
        self.assertEqual(evidence, {"attachment-upload": 1})

    def test_observes_native_attachment_upload_string_ids(self):
        body, evidence = shape_attachment_comment_response(
            "POST", "/rest/bug/42/attachment", b'{"ids":["123"]}'
        )
        self.assertEqual(json.loads(body), {"ids": ["123"]})
        self.assertEqual(evidence, {"attachment-upload": 1})

    def test_shapes_attachment_by_id_envelopes_as_flat_arrays(self):
        payload = b'{"attachments":{"123":{"id":123,"data":"Ynl0ZXM="}}}'
        for path, expected_evidence in [
            ("/rest/bug/attachment/123", {"attachment-by-id-body": 1}),
            (
                "/rest/bug/attachment/123?exclude_fields=data",
                {"attachment-by-id-metadata": 1},
            ),
        ]:
            body, evidence = shape_attachment_comment_response("GET", path, payload)
            self.assertEqual(
                json.loads(body),
                {"attachments": [{"id": 123, "data": "Ynl0ZXM="}]},
            )
            self.assertEqual(evidence, expected_evidence)

    def test_observes_native_attachment_by_id_flat_arrays(self):
        payload = b'{"attachments":[{"id":123,"data":"Ynl0ZXM="}]}'
        body, evidence = shape_attachment_comment_response(
            "GET", "/rest/bug/attachment/123", payload
        )
        self.assertEqual(json.loads(body), json.loads(payload))
        self.assertEqual(evidence, {"attachment-by-id-body": 1})

    def test_shapes_comment_privacy_as_binary_integers(self):
        payload = json.dumps({"bugs": {"42": {"comments": [
            {"id": 1, "is_private": False},
            {"id": 2, "is_private": True},
            {"id": 3, "is_private": None},
        ]}}}).encode()
        body, evidence = shape_attachment_comment_response(
            "GET", "/rest/bug/42/comment", payload
        )
        comments = json.loads(body)["bugs"]["42"]["comments"]
        self.assertEqual(
            [comment["is_private"] for comment in comments], [0, 1, None]
        )
        self.assertEqual(evidence, {"comment-privacy": 2})

    def test_observes_native_comment_privacy_integers(self):
        payload = b'{"comments":[{"id":1,"is_private":1}]}'
        body, evidence = shape_attachment_comment_response(
            "GET", "/rest/bug/42/comment", payload
        )
        self.assertEqual(json.loads(body), json.loads(payload))
        self.assertEqual(evidence, {"comment-privacy": 1})

    def test_observes_exact_attachment_list_body_exclusion_without_query_values(self):
        payload = b'{"bugs":{"42":[{"id":123,"data":"Ynl0ZXM="}]}}'
        body, evidence = shape_attachment_comment_response(
            "GET",
            "/rest/bug/42/attachment?exclude_fields=data&Bugzilla_api_key=secret",
            payload,
        )
        self.assertEqual(json.loads(body), {"bugs": {"42": [{"id": 123}]}})
        self.assertEqual(evidence, {"attachment-list-excludes-body": 1})

        _, evidence = shape_attachment_comment_response(
            "GET", "/rest/bug/42/attachment?exclude_fields=id,data", payload
        )
        self.assertEqual(evidence, {})

    def test_put_is_rejected_outside_attachment_comment_mode(self):
        previous_mode = os.environ.pop("BZR_FUNC_REDHAT_MODE", None)
        blocker = socket.socket()
        blocker.bind(("127.0.0.1", 0))
        unavailable_port = blocker.getsockname()[1]
        blocker.close()
        server, thread = self._start_server(unavailable_port)
        try:
            request = urllib.request.Request(
                f"http://127.0.0.1:{server.server_port}/rest/bug/attachment/123",
                data=b"{}",
                method="PUT",
            )
            with self.assertRaises(urllib.error.HTTPError) as error:
                urllib.request.urlopen(request, timeout=2)
            self.assertEqual(error.exception.code, 501)
        finally:
            server.shutdown()
            server.server_close()
            thread.join(timeout=2)
            if previous_mode is not None:
                os.environ["BZR_FUNC_REDHAT_MODE"] = previous_mode

    def test_put_is_forwarded_in_attachment_comment_mode(self):
        previous_mode = os.environ.get("BZR_FUNC_REDHAT_MODE")
        os.environ["BZR_FUNC_REDHAT_MODE"] = "attachment-comment"
        blocker = socket.socket()
        blocker.bind(("127.0.0.1", 0))
        unavailable_port = blocker.getsockname()[1]
        blocker.close()
        server, thread = self._start_server(unavailable_port)
        try:
            request = urllib.request.Request(
                f"http://127.0.0.1:{server.server_port}/rest/bug/attachment/123",
                data=b"{}",
                method="PUT",
            )
            with self.assertRaises(urllib.error.HTTPError) as error:
                urllib.request.urlopen(request, timeout=2)
            self.assertEqual(error.exception.code, 502)
        finally:
            server.shutdown()
            server.server_close()
            thread.join(timeout=2)
            if previous_mode is None:
                os.environ.pop("BZR_FUNC_REDHAT_MODE", None)
            else:
                os.environ["BZR_FUNC_REDHAT_MODE"] = previous_mode

    def test_attachment_comment_shape_leaves_unrelated_routes_untouched(self):
        payload = b"not json"
        for method, path in [
            ("GET", "/rest/bug/42"),
            ("POST", "/rest/bug/42/comment"),
            ("GET", "/rest/product"),
        ]:
            body, evidence = shape_attachment_comment_response(method, path, payload)
            self.assertEqual(body, payload)
            self.assertEqual(evidence, {})

    def test_attachment_comment_shape_rejects_malformed_matching_json(self):
        for method, path in [
            ("POST", "/rest/bug/42/attachment"),
            ("GET", "/rest/bug/attachment/123"),
            ("GET", "/rest/bug/42/comment"),
        ]:
            with self.assertRaises(json.JSONDecodeError):
                shape_attachment_comment_response(method, path, b"not json")

    def test_server_capability_shapes_are_opt_in(self):
        payload = b'{"version":"5.0.6"}'
        body, evidence = shape_server_capabilities_response(
            "/rest/version", payload, enabled=False
        )
        self.assertEqual(body, payload)
        self.assertEqual(evidence, {})

    def test_shapes_server_capability_routes(self):
        cases = [
            ("/rest/extensions", {"extensions": []}, {"extensions": []}, {}),
            (
                "/rest/version",
                {"version": "5.0.6"},
                {"version": "5.2+"},
                {"version": 1},
            ),
            (
                "/rest/parameters",
                {"parameters": {"maxattachmentsize": 1000}},
                {"parameters": {"maxattachmentsize": "1000"}},
                {"parameters": 1},
            ),
            (
                "/rest/field/bug/bug%5Fstatus",
                {"fields": [{"name": "bug_status", "values": [{"name": "NEW"}]}]},
                {"fields": [{"name": "bug_status", "values": [
                    {"name": "", "can_change_to": []}, {"name": "NEW"}
                ]}]},
                {"status": 1},
            ),
        ]
        for path, payload, expected, evidence in cases:
            body, actual_evidence = shape_server_capabilities_response(
                path, json.dumps(payload).encode(), enabled=True
            )
            self.assertEqual(json.loads(body), expected)
            self.assertEqual(actual_evidence, evidence)

        body, evidence = shape_server_capabilities_response(
            "/rest/field/bug", b'{"fields":[]}', enabled=True
        )
        self.assertEqual(evidence, {"field-type": 1})
        self.assertEqual(json.loads(body)["fields"], [{
            "name": "cf_bzr_proxy_probe",
            "type": "2",
            "is_custom": True,
            "values": [],
        }])

    def test_server_capability_shape_leaves_unrelated_payload_untouched(self):
        payload = b'{"products":[]}'
        body, evidence = shape_server_capabilities_response(
            "/rest/product", payload, enabled=True
        )
        self.assertEqual(body, payload)
        self.assertEqual(evidence, {})

    def test_identifies_termless_bug_search_without_matching_scoped_or_detail_reads(self):
        self.assertTrue(is_termless_bug_search("/rest/bug?limit=1&include_fields=id"))
        self.assertTrue(is_termless_bug_search("/rest/bug?product=&limit=1"))
        self.assertTrue(is_termless_bug_search(
            "/rest/bug?Bugzilla_api_key=secret&limit=1"
        ))
        self.assertFalse(is_termless_bug_search("/rest/bug?id=123&limit=1"))
        self.assertFalse(is_termless_bug_search("/rest/bug/123?include_fields=id"))

    def test_termless_search_returns_production_shaped_code_1000(self):
        server, thread = self._start_server(1)
        try:
            with self.assertRaises(urllib.error.HTTPError) as error:
                urllib.request.urlopen(
                    f"http://127.0.0.1:{server.server_port}/rest/bug?limit=1",
                    timeout=2,
                )
            self.assertEqual(error.exception.code, 400)
            self.assertEqual(json.load(error.exception)["code"], 1000)
        finally:
            server.shutdown()
            server.server_close()
            thread.join(timeout=2)

    def test_shapes_scalar_empty_and_multi_values(self):
        shaped = json.loads(shape_bug_response(json.dumps({"bugs": [
            {"component": "Backend", "version": "rawhide"},
            {"component": [], "version": ["40", "41"]},
            {"component": "", "version": ""},
        ]}).encode()))
        self.assertEqual(
            shaped["bugs"][0]["component"],
            ["Backend", "Backend-redhat-secondary"],
        )
        self.assertEqual(
            shaped["bugs"][0]["version"], ["rawhide", "rawhide-redhat-secondary"]
        )
        self.assertEqual(shaped["bugs"][1]["version"], ["40", "41"])
        self.assertEqual(shaped["bugs"][2]["component"], [])

    def test_leaves_non_bug_payload_untouched(self):
        payload = b'{"version":"5.2"}'
        self.assertEqual(json.loads(shape_bug_response(payload)), {"version": "5.2"})

    def test_rejects_malformed_json(self):
        with self.assertRaises(json.JSONDecodeError):
            shape_bug_response(b"not json")

    def test_products_shape_to_string_ids(self):
        shaped = json.loads(shape_product_ids_response(
            json.dumps({"ids": [12, 1, 21]}).encode()
        ))
        self.assertEqual(shaped, {"ids": ["12", "1", "21"]})

    def test_products_shape_preserves_existing_string_ids(self):
        payload = b'{"ids":["2","3","19"]}'
        self.assertEqual(
            json.loads(shape_product_ids_response(payload)), {"ids": ["2", "3", "19"]}
        )

    def test_products_shape_leaves_non_ids_payload_untouched(self):
        payload = b'{"products":[]}'
        self.assertEqual(
            json.loads(shape_product_ids_response(payload)), {"products": []}
        )

    def test_shapes_field_metadata_sort_keys_with_signed_cycle(self):
        payload = json.dumps({"fields": [{
            "id": 10,
            "name": "bug_status",
            "values": [
                {"id": 101, "name": "NEW", "sort_key": 100},
                {"id": 102, "name": "ASSIGNED", "sort_key": 200},
                {"id": 103, "name": "CLOSED", "sort_key": 300},
            ],
        }]}).encode()
        body, count = shape_metadata_sort_keys_response(
            "/rest/field/bug/status", payload
        )
        shaped = json.loads(body)
        self.assertEqual(count, 3)
        self.assertEqual(
            [item["sort_key"] for item in shaped["fields"][0]["values"]],
            [-1, 0, 1],
        )
        self.assertEqual(
            [item["id"] for item in shaped["fields"][0]["values"]],
            [101, 102, 103],
        )

    def test_shapes_product_metadata_sort_keys_with_signed_cycle(self):
        payload = json.dumps({"products": [{
            "id": 10,
            "versions": [
                {"id": 201, "sort_key": 100},
                {"id": 202, "sort_key": 200},
            ],
            "milestones": [{"id": 301, "sort_key": 300}],
        }]}).encode()
        body, count = shape_metadata_sort_keys_response("/rest/product", payload)
        shaped = json.loads(body)
        self.assertEqual(count, 3)
        self.assertEqual(
            [item["sort_key"] for item in shaped["products"][0]["versions"]],
            [-1, 0],
        )
        self.assertEqual(
            shaped["products"][0]["milestones"][0]["sort_key"], 1
        )
        self.assertEqual(shaped["products"][0]["id"], 10)

    def test_metadata_sort_key_shape_leaves_unrelated_payload_untouched(self):
        payload = b'{"products":[{"id":10,"sort_key":99}]}'
        for path in ["/rest/version", "/rest/product"]:
            body, count = shape_metadata_sort_keys_response(path, payload)
            self.assertEqual(body, payload)
            self.assertEqual(count, 0)

    def test_shapes_whoami_and_create_ids(self):
        for method, path, route in [
            ("GET", "/rest/whoami?Bugzilla_api_key=secret", "whoami"),
            ("POST", "/rest/user", "user-create"),
            ("POST", "/rest/group", "group-create"),
        ]:
            body, actual_route, count = shape_user_group_response(
                method, path, b'{"id":42}'
            )
            self.assertEqual(actual_route, route)
            self.assertEqual(count, 1)
            self.assertEqual(json.loads(body)["id"], "42")

    def test_shapes_user_read_fields_and_preserves_absent_optional_fields(self):
        payload = json.dumps({"users": [
            {"id": 7, "can_login": True, "groups": [{"id": 3}]},
            {"id": 8, "can_login": None, "groups": []},
            {"id": 9},
        ]}).encode()
        body, route, count = shape_user_group_response(
            "GET", "/rest/user?groups=admin", payload
        )
        shaped = json.loads(body)
        self.assertEqual(route, "user-read")
        self.assertEqual(count, 5)
        self.assertEqual(shaped["users"][0], {
            "id": "7", "can_login": 1, "groups": [{"id": "3"}]
        })
        self.assertIsNone(shaped["users"][1]["can_login"])
        self.assertNotIn("can_login", shaped["users"][2])

    def test_shapes_group_read_fields(self):
        payload = json.dumps({"groups": [{
            "id": 4,
            "is_active": False,
            "membership": [{"id": 12}],
        }]}).encode()
        body, route, count = shape_user_group_response(
            "GET", "/rest/group?names=admin", payload
        )
        self.assertEqual(route, "group-read")
        self.assertEqual(count, 3)
        self.assertEqual(json.loads(body)["groups"][0], {
            "id": "4", "is_active": 0, "membership": [{"id": "12"}]
        })

    def test_user_group_shape_leaves_unrelated_routes_untouched(self):
        payload = b'{"id":42}'
        for method, path in [
            ("GET", "/rest/bug/42"),
            ("PUT", "/rest/user/alice"),
            ("POST", "/rest/group/4"),
        ]:
            body, route, count = shape_user_group_response(method, path, payload)
            self.assertEqual(body, payload)
            self.assertIsNone(route)
            self.assertEqual(count, 0)

    def test_user_group_shape_does_not_coerce_boolean_id(self):
        payload = b'{"id":true}'
        body, route, count = shape_user_group_response(
            "GET", "/rest/whoami", payload
        )
        self.assertEqual(route, "whoami")
        self.assertEqual(count, 0)
        self.assertIs(json.loads(body)["id"], True)

    def test_user_group_shape_rejects_malformed_json_on_matching_route(self):
        with self.assertRaises(json.JSONDecodeError):
            shape_user_group_response("GET", "/rest/user", b"not json")

    def test_readiness_endpoint(self):
        server, thread = self._start_server(1)
        try:
            response = urllib.request.urlopen(
                f"http://127.0.0.1:{server.server_port}/_bzr_ready", timeout=2
            )
            self.assertEqual(response.status, 204)
        finally:
            server.shutdown()
            server.server_close()
            thread.join(timeout=2)

    def test_unavailable_backend_returns_502(self):
        blocker = socket.socket()
        blocker.bind(("127.0.0.1", 0))
        unavailable_port = blocker.getsockname()[1]
        blocker.close()
        server, thread = self._start_server(unavailable_port)
        try:
            with self.assertRaises(urllib.error.HTTPError) as error:
                urllib.request.urlopen(
                    f"http://127.0.0.1:{server.server_port}/rest/version", timeout=2
                )
            self.assertEqual(error.exception.code, 502)
        finally:
            server.shutdown()
            server.server_close()
            thread.join(timeout=2)

    def test_rejects_invalid_and_oversized_content_length(self):
        server, thread = self._start_server(1)
        try:
            for content_length, expected_status in (("invalid", 400), ("1048577", 413)):
                connection = http.client.HTTPConnection(
                    "127.0.0.1", server.server_port, timeout=2
                )
                connection.putrequest("POST", "/rest/bug")
                connection.putheader("Content-Length", content_length)
                connection.endheaders()
                response = connection.getresponse()
                self.assertEqual(response.status, expected_status)
                response.read()
                connection.close()
        finally:
            server.shutdown()
            server.server_close()
            thread.join(timeout=2)

    _SAVED_SEARCH_BODY = json.dumps(
        {"bugs": [{"id": 1}, {"id": 2}, {"id": 3}]}, separators=(",", ":")
    ).encode()

    def _resolve(self, path, **environment):
        base = {
            "BZR_FUNC_SAVED_SEARCH_NAME": "owned-search",
            "BZR_FUNC_SAVED_SEARCH_IDS": "1",
            "BZR_FUNC_SAVED_SEARCH_SHARER": "7",
        }
        base.update(environment)
        with unittest.mock.patch.dict(os.environ, base, clear=False):
            body, _ = _run_saved_search_hook("GET", path, self._SAVED_SEARCH_BODY)
        return [bug["id"] for bug in json.loads(body)["bugs"]]

    def _saved_search_round_trip(self, path, mode="saved-search"):
        """Drive one request through a real handler, so make_handler's wiring counts."""
        body = self._SAVED_SEARCH_BODY

        class BackendHandler(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def log_message(self, format, *args):
                pass

        backend = http.server.ThreadingHTTPServer(("127.0.0.1", 0), BackendHandler)
        backend_thread = threading.Thread(target=backend.serve_forever, daemon=True)
        backend_thread.start()
        environment = {
            "BZR_FUNC_SAVED_SEARCH_NAME": "owned-search",
            "BZR_FUNC_SAVED_SEARCH_IDS": "1",
        }
        if mode is not None:
            environment["BZR_FUNC_REDHAT_MODE"] = mode
        try:
            # The whole round trip stays inside the patched environment. The mode is
            # read once by make_handler at construction, but the fixture variables are
            # read per request by _saved_search_fixture, so restoring the environment
            # before the request would silently disable the filter and the case would
            # pass for the wrong reason.
            with unittest.mock.patch.dict(os.environ, environment, clear=False):
                if mode is None:
                    os.environ.pop("BZR_FUNC_REDHAT_MODE", None)
                proxy, proxy_thread = self._start_server(backend.server_port)
                try:
                    with contextlib.redirect_stderr(io.StringIO()):
                        connection = http.client.HTTPConnection(
                            "127.0.0.1", proxy.server_port, timeout=2
                        )
                        connection.request("GET", path)
                        payload = json.loads(connection.getresponse().read())
                        connection.close()
                finally:
                    proxy.shutdown()
                    proxy.server_close()
                    proxy_thread.join(timeout=2)
        finally:
            backend.shutdown()
            backend.server_close()
            backend_thread.join(timeout=2)
        return [bug["id"] for bug in payload["bugs"]]

    def test_saved_search_filters_to_fixture_ids(self):
        self.assertEqual(self._resolve("/rest/bug?savedsearch=owned-search"), [1])

    def test_unknown_saved_search_resolves_empty(self):
        self.assertEqual(self._resolve("/rest/bug?savedsearch=other"), [])

    def test_sharer_id_qualifies_resolution(self):
        self.assertEqual(
            self._resolve("/rest/bug?savedsearch=owned-search&sharer_id=7"), [1]
        )
        self.assertEqual(
            self._resolve("/rest/bug?savedsearch=owned-search&sharer_id=8"), []
        )

    def test_absent_saved_search_is_untouched(self):
        self.assertEqual(self._resolve("/rest/bug?summary=x"), [1, 2, 3])

    def test_malformed_fixture_ids_disable_filtering(self):
        self.assertEqual(
            self._resolve(
                "/rest/bug?savedsearch=owned-search", BZR_FUNC_SAVED_SEARCH_IDS="1,x"
            ),
            [1, 2, 3],
        )

    def test_advertises_red_hat_extension(self):
        body, _ = _run_saved_search_hook(
            "GET", "/rest/extensions", b'{"extensions":{}}'
        )
        self.assertEqual(
            json.loads(body)["extensions"]["RedHat"], {"version": "1.0"}
        )

    def test_unshapeable_body_is_forwarded_unfiltered(self):
        """A body whose `bugs` the fixture cannot shape is passed through untouched.

        Failing open here is deliberate: the lifecycle row asserts the filtered
        call equals the seeded subset, so an unfiltered pass-through reddens the
        row rather than resolving to a plausible-looking empty set.
        """
        fixture = ("owned-search", {1}, "")
        for body in (b'{"bugs":null}', b'{"bugs":{"1":{}}}', b'{"error":true}'):
            shaped, evidence = shape_saved_search_response(
                "/rest/bug?savedsearch=owned-search", body, fixture
            )
            self.assertEqual(shaped, body)
            self.assertEqual(evidence, {})

    def test_mode_gates_the_saved_search_hook(self):
        path = "/rest/bug?savedsearch=owned-search"
        self.assertEqual(self._saved_search_round_trip(path), [1])
        self.assertEqual(self._saved_search_round_trip(path, mode=None), [1, 2, 3])

    @staticmethod
    def _start_server(backend_port):
        server = http.server.ThreadingHTTPServer(
            ("127.0.0.1", 0), make_handler(backend_port)
        )
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        return server, thread

    def _credential_round_trip(self, path, headers=None):
        captured = []

        class BackendHandler(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                captured.append({"path": self.path, "headers": dict(self.headers.items())})
                body = b'{"version":"5.0.6"}'
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def log_message(self, format, *args):
                pass

        backend = http.server.ThreadingHTTPServer(("127.0.0.1", 0), BackendHandler)
        backend_thread = threading.Thread(target=backend.serve_forever, daemon=True)
        backend_thread.start()
        previous_mode = os.environ.get("BZR_FUNC_REDHAT_MODE")
        os.environ["BZR_FUNC_REDHAT_MODE"] = "bearer-auth"
        proxy, proxy_thread = self._start_server(backend.server_port)
        evidence = io.StringIO()
        try:
            connection = http.client.HTTPConnection(
                "127.0.0.1", proxy.server_port, timeout=2
            )
            with contextlib.redirect_stderr(evidence):
                connection.request("GET", path, headers=headers or {})
                response = connection.getresponse()
                status = response.status
                response.read()
            connection.close()
        finally:
            proxy.shutdown()
            proxy.server_close()
            proxy_thread.join(timeout=2)
            backend.shutdown()
            backend.server_close()
            backend_thread.join(timeout=2)
            if previous_mode is None:
                os.environ.pop("BZR_FUNC_REDHAT_MODE", None)
            else:
                os.environ["BZR_FUNC_REDHAT_MODE"] = previous_mode
        return status, captured[0] if captured else None, evidence.getvalue()



class DrainTests(unittest.TestCase):
    def setUp(self):
        self.server = DrainServer(("127.0.0.1", 0), make_handler(1))
        self.addCleanup(self.server.server_close)

    def test_drain_waits_for_a_queued_connection_and_an_active_worker(self):
        server = self.server
        waiter = DrainWaiter()
        server.pending_drain = waiter
        server.active_connections = 1  # the control connection
        with socket.create_connection(("127.0.0.1", server.server_port), timeout=2):
            server.service_actions()
            self.assertFalse(waiter.done.is_set(), "queued connection was ignored")
            accepted, address = server.get_request()
            with accepted, unittest.mock.patch.object(http.server.ThreadingHTTPServer,
                                                       "process_request"):
                server.process_request(accepted, address)
                server.service_actions()
                self.assertFalse(waiter.done.is_set(), "active connection was ignored")
            with unittest.mock.patch.object(http.server.ThreadingHTTPServer,
                                            "process_request_thread"):
                server.process_request_thread(accepted, address)
        server.service_actions()
        self.assertTrue(waiter.ready)
        self.assertIsNone(server.pending_drain)

    def test_expired_control_releases_slot_before_next_response(self):
        server = self.server
        expired = DrainWaiter()
        expired.deadline = 0
        server.active_connections = 1
        server.pending_drain = expired
        self.assertEqual(server.drain(), 409)
        server.service_actions()
        self.assertTrue(expired.done.is_set())
        self.assertFalse(expired.ready)
        self.assertIsNone(server.pending_drain)
        next_waiter = DrainWaiter()
        server.pending_drain = next_waiter
        server.active_connections = 2  # the old control is still closing
        server.service_actions()
        self.assertFalse(next_waiter.done.is_set())
        server.active_connections = 1
        server.service_actions()
        self.assertTrue(next_waiter.ready)
        self.assertIsNone(server.pending_drain)

        timed_out = DrainWaiter()
        timed_out.deadline = 0
        server.active_connections = 2  # the control and a held peer
        with unittest.mock.patch.object(
            sys.modules[__name__], "DrainWaiter", return_value=timed_out
        ):
            self.assertEqual(server.drain(), 503)
        self.assertIsNone(server.pending_drain)
        server.active_connections = 0  # the expired control and peer have closed
        self.start_server(server)
        self.assertEqual(self.drain_status(), 204)

    def start_server(self, server):
        worker = threading.Thread(target=server.serve_forever, daemon=True)
        worker.start()
        self.addCleanup(worker.join, 2)
        self.addCleanup(server.shutdown)

    def drain_status(self):
        with urllib.request.urlopen(
            f"http://127.0.0.1:{self.server.server_port}/_bzr_drain", timeout=3
        ) as response:
            return response.status

    def test_dispatch_failure_does_not_prevent_next_drain(self):
        with unittest.mock.patch.object(
            http.server.ThreadingHTTPServer, "process_request",
            side_effect=RuntimeError("fixture thread start failed"),
        ):
            with self.assertRaisesRegex(RuntimeError, "fixture thread start failed"):
                self.server.process_request(None, None)
        self.start_server(self.server)
        self.assertEqual(self.drain_status(), 204)

    @staticmethod
    def disconnected_client_handler(backend_port):
        class DisconnectedClientHandler(make_handler(backend_port)):
            def _write_response_body(self, body):
                # This fixture deliberately closes its client before the response.
                with contextlib.suppress(BrokenPipeError):
                    super()._write_response_body(body)

        return DisconnectedClientHandler

    def test_disconnected_client_response_write_quiets_broken_pipe(self):
        handler = object.__new__(self.disconnected_client_handler(0))
        handler.wfile = unittest.mock.Mock()
        handler.wfile.write.side_effect = BrokenPipeError(errno.EPIPE, "fixture disconnect")
        handler._write_response_body(b"")
        handler.wfile.write.assert_called_once_with(b"")

    def test_disconnected_client_response_write_preserves_unrelated_errors(self):
        handler = object.__new__(self.disconnected_client_handler(0))
        handler.wfile = unittest.mock.Mock()
        for error in (OSError(errno.EIO, "fixture I/O error"), RuntimeError("fixture error")):
            with self.subTest(error=error):
                handler.wfile.write.side_effect = error
                with self.assertRaises(type(error)) as caught:
                    handler._write_response_body(b"")
                self.assertIs(caught.exception, error)

    def test_ordinary_response_write_preserves_broken_pipe(self):
        handler = object.__new__(make_handler(0))
        handler.wfile = unittest.mock.Mock()
        error = BrokenPipeError(errno.EPIPE, "ordinary disconnect")
        handler.wfile.write.side_effect = error
        with self.assertRaises(BrokenPipeError) as caught:
            handler._write_response_body(b"")
        self.assertIs(caught.exception, error)

    def test_drain_waits_for_disconnected_clients_evidence(self):
        received = threading.Event()
        release = threading.Event()
        control_checked = threading.Event()
        observed = []

        class Backend(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                received.set()
                if release.wait(3):
                    self.send_response(204)
                    self.end_headers()

            def log_message(self, format, *args):
                pass

        backend = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Backend)
        self.addCleanup(backend.server_close)
        self.start_server(backend)
        server = self.server
        with unittest.mock.patch.dict(os.environ, {"BZR_FUNC_REDHAT_MODE": "bearer-auth"}):
            server.RequestHandlerClass = self.disconnected_client_handler(backend.server_port)
        service_actions = server.service_actions

        def observe_control():
            waiter = server.pending_drain
            service_actions()
            if waiter is not None:
                observed.append(waiter)
                control_checked.set()

        with unittest.mock.patch.object(server, "service_actions", observe_control), \
                unittest.mock.patch.object(sys.modules[__name__], "emit_auth_evidence") as evidence:
            self.start_server(server)
            try:
                address = ("127.0.0.1", server.server_port)
                with socket.create_connection(address, timeout=2) as client:
                    client.sendall(
                        b"GET /rest/version HTTP/1.1\r\nHost: localhost\r\n"
                        b"Connection: close\r\nX-BUGZILLA-API-KEY: probe\r\n\r\n"
                    )
                    self.assertTrue(received.wait(2))
                results = []
                drain = threading.Thread(
                    target=lambda: results.append(self.drain_status()), daemon=True
                )
                drain.start()
                try:
                    self.assertTrue(control_checked.wait(2))
                    self.assertFalse(observed[0].done.is_set())
                    evidence.assert_not_called()
                finally:
                    release.set()
                    drain.join(3)
                self.assertEqual(results, [204])
                evidence.assert_called_once_with("header")
                self.assertEqual(self.drain_status(), 204)
            finally:
                release.set()


def main():
    if sys.argv[1:] == ["--self-test"]:
        suite = unittest.defaultTestLoader.loadTestsFromModule(sys.modules[__name__])
        return 0 if unittest.TextTestRunner(verbosity=2).run(suite).wasSuccessful() else 1
    options = sys.argv[3:]
    if len(sys.argv) < 3 or options not in ([], ["--drain-auth"]):
        sys.stderr.write(
            "usage: redhat-shape-proxy.py <listen_port> <backend_port> [--drain-auth]\n"
        )
        return 2
    server_type = DrainServer if options else ProxyServer
    server = server_type(("127.0.0.1", int(sys.argv[1])), make_handler(int(sys.argv[2])))

    def stop_server(_signum, _frame):
        raise KeyboardInterrupt

    signal.signal(signal.SIGTERM, stop_server)
    print(f"BZR_PROXY_READY {server.server_port}", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    return 0


if __name__ == "__main__":
    sys.exit(main())
