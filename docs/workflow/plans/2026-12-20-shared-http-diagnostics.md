# Implement shared credential declarations and typed HTTP diagnostics

Goal: implement C1–C3 from the approved #1413 specification.
Architecture: bugzilla_auth owns credential declarations and redaction scanning;
http owns safe diagnostic values; REST/XML-RPC callers migrate their diagnostic
boundaries. Public errors retain their storage and dispatch capture lifetime.
Tech stack: existing Rust, reqwest, tracing, Tokio, wiremock and Bash harness.
Expected implementation size: 450–850 changed lines (L) — declaration/wrapper additions, direct callers and synthetic tests/phase coverage.

## Global Constraints

Rust/Cargo 1.89.0 MSRV and pinned toolchain. Current-thread Tokio runtime; no spawn.
No new dependencies. Release targets: x86_64/aarch64/powerpc64le/s390x Linux,
aarch64 macOS, x86_64/aarch64 Windows. Public interfaces, config, schemas, output,
exit codes and ADR0180 lifetime remain unchanged. Synthetic fixture values only;
no native keychain or actual operator credentials. Gate commands run bare.

## File and ownership map

- src/bugzilla_auth.rs and bugzilla_auth_tests.rs: declaration-generated request
  constants/markers/test inventory replace the separate marker and field lists,
  including pre_change_redact_api_key and redaction_fragment inventories (C1).
- src/http.rs and http_tests.rs: typed URL/text constructors own the current
  sanitization, preview and single-line rendering policy (C2).
- src/error.rs and error_tests.rs: safe text consumption, same public error
  variants and chain/TLS hint handling (C2/C3).
- src/client/mod.rs, transport.rs, response.rs, auth/mod.rs,
  auth/whoami.rs, auth/valid_login.rs, resources/user.rs,
  resources/attachment.rs and corresponding sibling tests:
  migrate direct request fields and diagnostic values (C1/C2).
- src/xmlrpc/protocol/client.rs and resources/user.rs and sibling tests:
  declaration constants and typed trace/error preview consumption (C1/C2).
- src/xmlrpc/resources/server.rs and server_tests.rs: reuse shared safe prefix
  with the existing 128-byte extension name bound; preserve successful names (C2).
- tests/functional/phases/02-server-auth.sh: extend existing controlled server
  errors and anonymous path checks, no harness architecture change (C3).
- docs/adr/0227-shared-http-diagnostics.md: record cross-module ownership;
  campaign owns uncoupled index. This plan/spec are durable design records.

No obsolete untyped parallel formatters remain after callers migrate. Existing
raw format_error_chain stays for TLS classification, not as a diagnostic API.
Existing public String error fields remain for the protected public contract;
conversion from safe values is explicit for already-rendered messages. Raw
bounded HttpStatus.body remains unchanged; typed redaction applies at Display.

## One coupled implementation unit

All caller edits depend on the formatter return types and declaration constants;
execute directly as one Cast unit. Commit logical declaration and diagnostic
changes separately only when their own guards are green.

### Interfaces

Retain `redact_api_key(msg: &str) -> String` and the existing preview boundary
function/lifetime. Generate `AUTH_QUERY_PARAM`, `TOKEN_QUERY_PARAM` and
`PASSWORD_PARAM: &str` bound to the canonical CreateUserParams.password field,
`CREDENTIAL_MARKERS: &[&str]`, and test-only
`CREDENTIAL_FIELDS: &[&str]` with one declaration.

`SafeDiagnosticUrl(String)` is crate-private with private storage, Display/Debug,
`label(&'static str) -> Self`, and `as_str(&self) -> &str` (safe text only).
`safe_url(&reqwest::Url) -> SafeDiagnosticUrl` keeps the existing URL policy.
`SafeDiagnosticText(String)` is crate-private with private storage, Display/Debug,
and `as_str(&self) -> &str` (safe text only),
with no constructor taking caller-asserted safe text.
`diagnostic_text(&str) -> SafeDiagnosticText` redacts the existing grammar.
`redacted_body_excerpt(&str, usize) -> SafeDiagnosticText` cuts then redacts.
`bounded_response_preview(&str) -> String` cuts and adds ellipsis, retaining
the original raw bounded public HttpStatus storage.
`credential_safe_prefix(&str, usize) -> &str` centralizes the existing safe cut.
`single_line_body_preview(&str) -> SafeDiagnosticText` collapses the existing
newline/tab/CR characters on the bounded preview before final redaction.
`parse_body_to_value(&str, &SafeDiagnosticUrl) -> Result<serde_json::Value>`
requires a typed diagnostic URL; lower existing text APIs use `as_str()`.
`diagnostic_url(&reqwest::Response) -> SafeDiagnosticUrl` preserves static labels.

### Verification inventory

- C1 names and spellings: Mode: focused-test. In bugzilla_auth_tests.rs replace
  credential_markers_are_every_parameter_suffix_spelling with a declaration-driven
  synthetic matrix exercising all three suffixes and ordinary text; request tests
  in client/resources/user_tests.rs and xmlrpc/resources/user_tests.rs assert
  fixture password fields still arrive. In XML-RPC User.login/User.create
  mocks require the independent literal <name>password</name> and the supplied
  synthetic value; temporarily omit that member to observe request-test failure. Red observation: temporary removal of one
  emitted marker causes the corresponding synthetic case to fail. Green command:
  `make test-one T=credential_declaration`; run
  `make test-one T=login_and_logout` and `make test-one T=create_user_returns_id`
  for independent wire-name and password-member assertions.
- C1 canonical serialization: Mode: focused-test. Add
  credential_binding_rest_request_uses_canonical_password_wire_name in
  src/client/resources/user_tests.rs. Match the independent literal password
  wire member and synthetic value over wiremock; only after successful actual
  request compare serde serialization at PASSWORD_PARAM. Retain the existing
  no-password body matcher. D155 experiment: an invalid bound identifier must
  fail compilation; an independently applied serde rename in a disposable copy
  must fail this actual request test, then each restoration must pass. Stop if
  either misses. Green: `make test-one T=credential_binding_rest_request` and
  `make test-one T=create_user_returns_string_id`.
- C2 safe formatting: Mode: focused-test. Add http_tests.rs safe_diagnostic tests
  for Display/Debug, origin/path omission, static labels, text, bounded trace and
  single-line preview output. Existing boundary matrices remain active. Red
  observation: temporary return of unredacted formatter text fails synthetic
  expected output. Green: `make test-one T=safe_diagnostic`.
- C3 retry prefix: Mode: focused-test. Add
  safe_diagnostic_retry_reason_preserves_rendered_prefix in src/http_tests.rs.
  Use a builder error and synthetic active value matching the fixed request-failed
  prefix; warning keeps its original quoted prefix. Temporarily re-redact the
  entire reason to observe failure, restore, then green command
  `make test-one T=safe_diagnostic_retry_reason`.
- C2 transport integration: Mode: focused-test. Update response_tests.rs typed
  URL fixtures; extend existing REST/XML-RPC controlled mock diagnostics tests
  with declaration-derived fields and ordinary text, proving safe formatted
  output and original error categories. Red: bypass formatter in the relevant
  emitted preview and observe the fixture assertion fail. Green commands:
  `make test-one T=response`, `make test-one T=xmlrpc`.
- C3 output/lifetime/limits: Mode: focused-test. Existing http/error/dispatch
  and preview boundary tests plus real-container phase checks. Extend phase02
  with a REST/XML-RPC ordinary refusal and credentialless request using only
  synthetic input; assert useful text, same exit category and absence of fixture
  secrets. Red: temporarily disable the checked safe constructor, observe focused
  unit failure; phase run supplies server-shape evidence. Commands:
  `make test-one T=preview`, `make test-one T=dispatch`, coordinated
  `make functional-test` (all versions when allocated).
- Design/ADR prose: Mode: task-test-not-applicable. No executable consumer reads
  this prose; self-review verifies charter correspondence, not string snapshots.

### Ordered implementation and proof

1. Add declaration-driven tests and safe formatter behavior tests, run each named
   command to record first real result, then perform controlled mutations after
   implementation and restore. Fixture credentials are synthetic literal tokens.
2. Replace the independent query constants/marker list with the declaration macro;
   update direct password names in REST/XML-RPC construction; remove redundant
   field-list test. Preserve MIN_BARE_KEY_LEN and scanner/guard logic. Keep REST create_user
   serialization unchanged: bind PASSWORD_PARAM to CreateUserParams.password via
   a compile-time field reference and stringify the same identifier (D155).
   Update both logout token sites and oracle/property inventories as detailed below.
3. Add the private safe URL/text values and constructors using existing algorithms.
   Move single-line preview logic into http; migrate formatter return consumers,
   tracing fields through safe as_str(), retaining quotes and escaping. Keep
   raw bounded HttpStatus.body storage; typed redaction stays at Display. Keep
   format_error_chain, TLS classification and public error definitions intact.
4. Extend focused transport tests and existing functional phase. Update ADR0227
   with the final ownership decision; do not edit campaign-owned ADR index.
5. Run the focused green commands and controlled mutations with restoration; run
   make check-commit and make lint sequentially. Run skills-test only if embedded
   skills are affected (not expected). Request VM before real-container runs.
6. Review complete diff, required exact-head branch review, defensive static
   conformance to these controls and simplification, then author handoff workflow.

Rollback: restore only this unit's owned edits; fixture state is harness-scoped.
Do not delete other worktrees/images or move the base without root coordination.

### Implementation details for the shared declaration

Replace the three independent field constants and marker table with this macro;
leave header/bearer policy, active credential state and scanner algorithms intact.
Preserve canonical CreateUserParams serialization, including optional omission
and field order; no second private DTO or manually assembled JSON wire layout.

```rust
macro_rules! credential_fields {
    ($($constant:ident = $field:literal),+;
     $bound:ident = $model:ty, $member:ident $(,)?) => {
        $(pub(crate) const $constant: &str = $field;)+
        pub(crate) const $bound: &str = stringify!($member);
        const _: fn(&$model) = |params| {
            let _: &Option<String> = &params.$member;
        };
        const CREDENTIAL_MARKERS: &[&str] = &[
            $(concat!($field, "="), concat!($field, "%3D"), concat!($field, "%3d"),)+
            concat!(stringify!($member), "="),
            concat!(stringify!($member), "%3D"),
            concat!(stringify!($member), "%3d"),
        ];
        #[cfg(test)]
        pub(crate) const CREDENTIAL_FIELDS: &[&str] = &[$($constant),+, $bound];
    };
}
credential_fields! {
    AUTH_QUERY_PARAM = "Bugzilla_api_key",
    TOKEN_QUERY_PARAM = "Bugzilla_token";
    PASSWORD_PARAM = crate::types::user::CreateUserParams, password
}
```

Pass CREDENTIAL_MARKERS directly to longest_len and iterate `for &marker in
CREDENTIAL_MARKERS`. In direct user request sites replace password string literals
with PASSWORD_PARAM and logout token literals with TOKEN_QUERY_PARAM. In the test
oracle iterate CREDENTIAL_FIELDS; in the property generator concatenate
CREDENTIAL_MARKERS.to_vec() with its existing non-complete-marker fragments.

### Implementation details for typed safe values

The only direct initialization of safe text is the call to the existing redactor.
Safe value Debug retains String escaping. String tracing fields take as_str();
Display contexts retain Display. Do not implement From<String> or Deref.

```rust
pub(crate) struct SafeDiagnosticUrl(String);

impl SafeDiagnosticUrl {
    pub(crate) fn label(label: &'static str) -> Self {
        Self(label.to_owned())
    }
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}
impl std::fmt::Display for SafeDiagnosticUrl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, f)
    }
}
impl std::fmt::Debug for SafeDiagnosticUrl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.0, f)
    }
}
pub(crate) fn safe_url(url: &reqwest::Url) -> SafeDiagnosticUrl {
    SafeDiagnosticUrl(format!("{}{}", url.origin().ascii_serialization(), url.path()))
}

pub(crate) struct SafeDiagnosticText(String);
impl SafeDiagnosticText {
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}
impl std::fmt::Display for SafeDiagnosticText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, f)
    }
}
impl std::fmt::Debug for SafeDiagnosticText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.0, f)
    }
}
pub(crate) fn diagnostic_text(text: &str) -> SafeDiagnosticText {
    SafeDiagnosticText(crate::bugzilla_auth::redact_api_key(text))
}
pub(crate) fn redacted_body_excerpt(body: &str, max_bytes: usize) -> SafeDiagnosticText {
    diagnostic_text(credential_safe_prefix(body, max_bytes))
}
pub(crate) fn single_line_body_preview(body: &str) -> SafeDiagnosticText {
    let preview = bounded_response_preview(body);
    let collapsed: String = preview.chars().map(|c| {
        if c == '\n' || c == '\t' || c == '\r' { ' ' } else { c }
    }).collect();
    diagnostic_text(&collapsed)
}
```

Rename the existing raw diagnostic_body_preview implementation unchanged to
bounded_response_preview. Make the existing credential_safe_prefix crate-visible
for the XML-RPC extension preview; do not introduce a second truncation algorithm.
Move response format_body_preview's collapse algorithm into the constructor above
and update its callers/tests, deleting the obsolete local formatter. Keep the
original preview_char_count and serialization capture code unchanged.

In error.rs replace existing error Display redactor calls with diagnostic_text.
format_http_error still obtains the raw chain, classifies TLS and appends the same
hint; its redacted text comes from diagnostic_text(&chain).to_string(). Probe
formatting keeps `{error:#}` and replaces the attached URL with safe_url().as_str()
before diagnostic_text. Return SafeDiagnosticText and migrate its named tracing
consumers via as_str(). Retry reasons retain the existing fixed status text or
already-rendered BzrError Display result; do not scan them again. Direct parser
URL parameters take &SafeDiagnosticUrl and lower
text APIs receive url.as_str(). Static diagnostic labels use label().
