# Shared request URL construction

Goal: preserve Bugzilla request behavior while moving endpoint operations to one Rust owner.
Architecture: server_url owns URL path extension and exact identifier encoding. REST,
XML-RPC, auth and discovery delegate without changing public signatures or base storage.
Tech stack: Rust, url, percent-encoding, wiremock and the real-container shell harness.
Expected implementation size: 650–1000 changed lines (L) — helper and migrations 150, fixture/tests 350–600, functional/inventory 150–250

## Global Constraints

Rust MSRV 1.89.0; existing url =2.5.9 and percent-encoding =2.3.2 only.
No new dependency, public interface, persisted model, request-policy or behavior change.
Current-thread runtime; synthetic credentials only; no real keychain access.
Release targets remain x86_64-unknown-linux-gnu, aarch64-unknown-linux-gnu,
powerpc64le-unknown-linux-gnu, s390x-unknown-linux-gnu, aarch64-apple-darwin,
x86_64-pc-windows-msvc and aarch64-pc-windows-msvc.

## File map

Create src/server_url.rs and src/server_url_tests.rs: endpoint and identifier owner, tests.
Register private module in src/lib.rs. Create tests/fixtures/server_urls.json for reusable cases.
Replace client/mod.rs URL builder and move its two encoding functions without changing errors.
Change encoding imports in src/client/resources/{bug,field,product,user,group,classification,comment}.rs
and affected sibling tests. Keep request.rs/resource direct builders calling self.url unchanged.
Replace endpoint formatting in src/client/auth/{whoami,valid_login}.rs, client/version.rs and
xmlrpc/protocol/client.rs. Preserve auth/mod.rs caller normalization and base string storage.
Extend existing sibling tests or server_url_tests.rs for actual received protocol requests,
auth probes, discovery, fallback query/fragment and parse-error timing. In-crate client interfaces unchanged.
Extend tests/functional/phases/02-server-auth.sh and document consumer owners in
docs/development/url-consumers.md. Remove old encoding/endpoint implementations at those sites.
The only retained old construction is the shared D195 compatibility fallback.

## Task 1: shared request owner and complete caller migration

Interfaces:
- pub(crate) fn rest(base: &str, encoded_path: &str) -> String
- pub(crate) fn xmlrpc(base: &str) -> String
- pub(crate) fn encode_path(segment: &str) -> String
- pub(crate) fn encode_rest_identifier(identifier: &str, resource: &str) -> crate::error::Result<String>
Existing private BugzillaClient::url(&self, path: &str) -> String delegates to rest.
Existing XmlRpcClient::new and BugzillaClient::new signatures remain unchanged.

Verification inventory:
- Endpoint/wire encoding and normalizing bases: Mode: focused-test.
  Cases in server_url_tests.rs consume server_urls.json; make test-one T=server_url.
  Red: missing module/functions before implementation; controlled separator-after-parse
  mutation must fail space/backslash assertions. Green: fixture and received requests match.
- Invalid identifiers: Mode: focused-test. Existing product/user/group/classification/tag
  tests plus shared identifier cases assert same input-field values and no sent request
  for rejected identifiers; make test-one T=identifier and make test-one T=search_comment_tags.
  Empty tag search still sends its trailing-slash request (ADR0178); dots are rejected.
  Red: remove rejection and observe failure; restore.
- Protocol/auth/discovery migration: Mode: focused-test. Received-request tests under
  installation bases, methods, query values, synthetic key placement; make test-one T=server_url.
  Red: deliberately restore one root-only endpoint and observe matching path failure; restore.
- Invalid/unusual URL timing: Mode: focused-test. Constructor succeeds for existing accepted
  malformed bases; direct REST/XML-RPC sends report existing HTTP errors. Anonymous
  discovery retains its no-version XML-RPC fallback. Query/fragment URLs equal legacy
  serialized requests; a parseable ftp://EXAMPLE.test/bz fixture retains exact spelling.
  make test-one T=server_url. Red: remove shared fallback.
- Inventory/ADR narrative: Mode: task-test-not-applicable. Human-readable ownership prose
  has no executable consumer; review against source searches, not a wording snapshot.
- Real server compatibility: Mode: focused-test. Add functional IDs in phase02 for
  explicit REST/XML-RPC trailing-slash bases and anonymous version discovery.
  make functional-test (or functional-test-all when environment supplied) must pass.
  Controlled endpoint mutation is already demonstrated by the received-request tests.

Implementation:
1. Write fixtures and failing module tests first; run make test-one T=server_url,
   record compile failure due only to absent new helper. Define shared tests to compare
   against frozen explicit URLs, not output produced solely by the new implementation.
2. Implement the helper below and move existing encoding bodies unchanged:

~~~rust
fn endpoint(base: &str, suffix: &str) -> String {
    let prepared = format!("{}/", base.trim_end_matches('/'));
    if let Ok(mut url) = url::Url::parse(&prepared) {
        if (url.scheme() == "http" || url.scheme() == "https")
            && url.query().is_none()
            && url.fragment().is_none()
        {
            url.set_path(&format!("{}{suffix}", url.path()));
            return url.into();
        }
    }
    format!("{prepared}{suffix}")
}
pub(crate) fn rest(base: &str, encoded_path: &str) -> String {
    endpoint(base, &format!("rest/{}", encoded_path.trim_start_matches('/')))
}
pub(crate) fn xmlrpc(base: &str) -> String {
    endpoint(base, "xmlrpc.cgi")
}
~~~

3. Replace self.url body with crate::server_url::rest(&self.base_url, path).
   Replace whoami/valid_login/user/version endpoint formatting with
   crate::server_url::rest(base, "whoami"|"valid_login"|"user"|"version") at each named
   site, using base_url for version. XML-RPC send_call uses
   crate::server_url::xmlrpc(&self.base_url). Move encoding imports to crate::server_url.
   Add no other policy changes or caller-normalization changes.
4. Run focused tests and controlled mutations above; restore each mutation immediately.
   Record first red/green results. Add functional phase cases using existing run_bzr/
   assert helpers and synthetic fixture credentials. Inventory production URL consumers,
   distinguishing hostname, endpoint and origin semantics and explaining tool/test exceptions.
5. Run make check-commit and make lint sequentially. Run mandatory functional tier on the
   supplied environment and record tested commit/binary identity. Inspect diff and commit
   only green changes. A failing guardrail requires current causal evidence or detect-curse.
6. Perform isolated independent branch review, static control conformance pass, simplification
   and publication under quest; preserve exact-head review and all bounded budgets.
Rollback: revert the logical commit; do not change saved profiles or server state beyond
existing functional fixture cleanup. No migration is required.
