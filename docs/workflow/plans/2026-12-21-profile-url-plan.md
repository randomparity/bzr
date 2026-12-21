# Shared profile URL implementation plan

BASE_BRANCH: main (`bfb7d6adc7d65fadd41dfafe4604b3dd9594bb89`).
Expected implementation size: 700–1000 changed lines (L).
Basis: shared helpers/tests/JSON 300–450, consumer migration/regressions 250–350,
functional phases/inventory 150–200. Fixed design denominator remains 1000.
One Cast implementation unit: helpers and caller migrations are tightly coupled.
Guardrails: make check-commit; make lint; release build; supported functional matrix.
No deferred findings. Branch feat/profile-url-1427, #1427.

## Task 1: Shared mechanics and contract cases (C1–C4)

Files: src/server_url.rs, src/server_url_tests.rs,
tests/fixtures/server_urls.json. Existing rest/xmlrpc behavior stays intact.

Interfaces (crate-private):
```rust
fn hostname(base: &str) -> Option<String>;
fn endpoint_key(base: &str) -> &str;
fn same_endpoint(left: &str, right: &str) -> bool;
fn inline_web_base(base: &str) -> Option<url::Url>;
fn bug_web_url(base: &str, id: &str) -> String;
fn scheme(base: &str) -> Option<String>;
```
These operations are consumed by task 2. Add their complete bodies:
```rust
pub(crate) fn hostname(base: &str) -> Option<String> {
    url::Url::parse(base).ok()?.host_str().map(str::to_owned)
}
pub(crate) fn endpoint_key(base: &str) -> &str {
    base.trim_end_matches('/')
}
pub(crate) fn same_endpoint(left: &str, right: &str) -> bool {
    endpoint_key(left) == endpoint_key(right)
}
pub(crate) fn inline_web_base(base: &str) -> Option<url::Url> {
    url::Url::parse(base).ok().filter(|url| {
        (url.scheme() == "http" || url.scheme() == "https")
            && url.host_str().is_some()
            && url.query().is_none()
            && url.fragment().is_none()
    })
}
pub(crate) fn bug_web_url(base: &str, id: &str) -> String {
    format!("{}/show_bug.cgi?id={}", endpoint_key(base), encode_path(id))
}
pub(crate) fn scheme(base: &str) -> Option<String> {
    url::Url::parse(base).ok().map(|url| url.scheme().to_owned())
}
```

Verification inventory:
- C1 Mode: focused-test. server_url_tests::server_url_profile_cases checks
  JSON hostname expectations including invalid/hostless, IPv6, port, subpath,
  uppercase/default-port and whitespace inputs. Red: absent hostname function;
  green: make test-one T=server_url_profile_cases.
- C2 Mode: focused-test. server_url_tests::server_url_endpoint_cases checks
  exact keys and pairs differing in scheme, port, case, escapes, query/fragment,
  slash count and invalid strings. Red: absent helpers; green:
  make test-one T=server_url_endpoint_cases. Mutation: normalize endpoints by
  parsing; demonstrate spelling/default-port equality regression, then restore.
- C3 Mode: focused-test. server_url_tests::server_url_web_cases checks inline
  validity/serialization independently of raw named link results and alias values.
  Red: absent helpers; green: make test-one T=server_url_web_cases.
  Mutation: normalize named base before joining; observe test failure, restore.
- C4 Mode: focused-test. server_url_tests::server_url_scheme_cases checks HTTP,
  HTTPS, hostless and invalid input preserving Option behavior. Red: absent scheme;
  green: make test-one T=server_url_scheme_cases.

Add test cases before bodies, observe the named missing-symbol failure. Implement
bodies above; run focused tests. Add explicit JSON fields/arrays without changing
existing request/identifier expectations; existing Deserialize ignores new fields.
Keep test modules as siblings and omit inline modules. No fixture credentials.

## Task 2: Migrate callers and prove compatibility (C1–C4)

Files and complete replacement expressions:
- src/config/model.rs server_name_for_hostname filter_map:
  `let host = crate::server_url::hostname(&server.url)?;`
  `(host == hostname).then_some(name.as_str())`. Preserve lexical min tie break.
- src/config/discovery.rs: delete normalized_endpoint; import
  `use crate::server_url::endpoint_key as normalized_endpoint;` for each existing
  key/serialization use; matches_endpoint uses same_endpoint(&self.url, endpoint).
- src/commands/runtime/shared/connection/target.rs pin-write filter:
  `server.matches_endpoint(&self.url)`. extract_hostname body:
  `crate::server_url::hostname(url).unwrap_or_else(|| url.to_owned())`.
- src/commands/auth.rs captured-endpoint guard:
  `if !server.matches_endpoint(client.base_url()) {`.
- src/commands/bug/search.rs active_host:
  `let active_host = crate::server_url::hostname(base_url);`.
- src/commands/config/import_bugzillarc.rs profile-name host:
  `let host = crate::server_url::hostname(url).unwrap_or_else(|| "imported".into());`.
- src/bugzilla_auth.rs uses_red_hat_bearer_auth body:
  `crate::server_url::hostname(base_url)` followed by the existing
  `.is_some_and(|host| host.eq_ignore_ascii_case(RED_HAT_BUGZILLA_HOST))`.
- src/commands/runtime/shared/connection/tls_trust.rs final eligibility expression:
  `crate::server_url::scheme(url).is_none_or(|scheme| scheme != "http")`.
- src/commands/bug/view.rs import shared bug_web_url; delete local builder and
  percent_encoding import. parse_inline_web_base starts with
  `crate::server_url::inline_web_base(base).ok_or_else(|| {` and preserves its
  existing complete BzrError::input_field body/text/field.
- docs/development/url-consumers.md records these owners and retained exact raw
  cache/import identity, keyring/migration raw reporting reads, parsed import
  grammar/host access, raw display.
- tests/functional/phases/08-bugs.sh extends local web checks with named raw vs
  inline parsed spelling, aliases, port/IPv6/subpath and isolated absent key env.

Verification inventory:
- C1 caller routing Mode: focused-test. src/config/model_tests.rs adds shared
  fixture hostname selection with path/port duplicates, lexical alias tie-break
  and invalid host; expected red under controlled helper mutation; green:
  make test-one T=server_name_for_hostname. Existing search/import/auth suites
  ensure their errors and policy remain unchanged (make test-one T=from_url,
  make test-one T=import_bugzillarc, make test-one T=bearer).
  Extend matching_existing_url_updates_its_existing_alias with a slash-only
  negative case; it must select the hostname-derived new name rather than reuse
  the alias. Source-check untouched raw command-cache URL handoff at
  src/credentials/mod.rs:62–63 and equality at src/credentials/command.rs:51.
- C2 caller state Mode: focused-test. Existing discovery/connection/auth tests
  cover repoint rejection and slash acceptance. Add fixture-driven profile endpoint
  matches to model_tests; expected red for wrong shared normalization; green:
  make test-one T=endpoint. Preserve keyring/migrate/credential-cache code.
- C3 caller links Mode: focused-test. Existing view web tests cover malformed
  inline inputs and credential bypass; add raw named/serialized inline shared
  cases, with wrong helper normalization failing; green: make test-one T=web.
- C4 trust eligibility Mode: focused-test. Existing tls_trust_tests table plus
  invalid/plain-HTTP cases; wrong scheme helper must fail; green:
  make test-one T=cached_probe_can_decide_trust.
- Inventory prose Mode: task-test-not-applicable. No executable consumer checks
  inventory wording; verify factual mapping by source review, no prose assertion.

Run focused checks while migrating, then make check-commit and make lint once
assembled; hooks remain active. Build release at committed candidate and run
functional-test-bz50, -bz52 and -bz53 sequentially using assigned immutable images,
recording commit/digest and ensuring harness container cleanup after each. Scope
contains no user-visible behavior change: extended live cases protect compatibility.
Commit logical work only after green required checks. Rollback uses git restore
for this task's uncommitted changes or revert for its commits; no profile migration
or data cleanup is needed. Leave branch/worktree for author handoff, never merge.
