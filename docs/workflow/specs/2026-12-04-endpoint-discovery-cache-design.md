# Endpoint-bound discovery in saved server profiles

Proposed for [#1054](https://github.com/randomparity/bzr/issues/1054) under
[q1054-41c4dd06](https://github.com/randomparity/bzr/issues/1054#issuecomment-7411144966).
ADR 0130 records the storage decision. The operator approved the representation and opt-in Rust
changes and chose “Approve and preserve the warning.” A corrected scope audit gates implementation.

## Problem

Saved profiles combine operator choices with results learned from a server. A changed URL can
invalidate an extension or field catalogue today, while mode, version and auth use separate rules.
The API mode key also doubles as the documented manual override, so a format change needs an
explicit rule for existing values.

## Scope

1. Put named-profile discovery behind one endpoint binding. Preserve independent freshness rules
   for auth, version, extension capabilities and bug fields.
2. Preserve operator settings, including clearly explicit legacy API modes. Re-probe legacy
   mode/version pairs that a shipped detector could have written, per the operator decision.
3. Keep legacy files readable and control when existing writes adopt the new format. Preserve
   config display and diagnostics as described below.

In scope are config serialization, the discovery readers and writers, related output/help and
fixtures. #1064 owns atomic file durability, #1092 owns TLS trust probe timing, #1091 owns TLS client
construction, #1052 owns transport dispatch, and #1070/#1071 own REST auth refusal and replay.

## Storage and ownership

The saved profile retains URL, credentials, email, top-level API mode and pinned auth choice, TLS
insecure and acknowledgment settings, custom CA, fingerprint and issuer fields. Pin acceptance and
rotation remain in the current trust policy path. Whole-profile replacement still resets discovery.
Pin clearing only clears its existing pin and issuer fields.

The optional per-profile table `[servers.NAME.discovery]` stores this metadata and payload:

| Key | Meaning |
| --- | --- |
| `url`, `generation` | Request base URL after the client's trailing-slash trim, and integer generation 1 |
| `api_mode`, `server_version` | Mode/version pair from a successful version read |
| `auth_method`, `auth_method_source` | Last auth result and the existing `differential-probe` marker for a confirmed result |
| `server_extensions`, `server_extensions_known` | Advertised known extensions and the allowlist used |
| `bug_field_names` | Last accepted field catalogue |
| `legacy_refresh` | Optional per-path migration eligibility described below |
| `legacy_auth_method` | Optional prior auth method kept only for the migration warning |

Discovery stays valid until its endpoint, generation or producer-specific qualifier changes.
URL comparison strips trailing slashes and uses exact spelling for the other components.
A lookup must match the saved URL and, where one exists, the request URL. Decode the envelope
before its observations. Unsupported generation or malformed cache structure yields a miss.
Malformed TOML and invalid operator values retain their errors. A malformed observation makes
its own subrecord unusable. A mode without a version in the discovery table is a miss.

Explicit auth means a top-level method with source `pinned`. Vendor capability validation keeps
its allowlist and distinguishes an empty success from a failed probe. Custom-field validation
keeps the catalogue size limit and probes again for a missing key. A fallback auth method can be
shown as `unstamped` and retried on the next API-key connection. Credentialless and token paths
leave cached auth untouched. A returned detection result can populate auth and version
independently. A terminal probe error leaves existing observations intact.

## Legacy read and next save

Top-level mode without a flat version is explicit. For a flat mode/version pair, compare against
both shipped derivations, including the pre-7ddee2aa treatment of two-part `5.N+` versions.
Keep a mode which neither derivation could produce as an override. Treat a pair consistent with
either derivation as ambiguous and expire the mode and version. A flat version alone expires.
Freeze this legacy classifier so future probe mapping changes cannot reinterpret old intent.
To preserve an intentional ambiguous choice, remove the flat `server_version` before the first
canonical rewrite. The existing `--api` flag makes an invocation-specific choice.

In a flat-only profile, legacy non-pinned auth and its source inform config display. Retain the
prior legacy method as endpoint-bound `legacy_auth_method` across unrelated saves. Confirmed auth
triggers the ADR 0066 comparison and clears the prior value on a successful matching write,
including when version is absent. Version-only and unconfirmed auth results retain it. A repoint
expires it with the envelope. A pin or confirmed, bound observation can supply reusable auth.
A live unconfirmed result remains available to the current invocation under existing behavior.
Config display reads bound observations independently of the prior diagnostic value. Import legacy extension and field subsets only when
their recorded URLs match the normalized profile URL. Capability and field consumers retain
their own cache qualifiers. Presence of a nested table suppresses all old observations, even
when unusable. Flat mode classification and auth pins still apply in mixed input.

Loads and transactions returning `ConfigChange::Skip` preserve the original bytes. Existing
transactions returning `ConfigChange::Write` write canonical profiles. Repair keeps its unvalidated policy path. Canonical writes drop
expired and unrecognized caches. Older clients can read the profile. A later write by an older
client can erase nested observations or overwrite an explicit mode with its own detected pair.
Preserve the canonical file and give an older client a separate copy for commands that may write.

## Callers and writes

The config model owns normalized endpoint and generation checks. Named resolution,
unauthenticated auth commands, minor-update warnings, capability gates and field lookups use the
bound view. Both ordinary and JSON-array updates use the same probe-free minor-update warning and
omit it on a cache miss. Config show keeps its auth keys and `pinned`, `detected`, `unstamped` labels.
It shows the provenance from a flat-only profile before conversion, then the pin or current
observation when present. A capability refusal names the cache key that backed its answer,
whether flat or nested, and omits cache-clear guidance after a failed or skipped write.

Ordinary and TLS-recovery assembly use command `--api`, then explicit profile mode, then a mode
from a successful version refresh or a valid bound pair. A transient version fallback supplies
the mode only if none of those is available. On a mode miss with pinned auth, probe version with
the selected auth method and skip auth inference. Surface trust failures through existing TLS
handling, including first-use and rotation decisions. The pin is used in the resulting client.
Probe outcome classification, credentials and request replay stay with their current owners.
Apply the same mode order to the unauthenticated helper for auth login/logout. Token-backed
connection keeps its separate REST-only behavior and rejects a non-REST command override.

A writer checks the captured named endpoint against the locked profile. Removal or repoint skips
the write. A matching envelope accepts only the observations that writer received. When an
unconfirmed auth result would replace provenance, compare the locked auth observation to the one
seen before probing. Preserve a confirmation that became visible while the probe was in flight.
A replaced envelope starts empty. An absent result edits nothing. Cache updates returning
`ConfigChange::Skip` preserve the file bytes.

Keep migration-only refresh usable if persisting the fresh result fails. Legacy `legacy_refresh`
eligibility is a list containing `anonymous-mode`, `api-key-settings`, or both. `anonymous-mode`
means the path lost a formerly usable flat mode. `api-key-settings` means the path lost a
formerly complete mode/auth combination or qualified for ADR 0066's stale-auth allowance.
Carry this advisory metadata through an unrelated write or partial refresh. The anonymous entry
clears when the profile has an explicit or bound mode. The API-key entry clears when a mode and
either a pin or confirmed bound auth are available. Both expire with their envelope. On an
eligible cache write failure, warn and use the results in memory. Existing stale-auth refresh
in a new-format profile retains the ADR 0066 allowance. First discovery, operator writes and
terminal probe errors retain their existing errors. Extension and field cache writes remain best
effort. Inline targets remain stateless.

## Rust exposure decision for sign-off

Recommend a single in-memory discovery model. The config module is crate-private in a default
build (`src/lib.rs:33-36`). Cargo exposes it with the opt-in `test-helpers` feature. Under that
feature, six mutable previously flat fields would leave `ServerConfig`: `server_version`,
`server_extensions`, `server_extensions_url`, `server_extensions_known`, `bug_field_names`,
and `bug_field_names_url`. Top-level `auth_method`, `auth_method_source` and `api_mode` would
represent policy, and the trust accessor would consult pin and bound observation. Preserve the
operator field names and accepted TOML choices. Keep the existing `Config` and `ServerConfig`
traits, including direct Serde deserialization from legacy and canonical TOML and canonical
serialization. The file loader and direct Serde paths share one conversion. The operator approved these exact
feature-gated changes. The corrected scope audit gates implementation.

## Success

- Switching a saved profile to a different endpoint leaves no authoritative observations from
  the previous endpoint. Trailing-slash-only edits retain the same endpoint binding.
- Legacy reading, config display and transactions returning `ConfigChange::Skip` preserve the
  file bytes. A successful `ConfigChange::Write` saves the canonical representation and operator settings.
- Fixed, harmless config fixtures show the full legacy mode matrix, stale/unsupported cache misses,
  read-only behavior, profile choice precedence, partial merges and concurrent repoints.
- The applicable config, server-auth and capability paths run with the real container harness
  before any implementation PR.

## Failure model

- **Actors and deployments** include named and inline CLI invocations, local operators and CI,
  credentialless and API-key profiles, token-backed profiles, writable and read-only configs, and
  cooperating concurrent writers.
- **Invariants and assets** include explicit settings and TLS trust, auth provenance, endpoint
  accuracy, actionable diagnostics, migration safety and the config lock.
- **Accepted classes** include re-probing ambiguous pairs and unsupported cache entries. A failed
  upgrade-only cache write costs another refresh. Same-endpoint drift follows existing per-probe
  rules. Older writers may evict caches or overwrite a mode on their separate copy.
- **Covered elsewhere** are file durability in #1064, trust lifecycle in #1092, TLS client reuse
  in #1091, shared transport in #1052, and auth refusal and replay in #1070 and #1071.

### Threat model

- **Boundary inventory** covers the new TOML table carrying remote-derived data into config readers.
  Existing probe, profile selection and locked write boundaries use one checked view.
- **Actor model** names an endpoint supplying probe data and a local operator or process controlling
  the file. The operator can edit credential and trust policy. The endpoint supplies cache values.
- **Controls** include checking URL and generation before promoting observations, requiring positive
  auth evidence, and preserving existing probe bounds, the extension filter and the field ceiling.
  Locked writes recheck endpoint identity and preserve operator settings. Cache diagnostics identify
  the profile and operation and exclude raw cache payloads and credentials.
- **Out of scope** are endpoint compromise, processes with write authority over operator config,
  TLS trust prompt changes and credential fallback policy.
