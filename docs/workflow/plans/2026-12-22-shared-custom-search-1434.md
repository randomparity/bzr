# Shared custom-search test implementation

Goal: prove the #1434 URL and installed-search contracts without changing runtime behavior.
Architecture: existing shared fixture feeds independent Rust/Python assertions. Existing
installed and live harnesses prove the copied/embedded consumer path.
Stack: Rust, Python standard library, Bash, jq, disposable Bugzilla containers.
Expected implementation size: 350–450 changed lines (M) — five-path candidate is 333 lines plus mismatch cases and assertions.

## Global Constraints

Rust/Cargo remain pinned to 1.89.0. Runtime behavior, dependencies, policy, and toolchains
remain unchanged. Use existing Python standard-library and Bash harnesses. Tests use
synthetic local data and disposable Bugzilla fixtures; no real keychain or credentials.

## File map and one coupled task

Modify only the five paths in the patch below. Their owners remain unchanged: fixture
examples; Rust importer assertions; Python collector assertions; installed runtime harness;
phase18d live checks. Each is necessary to the corresponding #1434 completion criterion.
There are no caller migrations, obsolete paths, or retained compatibility paths.
One Cast unit is appropriate because fixture fields and their two readers must agree.

### Interfaces

Existing parse_bugzilla_search_url(&str,&Config) -> Result<ParsedUrl> supplies hostname and
query.product. Existing validate_custom_url(value,context) returns validated URL;
validate_scope(scope,servers,index) returns normalized scope or PolicyError.
The installed collector CLI accepts --policy, --output and --analysis-timestamp.
Phase18d consumes _DA_ROOT, BZ_URL, public/test configuration and test_begin/pass/fail.

### Verification inventory

- Mode: focused-test — shared importer examples in url_parser_tests.rs and fixture.
  Red: change an importer_accepted expectation; make test-one T=shared_custom_search_examples
  must fail. Restore and the same command must pass.
- Mode: focused-test — URL and declared-name scope validation in test_collect.py.
  Red: in a temporary imported module only, bypass the names != derived_names comparison;
  the missing/wrong/extra shared cases must fail expected PolicyError assertions.
  Green: python3 -B -m unittest discover -s content/skills/bzr-dependency-analysis/tests
  -p test_collect.py. Also flip a collector_accepted field to prove base-reader assertions.
- Mode: focused-test — installed encoded path, product query and root identity.
  Red: change only the installed expected root to 2; BZR_BIN="$PWD/target/debug/bzr"
  bash agent-skills/tests/installed-runtime-test.sh must fail. Restore; same command passes.
- Mode: focused-test — phase18d public/auth roots and depth-zero known nodes.
  Red: run the exact new jq predicate on a valid-shaped collection with one identity wrong;
  it must fail. Green: controller-assigned image and BZR_BIN="$PWD/target/release/bzr"
  make functional-test-bz50, then analogous bz52 and bz53; three matrix passes expected.

### Steps

1. Apply the complete candidate patch below, reviewed as proposed test content. Add the
   declaration cases and conditional scope assertion specified after it. No other source
   from the candidate commit is authorized. Run the controlled red observations above;
   restore after each, recording the first real command results in the private ledger.
2. Run scoped green commands; make check-commit; make lint; make skills-test. Expected exit0.
   Read failures causally before corrections. Keep shared fixtures independent.
3. Commit the test change, measure implementation against the fixed denominator250.
   Preserve this reviewed plan in its commit and .agent/sdd archive; remove the newly-created
   plan after Forge and check there are no dangling links. Spec remains durable.
4. Build release from the retired-plan commit. Record binary version and immutable HEAD.
   Run the image-pinned matrix sequentially; check image digests and HEAD before/after and
   absence of this checkout's container after each. Release controller VM ownership.
5. Run independent branch review, security conformance review when triggered, and dispel.
   Commit defensible review fixes separately and obtain exact-head review coverage.
   Publish only after native guards, full hook and CI pass. Leave branch for author handoff.

Rollback: restore only test mutations from their saved bytes. Temporary installed fixture
server is shutdown/joined/closed by finally; shell trap cleans its temporary project.
Functional fixtures remain confined to the disposable containers and normal harness cleanup.

### Complete candidate patch

```diff
diff --git a/agent-skills/tests/installed-runtime-test.sh b/agent-skills/tests/installed-runtime-test.sh
index a5c62e1f..c0dd05a8 100644
--- a/agent-skills/tests/installed-runtime-test.sh
+++ b/agent-skills/tests/installed-runtime-test.sh
@@ -57,7 +57,7 @@ grep -F '```text' "$WORK/report.md" >/dev/null
 grep -F 'Installed &lt;runtime&gt;' "$WORK/graph.mmd" >/dev/null
 
 # Exercise the copied CLI projection; only the HTTP boundary is mocked.
-python3 - "$WORK/bzr" "$WORK/projection.toml" "$weekly" <<'PYTHON'
+python3 -I - "$WORK/bzr" "$WORK/projection.toml" "$weekly" <<'PYTHON'
 import json
 import subprocess
 import sys
@@ -531,3 +531,72 @@ text=$'\n=value'
 bash "$TEST_ROOT/reporting-input-test.sh" "$weekly"
 bash "$TEST_ROOT/reporting-review-test.sh" "$weekly"
 printf 'installed-runtime: dependency pipeline and weekly validation passed outside checkout\n'
+
+# The installed helper must not borrow fixtures from the source checkout.
+python3 -I - "$WORK/bzr" "$dependency" "$WORK" <<'PYTHON'
+import json
+import os
+from pathlib import Path
+import subprocess
+import sys
+import threading
+from http.server import BaseHTTPRequestHandler, HTTPServer
+from urllib.parse import parse_qs, urlsplit
+
+binary, scripts, work = sys.argv[1:]
+requests = []
+class Handler(BaseHTTPRequestHandler):
+    def do_GET(self):
+        url = urlsplit(self.path)
+        requests.append((url.path, parse_qs(url.query)))
+        if url.path == "/bz%20one/rest/version":
+            data = {"version": "5.2"}
+        elif url.path == "/bz%20one/rest/bug":
+            offset = int(parse_qs(url.query).get("offset", ["0"])[0])
+            data = {"bugs": [{"id": 1}] if offset == 0 else []}
+        elif url.path == "/bz%20one/rest/bug/1":
+            data = {"bugs": [{"id":1, "summary":"Installed search", "status":"NEW",
+                "resolution":"", "assigned_to":"owner@example.test",
+                "last_change_time":"2026-08-27T12:00:00Z", "blocks":[], "depends_on":[]}]}
+        else:
+            self.send_error(500, "unexpected fixture path")
+            return
+        payload = json.dumps(data).encode()
+        self.send_response(200)
+        self.send_header("Content-Type", "application/json")
+        self.send_header("Content-Length", str(len(payload)))
+        self.end_headers()
+        self.wfile.write(payload)
+    def log_message(self, format, *args):
+        pass
+
+server = HTTPServer(("127.0.0.1", 0), Handler)
+thread = threading.Thread(target=server.serve_forever, daemon=True)
+thread.start()
+try:
+    config = Path(work) / "custom.toml"
+    base = f"http://127.0.0.1:{server.server_port}/bz%20one"
+    config.write_text(f'default_server="fixture"\n[servers.fixture]\nurl="{base}"\napi_mode="rest"\n', encoding="utf-8")
+    policy = json.loads((Path(work) / "policy.json").read_text(encoding="utf-8"))
+    policy.update(bzr=binary, servers=["fixture"], scopes=[{"kind":"custom-search",
+        "server":"fixture", "url":base + "/buglist.cgi?product=One%20Two",
+        "parameter_names":["product"]}])
+    policy_path = Path(work) / "custom.policy.json"
+    policy_path.write_text(json.dumps(policy), encoding="utf-8")
+    output = Path(work) / "custom.collection.json"
+    environment = os.environ.copy()
+    environment["BZR_CONFIG"] = str(config)
+    subprocess.run([sys.executable, "-E", "-s", str(Path(scripts) / "collect.py"), "--policy",
+        str(policy_path), "--output", str(output), "--analysis-timestamp", "2026-08-28T12:00:00Z"],
+        check=True, env=environment, timeout=60)
+    result = json.loads(output.read_text(encoding="utf-8"))
+    assert result["status"] == "complete", result
+    assert [(r["server"], r["id"]) for r in result["roots"]] == [("fixture", 1)]
+    assert any(path == "/bz%20one/rest/bug/1" for path, _ in requests), requests
+    search = [query for path, query in requests if path == "/bz%20one/rest/bug"]
+    assert search and all(query.get("product") == ["One Two"] for query in search), requests
+finally:
+    server.shutdown()
+    thread.join()
+    server.server_close()
+PYTHON
diff --git a/content/skills/bzr-dependency-analysis/tests/test_collect.py b/content/skills/bzr-dependency-analysis/tests/test_collect.py
index c44669dd..6d8de0ec 100644
--- a/content/skills/bzr-dependency-analysis/tests/test_collect.py
+++ b/content/skills/bzr-dependency-analysis/tests/test_collect.py
@@ -373,6 +373,42 @@ class CollectorTestCase(unittest.TestCase):
         )
         self.assertNotIn(b"token=secret", first)
 
+    def test_shared_custom_search_urls(self):
+        shared = SKILL_ROOT.parents[2] / "tests/fixtures/server_urls.json"
+        fixture = json.loads(shared.read_text(encoding="utf-8"))
+        for case in fixture["bases"]:
+            if "embedded_accepted" not in case:
+                self.assertIn("embedded_skip_reason", case)
+                continue
+            with self.subTest(base=case["base"]):
+                self.assertIsInstance(case["embedded_accepted"], bool)
+                if case["embedded_accepted"]:
+                    self.assertEqual(
+                        COLLECTOR.validate_custom_url(case["base"], "scope"), case["base"]
+                    )
+                else:
+                    with self.assertRaises(COLLECTOR.PolicyError):
+                        COLLECTOR.validate_custom_url(case["base"], "scope")
+        for case in fixture["custom_search"]:
+            with self.subTest(url=case["url"]):
+                if case["collector_accepted"]:
+                    self.assertEqual(
+                        COLLECTOR.validate_custom_url(case["url"], "scope"), case["url"]
+                    )
+                    validated = COLLECTOR.validate_scope(
+                        {
+                            "kind": "custom-search",
+                            "server": "primary",
+                            "url": case["url"],
+                            "parameter_names": case["parameter_names"],
+                        },
+                        ["primary"], 0,
+                    )
+                    self.assertEqual(validated["url"], case["url"])
+                else:
+                    with self.assertRaises(COLLECTOR.PolicyError):
+                        COLLECTOR.validate_custom_url(case["url"], "scope")
+
     def test_custom_search_credentials_are_rejected_without_disclosure(self):
         secret = "DoNotExposeThisValue"
         urls = (
diff --git a/src/commands/runtime/input/url_parser_tests.rs b/src/commands/runtime/input/url_parser_tests.rs
index 102b8656..0e80007f 100644
--- a/src/commands/runtime/input/url_parser_tests.rs
+++ b/src/commands/runtime/input/url_parser_tests.rs
@@ -529,3 +529,24 @@ fn environment_server_search_parsing_defers_destination_and_retains_metadata() {
     assert!(!parsed.query.source_url.unwrap().contains("synthetic"));
     assert!(parse_bugzilla_url(url, &empty_config()).is_err());
 }
+
+#[test]
+fn shared_custom_search_examples_preserve_specialized_inputs() {
+    let fixture: serde_json::Value =
+        serde_json::from_str(include_str!("../../../../tests/fixtures/server_urls.json")).unwrap();
+    for case in fixture["custom_search"].as_array().unwrap() {
+        let parsed = parse_bugzilla_search_url(case["url"].as_str().unwrap(), &empty_config());
+        assert_eq!(
+            parsed.is_ok(),
+            case["importer_accepted"].as_bool().unwrap(),
+            "{case}"
+        );
+        if let Ok(parsed) = parsed {
+            assert_eq!(Some(parsed.hostname.as_str()), case["hostname"].as_str());
+            assert_eq!(
+                serde_json::to_value(parsed.query.product).unwrap(),
+                case["products"]
+            );
+        }
+    }
+}
diff --git a/tests/fixtures/server_urls.json b/tests/fixtures/server_urls.json
index 8d727fb6..2382edef 100644
--- a/tests/fixtures/server_urls.json
+++ b/tests/fixtures/server_urls.json
@@ -5,175 +5,206 @@
       "rest": "https://example.test/rest/bug",
       "xmlrpc": "https://example.test/xmlrpc.cgi",
       "origin": "https://example.test",
-      "display": "https://example.test/"
+      "display": "https://example.test/",
+      "embedded_accepted": true
     },
     {
       "base": "https://example.test/",
       "rest": "https://example.test/rest/bug",
-      "xmlrpc": "https://example.test/xmlrpc.cgi"
+      "xmlrpc": "https://example.test/xmlrpc.cgi",
+      "embedded_accepted": true
     },
     {
       "base": "https://example.test///",
       "rest": "https://example.test/rest/bug",
       "xmlrpc": "https://example.test/xmlrpc.cgi",
       "origin": "https://example.test",
-      "display": "https://example.test///"
+      "display": "https://example.test///",
+      "embedded_accepted": true
     },
     {
       "base": "https://example.test:8443",
       "rest": "https://example.test:8443/rest/bug",
       "xmlrpc": "https://example.test:8443/xmlrpc.cgi",
       "origin": "https://example.test:8443",
-      "display": "https://example.test:8443/"
+      "display": "https://example.test:8443/",
+      "embedded_accepted": true
     },
     {
       "base": "https://example.test:8443 ",
       "rest": null,
-      "xmlrpc": null
+      "xmlrpc": null,
+      "embedded_accepted": true
     },
     {
       "base": "https://example.test ",
       "rest": null,
-      "xmlrpc": null
+      "xmlrpc": null,
+      "embedded_accepted": true
     },
     {
       "base": "https://example.test:443 ",
       "rest": null,
-      "xmlrpc": null
+      "xmlrpc": null,
+      "embedded_accepted": true
     },
     {
       "base": "https://[::1]:8443 ",
       "rest": null,
-      "xmlrpc": null
+      "xmlrpc": null,
+      "embedded_accepted": true
     },
     {
       "base": "https://[::1]:8443/bz%20one/",
       "rest": "https://[::1]:8443/bz%20one/rest/bug",
       "xmlrpc": "https://[::1]:8443/bz%20one/xmlrpc.cgi",
       "origin": "https://[::1]:8443",
-      "display": "https://[::1]:8443/bz%20one/"
+      "display": "https://[::1]:8443/bz%20one/",
+      "embedded_accepted": true
     },
     {
       "base": "https://example.test/bz",
       "rest": "https://example.test/bz/rest/bug",
-      "xmlrpc": "https://example.test/bz/xmlrpc.cgi"
+      "xmlrpc": "https://example.test/bz/xmlrpc.cgi",
+      "embedded_accepted": true
     },
     {
       "base": "https://example.test/bz/",
       "rest": "https://example.test/bz/rest/bug",
-      "xmlrpc": "https://example.test/bz/xmlrpc.cgi"
+      "xmlrpc": "https://example.test/bz/xmlrpc.cgi",
+      "embedded_accepted": true
     },
     {
       "base": "https://example.test/bz///",
       "rest": "https://example.test/bz/rest/bug",
-      "xmlrpc": "https://example.test/bz/xmlrpc.cgi"
+      "xmlrpc": "https://example.test/bz/xmlrpc.cgi",
+      "embedded_accepted": true
     },
     {
       "base": "https://example.test/bz ",
       "rest": "https://example.test/bz%20/rest/bug",
-      "xmlrpc": "https://example.test/bz%20/xmlrpc.cgi"
+      "xmlrpc": "https://example.test/bz%20/xmlrpc.cgi",
+      "embedded_accepted": true
     },
     {
       "base": "https://example.test/bz\n",
       "rest": "https://example.test/bz/rest/bug",
-      "xmlrpc": "https://example.test/bz/xmlrpc.cgi"
+      "xmlrpc": "https://example.test/bz/xmlrpc.cgi",
+      "embedded_accepted": true
     },
     {
       "base": "https://example.test/bz\\",
       "rest": "https://example.test/bz//rest/bug",
-      "xmlrpc": "https://example.test/bz//xmlrpc.cgi"
+      "xmlrpc": "https://example.test/bz//xmlrpc.cgi",
+      "embedded_accepted": true
     },
     {
       "base": " HTTPS://EXAMPLE.TEST:443/bz ",
       "rest": "https://example.test/bz%20/rest/bug",
-      "xmlrpc": "https://example.test/bz%20/xmlrpc.cgi"
+      "xmlrpc": "https://example.test/bz%20/xmlrpc.cgi",
+      "embedded_skip_reason": "Leading-space scheme recognition differs between supported Python parsers; not a common validation case."
     },
     {
       "base": "https://example.test/bz/.",
       "rest": "https://example.test/bz/rest/bug",
-      "xmlrpc": "https://example.test/bz/xmlrpc.cgi"
+      "xmlrpc": "https://example.test/bz/xmlrpc.cgi",
+      "embedded_accepted": true
     },
     {
       "base": "https://example.test/bz/..",
       "rest": "https://example.test/rest/bug",
-      "xmlrpc": "https://example.test/xmlrpc.cgi"
+      "xmlrpc": "https://example.test/xmlrpc.cgi",
+      "embedded_accepted": true
     },
     {
       "base": "https://example.test/bz/%2e",
       "rest": "https://example.test/bz/rest/bug",
-      "xmlrpc": "https://example.test/bz/xmlrpc.cgi"
+      "xmlrpc": "https://example.test/bz/xmlrpc.cgi",
+      "embedded_accepted": true
     },
     {
       "base": "https://example.test/bz/%2e%2e",
       "rest": "https://example.test/rest/bug",
-      "xmlrpc": "https://example.test/xmlrpc.cgi"
+      "xmlrpc": "https://example.test/xmlrpc.cgi",
+      "embedded_accepted": true
     },
     {
       "base": "https://example.test/bz%2f",
       "rest": "https://example.test/bz%2f/rest/bug",
       "xmlrpc": "https://example.test/bz%2f/xmlrpc.cgi",
       "origin": "https://example.test",
-      "display": "https://example.test/bz%2f"
+      "display": "https://example.test/bz%2f",
+      "embedded_accepted": true
     },
     {
       "base": "https://example.test/bz%20one/",
       "rest": "https://example.test/bz%20one/rest/bug",
-      "xmlrpc": "https://example.test/bz%20one/xmlrpc.cgi"
+      "xmlrpc": "https://example.test/bz%20one/xmlrpc.cgi",
+      "embedded_accepted": true
     },
     {
       "base": "http:example.test/bz",
       "rest": "http://example.test/bz/rest/bug",
-      "xmlrpc": "http://example.test/bz/xmlrpc.cgi"
+      "xmlrpc": "http://example.test/bz/xmlrpc.cgi",
+      "embedded_accepted": false
     },
     {
       "base": "http://example.test:80/bz",
       "rest": "http://example.test/bz/rest/bug",
       "xmlrpc": "http://example.test/bz/xmlrpc.cgi",
       "origin": "http://example.test",
-      "display": "http://example.test/bz"
+      "display": "http://example.test/bz",
+      "embedded_accepted": true
     },
     {
       "base": "https://user:pass@example.test/bz",
       "rest": "https://user:pass@example.test/bz/rest/bug",
       "xmlrpc": "https://user:pass@example.test/bz/xmlrpc.cgi",
       "origin": "https://example.test",
-      "display": "https://example.test/bz"
+      "display": "https://example.test/bz",
+      "embedded_accepted": false
     },
     {
       "base": "https://example.test/bz?x=1",
       "rest": "https://example.test/bz?x=1/rest/bug",
       "xmlrpc": "https://example.test/bz?x=1/xmlrpc.cgi",
       "origin": "https://example.test",
-      "display": "https://example.test/bz"
+      "display": "https://example.test/bz",
+      "embedded_accepted": true
     },
     {
       "base": "https://example.test/bz#part",
       "rest": "https://example.test/bz#part/rest/bug",
       "xmlrpc": "https://example.test/bz#part/xmlrpc.cgi",
       "origin": "https://example.test",
-      "display": "https://example.test/bz"
+      "display": "https://example.test/bz",
+      "embedded_accepted": true
     },
     {
       "base": "not a url",
       "rest": null,
-      "xmlrpc": null
+      "xmlrpc": null,
+      "embedded_accepted": false
     },
     {
       "base": "file:///bz/",
       "rest": "file:///bz/rest/bug",
       "xmlrpc": "file:///bz/xmlrpc.cgi",
       "origin": "null",
-      "display": "null/bz/"
+      "display": "null/bz/",
+      "embedded_accepted": false
     },
     {
       "base": "mailto:example@test",
       "rest": "mailto:example@test/rest/bug",
-      "xmlrpc": "mailto:example@test/xmlrpc.cgi"
+      "xmlrpc": "mailto:example@test/xmlrpc.cgi",
+      "embedded_accepted": false
     },
     {
       "base": "ftp://example.test/bz/",
       "rest": "ftp://example.test/bz/rest/bug",
-      "xmlrpc": "ftp://example.test/bz/xmlrpc.cgi"
+      "xmlrpc": "ftp://example.test/bz/xmlrpc.cgi",
+      "embedded_accepted": false
     }
   ],
   "identifiers": [
@@ -466,5 +497,99 @@
       "target": "data:text/plain,a",
       "same": false
     }
+  ],
+  "custom_search": [
+    {
+      "url": "https://example.test/bz/buglist.cgi?product=One%20Two",
+      "collector_accepted": true,
+      "importer_accepted": true,
+      "hostname": "example.test",
+      "products": [
+        "One Two"
+      ],
+      "parameter_names": [
+        "product"
+      ]
+    },
+    {
+      "url": "https://example.test:8443/bz%20one/buglist.cgi?product=A&product=&product=A#part",
+      "collector_accepted": true,
+      "importer_accepted": true,
+      "hostname": "example.test",
+      "products": [
+        "A",
+        "",
+        "A"
+      ],
+      "parameter_names": [
+        "product"
+      ]
+    },
+    {
+      "url": "http://[::1]:8080/buglist.cgi?product=%C3%BC",
+      "collector_accepted": true,
+      "importer_accepted": true,
+      "hostname": "[::1]",
+      "products": [
+        "ü"
+      ],
+      "parameter_names": [
+        "product"
+      ]
+    },
+    {
+      "url": "https://example.test/other?product=A",
+      "collector_accepted": true,
+      "importer_accepted": false,
+      "hostname": "example.test",
+      "products": [],
+      "parameter_names": [
+        "product"
+      ]
+    },
+    {
+      "url": "https://user:synthetic@example.test/buglist.cgi?product=A",
+      "collector_accepted": false,
+      "importer_accepted": true,
+      "hostname": "example.test",
+      "products": [
+        "A"
+      ],
+      "parameter_names": [
+        "product"
+      ]
+    },
+    {
+      "url": "https://example.test/buglist.cgi?product=A&ToKeN=synthetic",
+      "collector_accepted": false,
+      "importer_accepted": true,
+      "hostname": "example.test",
+      "products": [
+        "A"
+      ],
+      "parameter_names": [
+        "product"
+      ]
+    },
+    {
+      "url": "not a URL",
+      "collector_accepted": false,
+      "importer_accepted": false,
+      "hostname": null,
+      "products": [],
+      "parameter_names": []
+    },
+    {
+      "url": "ftp://example.test/buglist.cgi?product=A",
+      "collector_accepted": false,
+      "importer_accepted": true,
+      "hostname": "example.test",
+      "products": [
+        "A"
+      ],
+      "parameter_names": [
+        "product"
+      ]
+    }
   ]
 }
diff --git a/tests/functional/phases/18d-dependency-analysis.sh b/tests/functional/phases/18d-dependency-analysis.sh
index a63c00dc..224835ae 100644
--- a/tests/functional/phases/18d-dependency-analysis.sh
+++ b/tests/functional/phases/18d-dependency-analysis.sh
@@ -163,6 +163,24 @@ jq -n \
     }
   }' >"$_DA_POLICY"
 
+_DA_CUSTOM_POLICY="$FUNC_CONFIG_DIR/dependency-custom-search.policy.json"
+_DA_CUSTOM_COLLECTION="$FUNC_CONFIG_DIR/dependency-custom-search.collection.json"
+jq --arg url "$BZ_URL/buglist.cgi?bug_id=$_DA_ROOT" \
+  '.scopes = [.scopes[] | {kind:"custom-search",server:.server,url:$url,parameter_names:[]}]' \
+  "$_DA_POLICY" >"$_DA_CUSTOM_POLICY"
+_DA_CUSTOM_OK=1
+python3 "$_DA_COLLECT" --policy "$_DA_CUSTOM_POLICY" --output "$_DA_CUSTOM_COLLECTION" || _DA_CUSTOM_OK=0
+test_begin "installed-custom-search-preserves-public-and-authenticated-root-identities" "installed custom search preserves public and authenticated root identities"
+if [[ $_DA_CUSTOM_OK -eq 1 ]] && jq -e --argjson root "$_DA_ROOT" \
+  '.status == "complete" and
+    ([.roots[] | [.server,.id]] | sort) == [["public",$root],["test",$root]] and
+    ([.nodes[] | select(.id == $root and .depth == 0 and .state == "known") | .server] | sort)
+      == ["public","test"]' \
+  "$_DA_CUSTOM_COLLECTION" >/dev/null; then
+  test_pass
+else
+  test_fail "installed custom search lost configured server identity or public retrieval"
+fi
 _DA_PIPELINE_OK=1
 python3 "$_DA_COLLECT" --policy "$_DA_POLICY" --output "$_DA_COLLECTION" ||
   _DA_PIPELINE_OK=0

```

### Additional declaration proof

Append these otherwise-valid URL cases to custom_search; keep independent importer fields:

```json
{"url":"https://example.test/buglist.cgi?product=A","collector_accepted":true,"collector_scope_accepted":false,"importer_accepted":true,"hostname":"example.test","products":["A"],"parameter_names":[]},
{"url":"https://example.test/buglist.cgi?product=A","collector_accepted":true,"collector_scope_accepted":false,"importer_accepted":true,"hostname":"example.test","products":["A"],"parameter_names":["component"]},
{"url":"https://example.test/buglist.cgi?product=A","collector_accepted":true,"collector_scope_accepted":false,"importer_accepted":true,"hostname":"example.test","products":["A"],"parameter_names":["component","product"]}
```

After validate_custom_url succeeds, construct scope once and branch before validate_scope:

```python
scope = {
    "kind": "custom-search", "server": "primary", "url": case["url"],
    "parameter_names": case["parameter_names"],
}
if not case.get("collector_scope_accepted", True):
    with self.assertRaisesRegex(
        COLLECTOR.PolicyError,
        "parameter_names must match the URL's allowlisted names",
    ):
        COLLECTOR.validate_scope(scope, ["primary"], 0)
    continue
validated = COLLECTOR.validate_scope(scope, ["primary"], 0)
self.assertEqual(validated["url"], case["url"])
```
