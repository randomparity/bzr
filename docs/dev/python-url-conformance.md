# Embedded Python URL conformance

Run `make check-server-urls` before changing URL operations in embedded Python scripts.
`make lint` and CI's Test Layout job call the same target. It retains the entire existing
`check-http-diagnostics` recipe, tests this guard, checks the source inventory and runs
`test_collect.CollectorTestCase.test_shared_custom_search_urls` by name.
Python uses the existing embedded-script Python 3.9 minimum and standard library only.

The guard parses `.py` files beneath `content/skills` with a `scripts` directory component.
It excludes `__pycache__` and each skill's top-level `tests`; nested `scripts/tests` ship
and remain covered. It never imports scanned scripts.

Its finite candidates are calls named `urlparse`, `urlsplit`, `urljoin`, `urlunparse`,
`urlunsplit`, `quote`, `quote_plus`, `unquote`, `unquote_plus`, `urlencode`, `parse_qsl` and
`parse_qs`; attributes `hostname`, `scheme`, `netloc`, `port`, `username`, `password` and
`query`; `strip`, `lstrip` or `rstrip` calls with positional `"/"`; and whitespace-free
strings containing `rest/`, `/rest`, `xmlrpc.cgi`, `show_bug.cgi` or `buglist.cgi`.
`urllib.parse` imported aliases carry their operation identity. Conflicting imports involving
a tracked operation fail file-globally, including across lexical scopes. Wildcard imports
from `urllib.parse` fail; use explicit imports and distinct aliases instead.

`tools/server-urls-python.tsv` stores positive occurrence count, canonical JSON fact and
reviewed responsibility, separated by tabs. A fact contains relative source path, lexical
function/class scope and AST expression. Positions and `ctx` do not affect identity; bytes,
complex and Ellipsis constants have tagged representations. Equal expressions are counted.
The collector's existing exceptions retain custom URL validation and decoded query-name
classification. They do not normalize forwarded URLs or merge hostname, lexical endpoint,
origin and credential-cache rules.

For candidate rows, run:

```sh
python3 tools/check-server-urls.py --inventory
```

Review the source and owning contract before editing individual TSV rows. Replace `REVIEW
REQUIRED` with the specialized responsibility; inventory mode does not grant approval.
New or increased operations fail at their source location with a shared-owner/review remedy.
Removed operations and decreased counts fail at their TSV row with a remove/reduce remedy.
Malformed policy, syntax, missing source root, read/traversal failures and invalid UTF-8
stop the check. Decode errors identify the affected source or policy file and require repair
of the source or restoration of the reviewed inventory.

This is syntax conformance. Dynamic lookup, alias rebinding and arbitrary string construction
outside these candidates require human review. Unrelated same-named methods or attributes
may need explicit exceptions. Rust scanning and final consumer inventory are separate work.
See [ADR 0236](../adr/0236-python-url-conformance.md) for the bounded decision.
