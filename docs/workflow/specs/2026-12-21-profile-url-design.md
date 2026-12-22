# Shared profile, import and web URL operations

## Problem

#1427 follows #1426's request URL helpers. Configuration and commands still
repeat hostname parsing, endpoint normalization and browser link construction.
These operations have distinct identity contracts; a single canonical URL would
silently change routing and saved state.

## Scope and architecture

Extend the crate-private `src/server_url.rs`; preserve public signatures,
dependencies, configuration formats and selection order. ADR0232 records the
ownership boundary. The approved authority is #1427 and #1425, ADR0230, and
operator D197: “Approve the #1427 design and scope”.

C1: Hostname parsing returns the URL library's `host_str`, owned as a String.
Scheme, port and path do not participate in hostname selection. Invalid or
hostless URLs return None; callers retain their existing fallback/error.
Migrate Config::server_name_for_hostname, connection extract_hostname,
search warning comparison, imported profile naming, and Red Hat auth hostname
selection. URL import already has a parsed Url: retain its borrowed host_str
and specialized missing-host error without reparsing or changing metadata.

C2: Endpoint keys trim only trailing literal slashes. Endpoint equality never
parses or normalizes host spelling, scheme, effective ports, percent escapes,
query or fragment. Discovery storage/decode/matching and target pin/auth writes
consume this operation. Discovery's existing callers continue delegating through
ServerConfig methods. Credential command cache identity and imported existing
profile reuse remain exact raw string identity. Keyring/migration retain existing raw URL reporting reads (from the updated or
loaded profile as each command currently chooses); display retains configured URLs.

C3: Move the inline-web HTTP(S), host, no-query/no-fragment predicate into the
shared module. Retain the command's existing structured exit-7 error text and
field. Only inline web uses parsed URL serialization, before config or credential
access. Named profiles retain raw spelling and unvalidated config loading. Shared
web link construction trims trailing slashes and encodes each alias exactly once
using encode_path. It must not use the REST endpoint parser, which normalizes
named spelling. Preserve order and duplicates.

C4: TLS cached-probe eligibility uses shared parsed scheme extraction; invalid
input still retains the probe, and only parsed plain HTTP skips it (alongside
existing insecure/custom-CA checks). No TLS verifier or cryptographic change.

No new profile editing (#1339), precedence/validation policy (#1375), redirect or
diagnostic-display policy (#1428), or embedded enforcement (#1429). Inventory
records the migrated owners and justified exceptions; campaign owns ADR index.

### Failure model

- Deployments: supported Rust CLI hosts, named/inline servers, local config,
  synthetic HTTP fixtures and supported real Bugzilla 5.0/5.2/5.3 containers.
- Required classes: malformed/hostless URLs; hostname versus endpoint confusion;
  profile repoint during state write; encoded aliases; IPv6/ports/subpaths;
  invalid inline web rejection without reading credentials; named raw link spelling.
- Accepted classes: unusual named URLs retain legacy output/request error timing;
  specialized import grammar and existing URL parser policy are unchanged.
- Mitigation/proof: shared JSON cases and sibling caller regressions; isolated
  CLI tests and existing live phases; local guardrails and full live matrix.

### Threat model

- Boundaries: operator/config/import URL strings enter the URL parser; imported
  host metadata influences server selection; resolved URLs bind discovery, auth
  and TLS state; aliases enter browser query strings. No new or widened boundary.
- Actors: local operator/config author and authors of copied search URLs. Trust
  the operator's selected destination and existing credential configuration.
- Controls: existing URL parser host/scheme access; inline web validates HTTP(S),
  host and absent query/fragment; endpoint keys retain lexical identity when
  persisting captured state; encode_path escapes aliases. Commands retain existing
  structured errors/fallbacks, without new credential disclosure.
- Outside scope: malicious local modification of credential configuration and
  redirect/display/embedded policy are unchanged and owned by existing controls
  and #1428/#1429. No credentials or real keychain used in verification.

## Success

The named C1–C4 consumers delegate to shared operations, obsolete independent
implementations disappear, and existing callers retain error/output/persistence
semantics. Shared fixtures distinguish hostname and endpoint rules and cover
web spelling. No dependency, public interface, selection or persisted model changes.

## Validation

Task 1 adds shared fixture tests and proves they fail before implementation.
Task 2 migrates consumers with existing caller suites and targeted matrix cases.
A controlled wrong endpoint normalization and wrong web normalization must make
focused tests fail, followed by restoration and green runs. Functional tests
exercise named/raw and inline/parsed links and imported host selection using
isolated configuration. Run make check-commit and make lint on the assembled
branch, build release, then supported container phases sequentially. No actual
keychain or user credentials; fixtures use synthetic values only.
