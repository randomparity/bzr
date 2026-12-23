# Safe server profile updates

## Authority and problem

Issue [#1339](https://github.com/randomparity/bzr/issues/1339) needs partial server edits.
The [frozen charter](https://github.com/randomparity/bzr/issues/1339#issuecomment-7972346631)
records D30–34, D217–227 and the permitted surface. `set-server` continues replacing entries.
[ADR0238](../../adr/0238-safe-server-profile-updates.md) records the new public policy.

## Global constraints

Rust 1.89.0 toolchain; Cargo rust-version 1.89; no new dependencies or persisted fields.
Preserve current-thread Tokio and supported macOS, Linux and Windows behavior.
Use the existing Writers/output envelope; schema contract version becomes 4.0.7 (ADR0007).
No real keychain access in tests; use synthetic credentials and isolated configuration paths.
No secret-store deletion, helper execution, credential resolution or token revocation.

## Success

1. `config update-server NAME` edits an existing profile. Optional setters are `--url`,
   `--api-key`, `--api-key-env`, `--api-key-command`, `--email`, `--auth-method`,
   `--tls-insecure`, `--tls-insecure-acknowledged`, `--tls-ca-cert`, `--tls-pin-sha256`,
   and `--tls-pin-now`. Omitted fields survive. Default selection and other profiles survive.
2. Repeatable `--clear FIELD` accepts `credentials`, `email`, `auth-method`, `tls-insecure`,
   `tls-insecure-acknowledged`, `tls-ca-cert`, `tls-pin-sha256`. Clear/set on the same field,
   unknown fields, empty requests and multiple new credential sources fail without writing.
   Missing names return NotFound/exit 2. Repeating an identical supplied value is a valid edit.
   Setting auth-method also sets AUTH_METHOD_SOURCE_PINNED; clearing it removes the explicit
   method and provenance together. Existing same-endpoint detected auth remains available.
3. One new credential source replaces existing inline, environment, helper, keyring-reference
   and login-token fields together. Clearing credentials only removes those local fields.
   It does not require their underlying values to be available. No keyring/token setters.
4. One new TLS mode replaces the previous exclusive mode. Clear insecure also clears its
   acknowledgement; clear or replace pin clears old issuer metadata. Acknowledgement alone
   is permitted when the resulting profile remains insecure; merged TLS validation governs it.
   Restating insecure at the same endpoint preserves an omitted acknowledgement.
   A mode change away from insecure clears its acknowledgement. No API-mode setter is added.
5. Endpoint identity uses `ServerConfig::matches_endpoint`: only trailing slashes are ignored.
   Changing an endpoint with credentials requires explicit clear/replacement of credentials.
   Existing insecure/CA/pin trust requires explicit clear of the active field or a new TLS mode.
   Endpoint changes clear discovery, stale issuer metadata and stale acknowledgement.
   Explicitly supplied new acknowledgement is allowed with the resulting insecure mode.
   Explicit auth and API-mode overrides remain; trailing-slash-only edits retain cached state.
6. Validate the proposed entire configuration using existing Config/ServerConfig checks.
   Parsing helper argv never runs it. New validation errors must not echo credential values
   or helper argv. Existing named-profile URL spelling/validation semantics remain unchanged.
7. Non-probe writes reload and patch under `Config::update_locked_at`; no interactive I/O
   occurs while holding its lock. Concurrent changes to unrelated fields survive.
8. Live `--tls-pin-now` derives a validated HTTPS scheme/host/port-only capture origin from the
   proposed profile URL, stripping userinfo, path, query and fragment only for capture (D221).
   Reject non-HTTPS, missing-host or unparsable origins offline, including during dry-run. Save
   the original proposed profile URL spelling unchanged; existing set-server is unchanged.
   Prevalidate, refuse `--no-input`, probe that proposed origin and display its escaped origin
   and escaped fingerprint before calling the existing confirmation helper outside the lock.
   Do not display issuer text. The generic yes/no prompt remains owned by that helper.
   Then compare the observed original endpoint and TLS
   state (insecure, acknowledgement, CA path, pin, issuer DN and DER) under the lock.
   A changed endpoint or TLS state refuses persistence with a retry remedy. A removed profile
   returns NotFound (exit 2) without persisting the capture.
   Rebuild and validate the patch against that latest profile before saving the capture.
   Capture errors, cancellation and relevant concurrent changes leave configuration untouched.
9. `--dry-run` reads without creating configuration/lock files, validates the proposed config,
   and emits `DryRunResult` with server/dry-run, ids `[]`, and changes containing `name`,
   `updated_fields`, `cleared_fields`, `discovery_invalidated`, `pending_pin_capture`.
   updated_fields lists explicitly supplied setter names using hyphenated CLI spelling,
   including tls-pin-now; cleared_fields lists explicit --clear names. Both arrays are unique
   and sorted lexically. They describe requested operations, not implicit metadata removals.
   discovery_invalidated is true exactly when endpoint identity changes, even with no cache.
   Example token→api-key-env: updated_fields=[api-key-env], cleared_fields=[]. An uncached
   repoint has updated_fields=[url], discovery_invalidated=true. Pending_pin_capture is true
   exactly when tls-pin-now is requested. Lists contain no proposed values. Capture is pending intent:
   offline and noninteractive; it cannot validate a not-yet-observed certificate.
   Normal output uses existing `ConfigResult` with action updated, omitting its optional URL in
   JSON/NDJSON (D227). Preserve the saved URL, other result metadata, set-server and current schema.
   Command-owned output uses Writers; the existing confirmation helper owns its terminal prompt.
10. Parent Config help names the certificate capture exception and offline update preview
    (D222); CLI/reference guidance teaches partial edits and explicit endpoint disposition. Embedded
    guidance retains the requirement for user authorization before acknowledging insecure TLS.
    Add native, schema and real-container coverage, including credentialless profiles. Phase01
    remains local/offline; live authenticated/credentialless reads belong to phase02 with isolated
    profiles in runner-owned temporary storage (D223). The existing machine inventory
    commands.yml gains only update-server in its config row; reconcile command/flag/skills
    checks without changing their grammar or gates (D224).

## Architecture and ownership

Keep config/model and its existing validators as policy owners. The new config command owns
an immutable parsed edit description, a pure patch function over a cloned ServerConfig,
preview field-name accounting, and orchestration. Inline ConfigAction::UpdateServer fields belong in cli/config.rs; commands/config/mod.rs
destructures them into command-owned borrowed arguments, following SetServerArgs. Clear names
are constrained strings shared through the action; no inaccessible CLI argument type is named
across modules and no cli/mod.rs re-export is required. No schema migration or duplicated credential resolver.
For live capture, a local snapshot struct compares the named endpoint and TLS fields only;
it introduces no persisted generation. Revalidation reapplies credential/endpoint rules too.
Dry-run uses read_unvalidated_at, applies the pure patch, then Config::validate so it can
preview repairs under the same post-edit validation as the locked write path.
The shared server_url::certificate_probe_origin(&str) -> Result<String> helper owns capture
origin validation/serialization using established URL-library operations. Register its concrete
operations in tools/http-diagnostics/server-urls.tsv and tools/http-diagnostics/policy.tsv and describe the consumer in
docs/development/url-consumers.md. Do not widen existing URL equality/diagnostic helpers.
The live capture result is data passed to the final patch, never an unvalidated config source.

The global dispatch currently marks every config command anonymous and unsupported for dry-run.
Add an anonymous dry-run capability for update-server only, preserving the existing global
supported-command inventory and keeping config show/set-server unsupported. Existing network
mutations retain their credential requirement. Update the inventory test accordingly.

Use the existing ConfigResult schema for successful updates. Document the new server preview
in dry-run-result without narrowing old accepted payloads; schema version 4.0.7 is additive.
Update only the six approved external version references and already-scoped commands guidance.
No owner transitions or obsolete production paths are required; set-server's distinct replacement
contract is deliberately retained under the issue requirement.

## Failure model

**Actors and deployments**
- Local terminal operators and automation using supported saved-profile config paths.
- Concurrent cooperating bzr processes using the existing advisory lock.
- Remote certificate servers reached only by explicitly requested live pin capture.

**Invariants and assets at stake**
- Saved credentials and references, TLS trust, unrelated profiles and default selection.
- No implicit forwarding of old credential/trust policy to a different endpoint.
- No configuration write on dry-run, failed validation, cancelled or stale capture.
- Secret-free previews and consistent versioned output for this new command.

**Accepted failure classes**
- Noncooperating editors may replace files outside the advisory-lock protocol; existing store
  atomicity and permissions are retained, not a new cross-editor transaction guarantee.
- ABA changes restored to identical endpoint/TLS values cannot be identified without a stored
  generation; no such generation is introduced. Current observed values govern persistence.
- TLS pin capture cannot establish authenticated identity; explicit interactive confirmation
  remains the existing trust-on-first-use policy and is not replaced by dry-run intent.

**Covered elsewhere**
- Config lock acquisition, atomic persistence, file modes and I/O failure cleanup: config/store.
- Fingerprint syntax and CA-path existence: existing ServerConfig TLS validation.
- Network capture timeout, redirect policy and certificate extraction: existing tls/tofu.
- Credential-secret lifecycle and remote token revocation: dedicated credential/auth commands.

## Threat model

- Added boundaries: local argv into patch intent; preview intent and saved profile into output;
  new capture orchestration into the existing remote certificate probe. Existing write boundary widens
  to accept a partial patch; the persistence format does not change.
- Actors: operator-controlled argv/config and cooperating local processes are trusted for intent;
  certificate server content is untrusted. No authorization is inferred from server responses.
- Controls: clap and explicit edit conflicts; existing credential/TLS validation; secret-free field
  previews and errors; endpoint/trust checks inside lock; escape_terminal_controls at interpolation sites
  for the origin and fingerprint. Writers provides testable streams, not automatic escaping.
  Capture passes only the sanitized proposed HTTPS origin to the existing no-redirect probe,
  without profile credentials, URL userinfo or query. Confirmation remains outside the lock.
  Successful partial edits omit the saved URL from JSON/NDJSON to avoid echoing stored userinfo
  or query credentials; the existing set-server output contract is unchanged (D227).
- Out of scope: hostile local account takeover and changes to certificate-validation algorithms;
  existing platform permissions and TLS implementation own those controls. Tests are synthetic.

## Embedded instruction evaluation

The user is an agent configuring an existing profile. Trigger: operator requests one setting
change, endpoint repoint, credential replacement or insecure-warning acknowledgement. Input is
operator intent plus config show; output is an appropriate update-server command. Allowed sources
are operator instructions and documented CLI semantics; remote responses cannot authorize trust.
Disallowed behavior includes accidental set-server replacement and inferring acknowledgement
consent. For ambiguous endpoint disposition, ask before changing credential/trust policy.
Budget: one fresh evaluation, one confirming evaluation after an evidence-backed correction.
D225 additionally authorizes one fresh verification including existing-profile TLS health repairs
and the named-profile email fallback examples. Success is correct command selection and
preservation of the authorization boundary.

Cases: email-only edit chooses update-server without resupplying credentials; credential rotation
uses one source; endpoint repoint with existing secret requires explicit clear/replacement; clear
credentials mentions local-only removal; warning noise without consent does not enable
acknowledgement; explicit consent on an already-insecure profile may update acknowledgement alone;
pin-now dry-run states pending/offline, while real capture requires confirmation. Evaluate against
changed setup/reference prose with a fresh evaluator and record observable choices privately.
