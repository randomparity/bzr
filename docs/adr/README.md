# Architecture Decision Records

This directory records architecture decisions for `bzr` — choices with viable
alternatives where the rationale is worth preserving. Each ADR captures the
context, the decision, its consequences, and the alternatives considered and
rejected.

| ADR | Title | Status |
|-----|-------|--------|
| [0001](0001-cli-types-are-crate-internal.md) | clap-derived CLI types are crate-internal | Accepted |
| [0002](0002-test-config-isolation-over-env-lock.md) | Per-test config-path isolation replaces the shared env lock | Accepted |
| [0003](0003-admin-mutation-seam-excludes-component-update.md) | Admin create/update seam is linear-only and excludes component update | Accepted |
| [0004](0004-client-and-connection-module-boundaries.md) | Client and connection orchestration module boundaries | Accepted |
| [0005](0005-server-capabilities-contract.md) | `server capabilities` reports the anonymously-derivable surface | Accepted |
| [0006](0006-bug-links-isolated-fetch.md) | `bug links` uses an isolated relationship fetch | Accepted |
| [0007](0007-json-output-schema-version-envelope.md) | `--json` output is wrapped in a versioned envelope | Accepted |
| [0008](0008-bug-history-flattened-change-records.md) | `bug history` JSON emits flattened change records with correlated `comment_id` | Accepted |
| [0009](0009-whoami-connection-metadata.md) | `whoami` JSON carries connection metadata via a flatten wrapper | Accepted |
| [0010](0010-uniform-fields-projection.md) | Uniform `--fields` projection is a generic serde-key filter, not the bug enum | Accepted |
| [0011](0011-progress-ndjson-stream.md) | Structured progress stream on stderr (`--progress ndjson`) | Accepted |
| [0012](0012-compound-create-report-not-rollback.md) | Compound `bug create` reports partial failure; it does not roll back | Accepted |
| [0013](0013-skills-installer-remote-fetch.md) | Agent-skills installer fetches its payload from a GitHub tarball, unverified | Superseded |
| [0014](0014-structured-error-detail-keys.md) | Structured per-variant detail keys on the `--json` error object | Accepted |
| [0015](0015-server-errors-are-never-masked.md) | A server error is never masked by an empty result | Accepted |
| [0016](0016-thread-local-error-redaction-context.md) | Thread-local error-redaction context | Accepted, partly superseded by [ADR-0180](0180-dispatch-error-snapshot.md) |
| [0017](0017-post-release-skill-version-update-stays-inline.md) | Post-release skill version updates stay inline | Accepted |
| [0018](0018-embed-canonical-skills-in-binary.md) | Embed canonical skills and retain standalone fetch | Accepted |
| [0019](0019-quiet-by-default-unit-test-output.md) | `make test` runs quiet by default; `VERBOSE=1`/`test-verbose` restore full output | Accepted |
| [0020](0020-pages-build-runs-on-pull-requests.md) | Pages builds run on pull requests; deployment remains gated | Accepted |
| [0021](0021-contributor-guidance-lives-in-contributing.md) | Contributor guidance lives in `CONTRIBUTING.md` | Accepted |
| [0022](0022-release-notes-carry-security-assessment.md) | Release notes carry an explicit security assessment | Accepted |
| [0023](0023-skill-owned-weekly-status-snapshots.md) | Skill-owned weekly status snapshots | Accepted |
| [0024](0024-bounded-bug-adjacency-contract.md) | Bound multi-bug adjacency at the CLI request boundary | Accepted |
| [0025](0025-normalize-multi-valued-bug-fields.md) | Normalize multi-valued bug fields to arrays | Accepted |
| [0026](0026-scope-qualified-dependency-preflight.md) | Scope-qualify dependency collector preflight | Accepted |
| [0027](0027-inline-server-aware-url-import.md) | Make URL import aware of the active inline server | Accepted |
| [0028](0028-signed-metadata-sort-keys.md) | Model Bugzilla metadata sort keys as signed integers | Accepted |
| [0029](0029-semantic-functional-test-ids.md) | Identify functional tests by phase and semantic slug | Accepted |
| [0030](0030-dynamic-functional-test-container-ports.md) | Functional-test containers use runtime-assigned ports and checkout-scoped names | Accepted |
| [0031](0031-compose-dependency-presentation-artifacts.md) | Compose dependency presentation artifacts through active capabilities | Accepted; partly superseded by [ADR-0151](0151-checkout-only-skill-test-assets.md) |
| [0032](0032-operation-scoped-search-transport.md) | Resolve search transport once per operation | Accepted |
| [0033](0033-share-lenient-deserialization-adapters.md) | Share lenient deserialization adapters by wire contract | Accepted |
| [0034](0034-platform-naming-transition.md) | Use `platform` for Bugzilla's hardware field | Accepted |
| [0035](0035-normalize-xmlrpc-resource-timestamps.md) | Normalize XML-RPC resource timestamps at the mapper boundary | Accepted |
| [0036](0036-preserve-bug-create-group-presence.md) | Preserve bug-create group presence through structured input | Accepted |
| [0037](0037-remove-unsupported-component-update.md) | Remove unsupported component update | Superseded by [ADR-0079](0079-rhbz-component-update.md) |
| [0038](0038-normalize-user-group-wire-contracts.md) | Normalize user and group values at the wire boundary | Accepted |
| [0039](0039-normalize-server-capability-wire-shapes.md) | Normalize server capability wire shapes at deserialization | Accepted |
| [0040](0040-normalize-attachment-comment-wire-shapes.md) | Normalize attachment and comment wire shapes at the REST boundary | Accepted |
| [0041](0041-role-negation-and-zero-limit-paging.md) | Complement role filters and reject zero-limit offsets | Accepted |
| [0042](0042-field-classification-list-resilience.md) | Keep response leniency and disabled-classification policy at their owners | Accepted |
| [0043](0043-stabilize-test-tracing-callsite-interest.md) | Keep a sentinel tracing dispatch alive in tests | Accepted |
| [0044](0044-python-bugzilla-comparison-sidecar.md) | Run python-bugzilla as a network-namespace sidecar | Accepted |
| [0045](0045-observe-comparison-transport-from-debug-events.md) | Observe comparison transport from request-boundary debug events | Accepted |
| [0046](0046-share-python-bugzilla-comparison-adapter.md) | Share one fixed python-bugzilla comparison adapter | Superseded |
| [0047](0047-centralize-terminal-width-table-wrapping.md) | Centralize terminal-width table wrapping | Accepted |
| [0048](0048-comment-tags-are-always-present-arrays.md) | Comment tags are always-present arrays | Accepted |
| [0049](0049-comment-list-client-side-multi-id-loop.md) | Fetch multi-ID comment sets with a client-side loop | Accepted |
| [0050](0050-run-comparison-proxies-in-sidecar-namespace.md) | Run comparison proxies in the sidecar namespace | Accepted |
| [0051](0051-share-adapter-with-bounded-local-proofs.md) | Share one adapter with bounded local proofs | Accepted |
| [0052](0052-detect-vendor-extension-support-before-dispatch.md) | Detect vendor-extension support before dispatch | Accepted |
| [0053](0053-server-validated-arbitrary-field-writes.md) | Server-validated arbitrary field writes | Accepted |
| [0056](0056-differential-header-auth-verification.md) | Header-auth verification is a differential probe, not a 2xx check | Accepted |
| [0057](0057-alternate-auth-retry-classifies-the-refusal.md) | The alternate-auth retry classifies the refusal, not the status | Accepted |
| [0058](0058-suppress-tracing-ansi-off-terminal.md) | Plain-text tracing off a terminal, and a comparison container per run | Accepted |
| [0059](0059-auth-method-governs-private-content-completeness.md) | The honoured auth method, not the API mode, governs private-content completeness | Accepted |
| [0060](0060-bug-links-reads-its-root-on-the-direct-path.md) | `bug links` reads its root on the direct path | Accepted |
| [0061](0061-prove-vendor-extension-behaviour-against-a-shaped-proxy.md) | Prove vendor-extension behaviour against a shaped proxy | Accepted |
| [0062](0062-field-list-enumerates-the-accepted-write-field-set.md) | `field list` enumerates the accepted write-field set | Accepted |
| [0063](0063-multi-bug-attachment-upload-publishes-a-batch-result.md) | Multi-bug attachment upload publishes a batch result | Accepted |
| [0064](0064-ignore-obsolete-filters-bulk-bug-targets-only.md) | `--ignore-obsolete` filters bulk bug targets only | Accepted |
| [0065](0065-escape-terminal-controls-in-every-writer.md) | One terminal-escaping policy for every table and detail writer | Accepted |
| [0066](0066-stamp-and-redetect-stale-auth-method.md) | A provenance stamp decides when a persisted `auth_method` is re-detected | Accepted |
| [0067](0067-functional-tier-reclaims-its-container.md) | The single-version functional tier reclaims its container | Accepted |
| [0068](0068-response-bodies-are-read-under-one-shared-bound.md) | Response bodies are read under one shared bound | Accepted |
| [0069](0069-auth-method-stamp-records-probe-outcome.md) | The auth-method stamp records whether the method was probed; `config show` surfaces it | Accepted |
| [0070](0070-escape-terminal-controls-at-composition-sites.md) | Escape terminal controls at the composition sites outside the writers | Accepted |
| [0071](0071-stream-attachment-payloads.md) | Stream authenticated attachment payloads into private staging files | Accepted |
| [0072](0072-standard-json-bidi-escaping.md) | Standard JSON escapes for bidi controls | Accepted |
| [0073](0073-isolate-rhbz-functional-lifecycle.md) | Isolate the RHBZ functional lifecycle from stock versions | Accepted |
| [0074](0074-catalogue-rhbz-externalbugs-with-real-server-controls.md) | Catalogue RHBZ ExternalBugs with real-server controls | Accepted |
| [0075](0075-catalogue-rhbz-custom-fields-with-real-server-controls.md) | Catalogue RHBZ custom fields with real-server controls | Accepted |
| [0076](0076-password-token-is-rest-query-only.md) | Password tokens are REST query-only credentials | Accepted |
| [0077](0077-red-hat-rest-bearer-api-key.md) | Use Bearer API keys for Red Hat Bugzilla REST | Accepted |
| [0078](0078-retain-named-rhbz-bug-output-fields.md) | Retain named RHBZ bug output fields | Accepted |
| [0079](0079-rhbz-component-update.md) | Restore component update for advertised RHBZ XML-RPC | Accepted |
| [0080](0080-checkout-credential-persistence.md) | Persist checkout credentials only for Git consumers | Accepted |
| [0083](0083-macos-sequoia-release-floor.md) | Sequoia floor for macOS release binaries and bottles | Accepted |
| [0084](0084-tls-warning-acknowledgment.md) | Keep insecure-warning acknowledgment in connection policy | Accepted |
| [0085](0085-command-backed-api-key.md) | Execute named-server credential helpers from the standard configuration | Accepted |
| [0086](0086-conditional-config-persistence.md) | Let conditional config transactions skip persistence | Accepted |
| [0087](0087-endpoint-bound-tls-decisions.md) | Endpoint-bound TLS decisions | Accepted |
| [0088](0088-shared-keyring-removal.md) | Preserve shared keyring entries on profile removal | Accepted |
| [0089](0089-shared-keyring-unset-rename.md) | Preserve shared keyring entries on unset and rename | Accepted |
| [0090](0090-windows-native-keyring-identity.md) | Preserve existing Windows keyring addressing pending native identity work | Accepted |
| [0091](0091-bounded-xmlrpc-values.md) | Bound XML-RPC value recursion | Accepted |
| [0098](0098-provider-signature-verification.md) | Verify pinned TLS signatures through the crypto provider | Accepted |
| [0104](0104-method-safe-status-retries.md) | Require safe methods for HTTP status retries | Accepted |
| [0116](0116-attachment-list-metadata.md) | Request metadata for attachment lists | Accepted |
| [0118](0118-generate-native-skill-replacement-flow.md) | Generate the skill installer replacement transaction | Proposed |
| [0120](0120-config-tempfile-ownership.md) | Preserve config paths with one cleanup owner | Accepted |
| [0121](0121-functional-phase-state.md) | Isolate functional phases in foreground Bash subshells | Accepted |
| [0122](0122-quiet-output.md) | Scope quiet output to command writers and child stdout | Accepted |
| [0123](0123-initial-rest-refusal.md) | Classify the first REST authentication refusal | Accepted |
| [0130](0130-endpoint-bound-discovery.md) | Bind saved discovery observations to the configured endpoint | Accepted |
| [0132](0132-rest-quicksearch-routing.md) | Route quicksearch through REST | Accepted |
| [0133](0133-hybrid-user-create-single-dispatch.md) | Choose the user-create protocol before dispatch | Accepted |
| [0135](0135-credential-helper-lifetime.md) | Own attached credential-helper descendants until lookup completes | Accepted |
| [0137](0137-functional-proxy-port-allocation.md) | Allocate host functional proxy ports at bind time | Accepted |
| [0139](0139-rest-alternate-auth-eligibility.md) | Limit alternate REST auth to one read using header auth | Accepted |
| [0140](0140-gate-package-publication-on-release-verification.md) | Gate package publication on the verified release | Accepted |
| [0141](0141-skip-cached-probe-without-trust-decision.md) | Skip the cached TLS probe where it cannot change trust | Accepted |
| [0142](0142-config-store-diagnostics.md) | Route config-store notices through tracing and classify OS failures as I/O | Accepted |
| [0143](0143-external-bug-dry-run-preview.md) | Typed external-bug dry-run preview and schema_version 4.0.0 | Accepted |
| [0144](0144-manpage-output-ownership-manifest.md) | Manpage output ownership manifest | Accepted |
| [0145](0145-embedded-reporting-runtime.md) | Retain reporting runtimes with their installed skills | Accepted; partly superseded by [ADR-0154](0154-standalone-skill-inventory-from-payload.md) |
| [0147](0147-shared-http-transport-policy.md) | Share the HTTP transport policy between REST and XML-RPC | Accepted |
| [0148](0148-credential-helper-job-control.md) | Credential helpers follow the invoking shell's job control | Accepted |
| [0149](0149-skill-cleanup-mount-boundary.md) | Stop skill directory cleanup at mount boundaries | Accepted |
| [0150](0150-editor-argv-grammar.md) | Editor values use a per-platform argv grammar without a shell | Accepted, partly superseded by [ADR-0171](0171-editor-utf8.md) |
| [0151](0151-checkout-only-skill-test-assets.md) | Keep skill test assets in the checkout | Accepted |
| [0153](0153-xmlrpc-replay-safety-by-method-name.md) | Key XML-RPC replay safety on the XML-RPC method name | Accepted |
| [0154](0154-standalone-skill-inventory-from-payload.md) | Standalone installers take their skill inventory from the payload | Accepted, partly superseded by [ADR-0163](0163-strict-sentinel-replacement.md) |
| [0158](0158-sidecar-config-boundary.md) | Keep the host comparison config outside the sidecar mount | Accepted |
| [0161](0161-workflow-lint-policy.md) | Check workflows on pull requests without credentials | Accepted |
| [0162](0162-tap-version-guard.md) | Check the tap version at each publication stage | Accepted |
| [0163](0163-strict-sentinel-replacement.md) | Check skill ownership before standalone replacement | Accepted |
| [0164](0164-powershell-destination-lock.md) | PowerShell joins the destination lock | Accepted |
| [0167](0167-mutation-result-schemas.md) | Publish mutation results under dedicated schema names | Accepted |
| [0171](0171-editor-utf8.md) | Only an unset `EDITOR` selects vi by default | Accepted |
| [0173](0173-posix-destination-lock.md) | Reserve POSIX skill destinations without a PID | Accepted |
| [0174](0174-darwin-helper-exit.md) | Require group exit evidence before accepting macOS EPERM | Accepted |
| [0175](0175-functional-run-exemption.md) | Bound the functional-run exemption | Accepted |
| [0178](0178-comment-tag-empty-search.md) | Preserve empty comment-tag search while rejecting dot selectors | Accepted |
| [0180](0180-dispatch-error-snapshot.md) | Dispatch owns redaction cleanup | Accepted |
| [0181](0181-pinned-header-refusal-hint.md) | Explain explicit header-pin REST refusals | Accepted |
| [0255](0255-bug-history-multi-id.md) | Read history for several bugs with private attribution | Accepted |
| [0256](0256-attachment-list-multi-id.md) | List attachments for several bugs with a list-only identity check | Accepted |
| [0257](0257-attachment-update-json-input.md) | Attachment update JSON names its target once | Accepted |
| [0258](0258-command-schema-registry.md) | A checked registry maps commands to schemas | Accepted |
| [0259](0259-next-major-ndjson-records-and-action-names.md) | One NDJSON record per item, and past-tense actions, in the next major | Accepted |
| [0261](0261-offline-previews-for-small-mutations.md) | Offline previews for comment, bug tag and group membership changes | Accepted |
| [0262](0262-attachment-upload-preview.md) | Shape of the attachment upload preview | Accepted |
| [0263](0263-skills-install-preview.md) | Preview of a bundled skill installation | Accepted |
| [0266](0266-field-selection-in-name-keyed-lists.md) | Field selection applies inside the entries of a name-keyed list | Accepted |
| [0269](0269-inspect-below-resolved-root.md) | Inspect installed skills below the resolved root | Accepted |
| [0270](0270-ci-timing-history.md) | Keep CI timing history on a dedicated branch | Accepted |
| [0271](0271-config-parse-errors-omit-file-content.md) | Config parse errors carry no parser text | Accepted |
| [0272](0272-server-url-logins.md) | Refuse logins in saved server URLs and never print them | Accepted |
| [0273](0273-server-url-secrets.md) | Send no server URL secrets before trust, and hide its query | Accepted |
| [0274](0274-history-comment-id-likely-match.md) | Treat a history `comment_id` as a likely match | Accepted |
| [0275](0275-sign-in-detection-failures.md) | Report a server failure during sign-in detection as one | Accepted |
| [0278](0278-possible-duplicates.md) | Search for duplicate candidates before filing | Accepted |
| [0279](0279-find-related.md) | Confirm one relationship at a time | Accepted |
| [0280](0280-query-snapshots.md) | Compare complete saved-query observations | Accepted |
| [0281](0281-query-departures.md) | Explain departures on request | Accepted |
| [0282](0282-flag-requests.md) | List visible flag requests by direction | Accepted |
| [0283](0283-bug-blockers.md) | Report incomplete blocker paths separately from open bugs | Accepted |
| [0285](0285-bug-update-receipts.md) | Report bug writes separately from their receipts | Accepted |
| [0286](0286-incremental-update-receipts.md) | Save a prefix of update receipts | Accepted |
| [0288](0288-undo-field-evidence.md) | Which bug updates can be reversed from a receipt? | Accepted |
| [0289](0289-collision-evidence.md) | Report evidence for refused bug updates | Accepted |
| [0290](0290-confirm-comment-tags.md) | Report skipped comment tags on unconfirmed updates | Accepted |
| [0291](0291-collision-readers.md) | Validate collision evidence before attribution | Accepted |
| [0292](0292-bug-undo.md) | Undo confirmed updates from a receipt | Accepted |
| [0293](0293-live-test-isolation.md) | Run live smoke in a disposable checkout | Accepted |
| [0296](0296-advisory-live-smoke.md) | Separate live smoke from required checks | Accepted |
| [0297](0297-canonical-replay.md) | Verify the release story on a single advancing journal | Accepted |
| [0298](0298-release-live.md) | Bind release creation to the replayed archive | Accepted |
| [0299](0299-focused-restores.md) | Restore an explicit local checkpoint around focused writes | Accepted |
| [0300](0300-live-collision-rollback.md) | Isolate collision writes within the active replay | Accepted |
| [0308](0308-canonical-read-evidence.md) | Check canonical release reads independently of the CLI | Accepted |
| [0310](0310-live-gate.md) | Require one aggregate for live smoke | Accepted |
| [0311](0311-current-proof-http-status.md) | Report server failures during current credential proof | Accepted |
| [0312](0312-temporary-query-auth.md) | Keep query sign-in temporary after an inconclusive header probe | Accepted |
| [0313](0313-attachment-download-ownership.md) | Check bug ownership before downloading attachments | Accepted |
