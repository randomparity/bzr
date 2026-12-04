# Historical implementation plan inventory

This design records the one-time disposition for #1059 at `8fe418b9`. The repository
treats implementation plans as transient and design specifications as durable.
The three plan directories contain 63 tracked Markdown files. One additional 15-line task list
lives beside its separate durable spec. The 36 files below
record delivered work. No separate consumer emerged from the checks below. Each group names
its exact parent directory.
Hashes identify the last edit and the delivery evidence in the repository history.

The operator approved the 36 paths below on December 4, 2026. Their blobs and
consumers were rechecked against main at `5dcf8b33`. The Cargo package listing
lost exactly those paths.

## Approved deletion inventory

### `docs/plans`

| Filename at the inventory revision | Last edit | Delivery |
| --- | --- | --- |
| `2026-04-27-from-url-saved-queries.md` | `f2a8a044` | `f1da4139`, `832d45a9` |
| `2026-04-27-post-merge-cleanup.md` | `70b4957a` | `ca421692` |
| `2026-04-27-tls-security-fixes.md` | `1bbfc606` | `cc030a39` |
| `2026-04-27-tls-tofu-implementation.md` | `7b6d786b` | `cc030a39` |

### `docs/superpowers/plans`

| Filename at the inventory revision | Last edit | Delivery |
| --- | --- | --- |
| `2026-06-08-custom-fields-output.md` | `fe04ab36` | `e4bfdf4f` |
| `2026-06-22-functional-cli-coverage.md` | `b17ba366` | `a4363c00` |

### `docs/workflow/plans`

| Filename at the inventory revision | Last edit | Delivery |
| --- | --- | --- |
| `2026-08-22-release-vulnerability-disclosure.md` | `00470ba5` | `d9f18d4c` |
| `2026-08-30-inline-url-server-warning.md` | `5afb5e7f` | `c1efef6a` |
| `2026-08-30-red-hat-multivalue-bug-fields.md` | `90e0f726` | `7e3ef34a` |
| `2026-08-31-functional-harness-capabilities.md` | `eeb7b687` | `8e8f5b64` |
| `2026-08-31-operation-scoped-search-transport.md` | `3f4b7a96` | `625ce0c9` |
| `2026-09-02-platform-alias-removal.md` | `c8c36da7` | `578419cb` |
| `2026-09-03-bug-lifecycle-comparison.md` | `4346a008` | `559f516d` |
| `2026-09-03-python-bugzilla-comparison-harness.md` | `6afc1253` | `51d9572e` |
| `2026-09-04-resource-comparison-phases.md` | `aa6e2c41` | `519aa752` |
| `2026-09-04-terminal-width-table-wrapping.md` | `b397afc6` | `2e2180e1` |
| `2026-09-05-auth-config-tls-comparison.md` | `aa6d55ae` | `f28f4570` |
| `2026-09-05-comment-list-tags.md` | `fb04f0a1` | `8f4142b7` |
| `2026-09-06-field-list-name-enumeration.md` | `5ba5e404` | `2a10da43` |
| `2026-09-12-password-token-transport.md` | `c38df1b1` | `aa5217be` |
| `2026-09-12-red-hat-bearer-api-key.md` | `a319dd30` | `a319dd30` |
| `2026-09-12-rhbz-externalbugs-catalogue.md` | `aad9cabc` | `a95e7a64` |
| `2026-09-12-rhbz-fields-catalogue.md` | `eb35b635` | `a12e6bcb` |
| `2026-09-12-rhbz-functional-lifecycle.md` | `d1cfcc71` | `7a3c580d` |
| `2026-09-13-auth-login-email.md` | `e4126874` | `4dceef8a` |
| `2026-09-13-bugzillarc-section-import.md` | `ae69f42a` | `82eb9515` |
| `2026-09-13-comparison-selftest-fixtures-plan.md` | `49f615b2` | `e57caf8d` |
| `2026-09-13-rhbz-all-versions.md` | `af3ef7db` | `8cf32f8f` |
| `2026-09-13-rhbz-bug-output.md` | `877758da` | `877758da` |
| `2026-09-13-rhbz-externalbugs-mutation.md` | `7c74dcd5` | `554b9d9e` |
| `2026-09-13-rhbz-field-transition-proof.md` | `66f78980` | `01da85a3` |
| `2026-09-14-rhbz-component-update.md` | `055f8dc1` | `0f442563` |
| `2026-09-14-rhbz-core-signal-plan.md` | `1560c995` | `4bdbfe18` |
| `2026-12-01-conditional-config.md` | `b22793cc` | `8dffb7c8` |
| `2026-12-01-dependency-policy.md` | `9c766a02` | `71f21727` |

### `docs/workflow/specs`

| Filename at the inventory revision | Last edit | Delivery |
| --- | --- | --- |
| `2026-09-13-auth-login-plan.md` | `928f116b` | `258d9bd4` |

## Retained artifacts and their consumers

- ADR 0019 cites the agent-test-output plan. The CLI documentation style guide and
  the Claude code-comment reviewer both cite the CLI doc expansion plan.
- The TLS TOFU certificate-pinning file in the April plans directory is the design
  specification. Its implementation plan cites it.
- Five workflow specs dated September 6, 7 and 10 link their companion build plans
  for saved-search filter proof, tracing ANSI suppression, container reclamation,
  terminal-control escaping and composition-site escaping.
- Keep all dedicated spec directories, decision records and their indexes at their
  existing paths. Moving retained specs would change established references.
- The mode-120000 root CLAUDE.md entry points to AGENTS.md. The two desloppify
  skills include different runner overlays for Codex and Claude.
- The provider-signature design cites .bestpractices.json, which was updated in
  commit 579cad63. The installed desloppify tool uses scorecard.png as its default
  output path. The last committed refresh was aab77e01. Retain the tracked image
  pending a separate decision about publishing generated scorecards.

- ADR 0043 retains the deterministic tracing plan for independent verification. The
  companion specs for auth provenance, bounded response bodies, obsolete attachments,
  alternate-auth retry classification, coupled Cargo deps and login-endpoint persistence
  delegate proof or implementation details to their plans. The integration spec
  names the agent skills plan as the source of its superseded version model.
- PRs #74, #100, #101, #126, #294 and #747 name the keyring, Sonar, release, installer,
  skills integration and dependency presentation plans. The Sonar plan also contains
  the project gate assignment procedure. Keep the dynamic functional ports, semantic
  functional IDs, saved search, toolchain pin and shared keyring plans cited by
  discussions on #613, #602, #670, #958 and #996 respectively.
- Preserve weekly status and PM reporting plans as demo evidence for #1047.
  The comparison harness capabilities plan delegated the rewrite-hook registry to
  #634. The durable harness spec records that split and PR #656 delivered it.
- The auth-login task list under workflow/specs was delivered with the login/logout
  implementation and a separate design in PR #783. Only that task list in this
  directory was approved for deletion.

## Verification and failure model

The inventory covered tracked files, including hidden files, directory consumers,
and prose references in ADRs and specs. It also covered 490 issue descriptions,
671 PR descriptions, and 2,095 issue and PR conversation comments.

The OpenSSF Scorecard badge comes from a remote service. The local PNG belongs
to desloppify. Cargo 1.89.0 included the 36 historical Markdown files in its
source package before this change. Existing tags and immutable Git object links
continue to identify the original content.

Recheck the inventory against the current base immediately before applying an
approved deletion set. A new reference, changed blob, conflict, or changed operator
list requires holding that file and reporting the difference. The inventory and
operator approval explicitly cite historical paths at 8fe418b9. Exempt just those
disposition references from the consumer check. Other repositories,
private bookmarks and review submissions can refer to a main-branch URL
outside this inspection. Use the recorded revision to retrieve a historical path.
Leave ignored local artifacts, demo tools and mutation infrastructure to their owners.
