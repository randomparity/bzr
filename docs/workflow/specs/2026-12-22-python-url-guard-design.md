# Embedded Python URL conformance (#1435)

## Problem and authority

Issue #1435, operator D207 scopes and D209 "Approve the #1435 design" authorize this slice.
New independent URL operations in embedded scripts need a reviewed exception and diagnostics.
Shared examples landed in #1437, closing #1434. Rust scanning/final inventory belong to #1436.
No runtime URL, server precedence, profiles, dependency or toolchain changes are included.

## Design and success

Use Python's built-in AST; never import or execute scanned scripts. Scan .py files under
content/skills whose directory components include scripts, skipping __pycache__ and each
skill's top-level tests. Nested scripts/tests remain covered because they ship.
Finite candidates are calls named urlparse, urlsplit, urljoin, urlunparse, urlunsplit, quote,
quote_plus, unquote, unquote_plus, urlencode, parse_qsl, parse_qs; attributes hostname,
scheme, netloc, port, username, password, query; strip/lstrip/rstrip with positional '/';
and whitespace-free strings containing rest/, /rest, xmlrpc.cgi, show_bug.cgi, buglist.cgi.
Aliases imported from urllib.parse resolve file-globally. Distinct conflicting imports
involving these operations fail even across scopes; wildcard imports fail without an exception.
This is finite syntax conformance, not Python semantic analysis or vulnerability discovery.

Canonical JSON facts contain relative path, lexical function/class scope, and AST expression.
Ignore positions and ctx; include urllib operation identity for direct imported names.
Count equal facts. TSV rows carry positive ASCII count, fact, and reviewed non-placeholder reason.
New/increased counts fail at source with review remedy. Removed facts and reduced counts
fail at their TSV row with remove/reduce remedy. Bytes, complex and Ellipsis literals
have tagged JSON representations; ordinary position changes do not alter approvals.
Syntax, IO, missing source root, traversal errors and invalid UTF-8 fail with file and remedy.
Inventory mode prints unapproved candidate rows for review, never auto-approves.
Current exceptions preserve specialized collector validation/query-name classification;
shared examples continue to cover their behavior. No runtime owner changes are needed.
Hostname, lexical endpoint, origin and credential cache distinctions remain independent.

make check-server-urls depends on existing check-http-diagnostics, runs checker/tests and
CollectorTestCase.test_shared_custom_search_urls by name. lint and CI use the shared target.
Existing diagnostics' wiring assertion follows that target without importing a Rust scanner.
See [ADR 0236](../../adr/0236-python-url-conformance.md).

## Failure model

1. Actors/deployments: trusted maintainers review Python source and TSV in local lint/PR CI;
   accidental new independent URL syntax is the failure this guard addresses.
2. Invariants: approved finite syntax remains accounted for, stale approvals fail, diagnostics
   remain enabled, shared collector test runs; source is parsed without executing its contents.
3. Accepted: dynamic lookup, alias assignment/rebinding, arbitrary string construction and
   semantic equivalence outside finite syntax are not analyzed; static conformance is bounded.
   AST names may flag unrelated same-named methods/attributes; a reviewed exception is explicit.
4. Other owners: #1436 owns Rust scanning/final inventory; #1434 owns installed/live shared
   consumer proof; #1426–1428 own runtime URL changes, #1375 precedence/web, #1339 profiles.

## Threat model

Added boundaries: checkout source and TSV enter an AST/data-only local guard. Existing CI job
adds that guard, with no permission increase. Actor is a contributor proposing source edits;
reviewer and policy approval are trusted. Parse without runtime imports, exact facts/counts,
explicit imports and fail-closed decoding govern these boundaries. Failures expose relative
source paths/locations and remediation, never runtime inputs or credentials. Intentional
maintainer policy changes, arbitrary dynamic Python, compromised runner and network threats
remain outside this static conformance task; no real keychain or credential access is needed.

## Validation

Synthetic temporary trees prove approved uses, additions/count changes, stale approvals,
parser identity, aliases/wildcards, malformed policy/source, traversal/read errors and UTF-8.
Controlled red observations precede restored green checks; no real credentials are involved.
Run Python 3.13 via uv for focused lint/types/tests, plus repository python3 target compatibility.
Run canonical target, make check-commit, make lint, make skills-test, actionlint and zizmor.
Run default complete make functional-test against the allocated private bz50 image before PR.
