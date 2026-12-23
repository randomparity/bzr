# Bug view unknown-field documentation plan

Goal: accurately describe current bug-view projections and record the approved
next-major all-unknown include decision for issue #1380.
Architecture: keep present behavior in the existing CLI reference and future
policy in ADR 0243. The Rust dispatch, partitioning, and projection paths remain
unchanged; no caller migration or ownership transition is needed.
Tech stack: Markdown documentation; existing Rust CLI for factual validation.

Expected implementation size: 35–65 changed lines (M) — replace the eight-line CLI note with current examples and a short future-decision link

## Global Constraints

- Keep Rust 1.89.0 and the declared build target matrix unchanged.
- Add no dependency, runtime behavior, flag, schema, or embedded-skill change.
- Use only synthetic local fixture data; access no real credentials or keychain.
- Keep the ADR index campaign-owned; this repository has no coupled index gate.

## File map

- Modify `docs/bzr-cli.md`: replace its bug-view warning note; owns C1/C3/C4.
- Create `docs/adr/0243-bug-view-empty-projection-next-major.md`: future policy C2.
- Retain `docs/workflow/specs/2026-12-23-bug-view-unknown-fields-design.md`.
- This plan is transient: preserve the reviewed bytes in a commit and private
  archive; after Forge remove this newly created plan before branch review.
  Durable documents must not link to the removed plan.

## Task 1 — Document current behavior and its scheduled alignment

Interfaces: consume the unchanged `bug view` CLI flags and the JSON envelope's
`data` field, current `warn_unknown_fields` include-only warning, dynamic
`cf_*` recognition, and current zero-field exemption. Publish human-readable
examples in the existing `bzr bug view` section; no executable interface changes.

### Verification inventory

- Current stdout/stderr/status explanation (C1/C3/C4):
  Mode: task-test-not-applicable. Human explanations have no executable consumer;
  a prose search/snapshot would mirror the edit, and unchanged runtime cannot
  produce a meaningful red result for this documentation correction. Ground facts
  with isolated current-binary fixture experiments instead.
- Future decision (C2): Mode: task-test-not-applicable. The scheduled policy is
  prose for next-major maintainers, not an implemented validator or parser;
  verify its boundaries by reading issue #1380 and the approved decision.

### Steps

1. Inspect `src/commands/bug/mod.rs`, `src/commands/runtime/search/fields.rs`,
   `src/types/bug/fields.rs`, and bug-view projection source; confirm the current
   unknown include warning, zero-field exemption, and dynamic-field recognition.
2. Build the current binary with `cargo build --locked`. Use an isolated local
   synthetic REST server and private configuration to run these JSON selections:
   unknown-only; `id` plus unknown; returned `cf_example`; absent `cf_missing`;
   `--fields id --exclude-fields id`. Execute the retained private fixture recipe:
   `uv run --python 3.13 --no-project "$TMPDIR/verify-bug-view.py" "$PWD/target/debug/bzr"`.
   The recipe starts an ephemeral localhost REST server, returns one synthetic bug,
   passes an empty explicit config and an environment with no BZR credentials,
   asserts stdout/stderr/status, and shuts down its server and temp directory.
   Expected: exit 0 on successful fetch;
   unknown tokens warn once; dynamic/exclusion-only cases do not issue that warning;
   data matches the selected fields or `{}`. No real credential/keychain access.
3. Replace the existing note in `docs/bzr-cli.md` with the current example,
   explicit envelope/data distinction, exit status, exact warning, dynamic-field
   caveat, and separate next-major link. Preserve the existing output-shape list.
4. Read the reference and ADR against C1–C4 and inspect `git diff --check` plus
   `git diff --stat`. Expected: no whitespace errors; only approved Markdown paths.
5. Run `make check-commit` and `make lint`. Expected: exit 0. Inspect the diff's
   effects to establish the inert-change exemption: no compiled behavior,
   embedded skills, or functional-harness change. Commit the logical docs change.
6. Archive this complete reviewed plan privately, remove the created plan from the
   final tree, and check retained docs for dangling links. Expected: no plan link.

Acceptance: C1–C4 hold with current/future wording kept separate; no source,
schema, embedded-skill, harness, target, or dependency change. Rollback is a
normal revert of documentation commits; synthetic fixtures clean up their own
server and temporary files. No user data is created or removed.

### Retained private fixture recipe

Create this disposable script outside the checkout, with `umask 077`. It changes
no tracked harness and is retained privately for the factual experiment.

```sh
cat > "$TMPDIR/verify-bug-view.py" <<'PY'
import http.server
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading


class Fixture(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        assert not self.headers.get('X-BUGZILLA-API-KEY')
        body = {'version': '5.2'}
        if self.path.startswith('/rest/bug/12345'):
            body = {'bugs': [{'id': 12345, 'summary': 'Synthetic bug',
                              'status': 'NEW', 'cf_example': 'synthetic'}]}
        payload = json.dumps(body).encode()
        self.send_response(200)
        self.send_header('Content-Type', 'application/json')
        self.send_header('Content-Length', str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)

    def log_message(self, *_args):
        pass


server = http.server.HTTPServer(('127.0.0.1', 0), Fixture)
worker = threading.Thread(target=server.serve_forever, daemon=True)
worker.start()
cases = [
    ('unknown-only', ['--fields', 'definitely_not_a_bug_field'], {}, True),
    ('mixed', ['--fields', 'id,definitely_not_a_bug_field'], {'id': 12345}, True),
    ('dynamic-returned', ['--fields', 'cf_example'], {'cf_example': 'synthetic'}, False),
    ('dynamic-absent', ['--fields', 'cf_missing'], {}, False),
    ('empty-exclusion', ['--fields', 'id', '--exclude-fields', 'id'], {}, False),
]
try:
    with tempfile.TemporaryDirectory(prefix='q1380-fixture-', dir=os.environ['TMPDIR']) as tmp:
        config = Path(tmp) / 'config.toml'
        config.write_text('')
        environment = {key: os.environ[key] for key in ('PATH', 'TMPDIR', 'LANG') if key in os.environ}
        for name, selection, expected, warns in cases:
            command = [sys.argv[1], '--config', str(config), '--server-url',
                       f'http://127.0.0.1:{server.server_port}', '--api', 'rest',
                       '--json', 'bug', 'view', '12345', *selection]
            result = subprocess.run(command, env=environment, capture_output=True, text=True, timeout=15)
            print(json.dumps({'case': name, 'exit': result.returncode,
                              'stdout': result.stdout, 'stderr': result.stderr}))
            assert result.returncode == 0, name
            assert json.loads(result.stdout)['data'] == expected, name
            warning = 'warning: ignoring unknown field(s): definitely_not_a_bug_field\n'
            assert result.stderr == (warning if warns else ''), name
finally:
    server.shutdown()
    server.server_close()
    worker.join()
PY
uv run --python 3.13 --no-project "$TMPDIR/verify-bug-view.py" "$PWD/target/debug/bzr"
```
