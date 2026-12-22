# Bugzilla URL consumers

This inventory accompanies #1426 at base 4eaae1c9. The request construction migration
uses the existing url 2.5.9 and percent-encoding 2.3.2 dependencies. Follow-on owners are
#1427 (profiles, imports and web links), #1428 (origins and display), and #1429
(embedded tools, reconciliation and enforcement).

## Request destinations and identifiers (#1426)

| Consumer | Operation and owner |
| --- | --- |
| src/server_url.rs | Shared REST/XML-RPC endpoint construction and exact identifier encoding. |
| src/client/mod.rs | REST delegate; retains original trimmed base spelling for endpoint-bound state. |
| src/client/mod.rs::allow_rest_read_auth_alternate | Existing ADR0139 eligibility: parsed HTTP(S) base without query/fragment; client auth policy stays separate from endpoint identity. |
| src/client/request.rs | GET/POST/PUT helpers consume the shared REST delegate; query pairs remain reqwest operations. |
| src/client/resources/bug.rs | Numeric/raw alias endpoints, search query pairs; raw identifiers use shared encoding. |
| src/client/resources/bug_adjacency.rs | Strict read uses the shared REST delegate, including intentional bug/ suffix. |
| src/client/resources/attachment.rs | Attachment uploads/downloads use shared REST destinations; data handling stays here. |
| src/client/resources/comment.rs | Comment/tag paths; empty tag search retains its trailing slash under ADR0178. |
| src/client/resources/product.rs | Shared exact identifier encoding for updates; lookup names remain query values. |
| src/client/resources/user.rs | User/session endpoints; shared exact identifiers, query/body auth unchanged. |
| src/client/resources/group.rs | Group/user identifiers and group queries use the shared owner. |
| src/client/resources/field.rs | Field aliases and existing field-local dot/empty validation precede shared encoding. |
| src/client/resources/classification.rs | Shared exact identifier encoding. |
| src/client/resources/component.rs and server.rs | Resource operations consume the shared request helpers; no separate base join. |
| src/client/auth/whoami.rs | Shared REST whoami endpoint, existing header/query probe order. |
| src/client/auth/valid_login.rs | Shared valid_login proof/probes and differential user lookup endpoint. |
| src/client/auth/mod.rs | Existing base normalization and auth selection delegate to the probe builders. |
| src/client/version.rs | Shared REST version endpoint; existing authenticated/anonymous discovery policy. |
| src/xmlrpc/protocol/client.rs | Shared xmlrpc.cgi endpoint; existing body credentials and transport policy. |
| src/xmlrpc/resources/ | Protocol/resource adapters call XmlRpcClient; no separate URL construction. |

## Distinct URL meanings and follow-on owners

| Consumer | Meaning and retained owner |
| --- | --- |
| src/credentials/mod.rs and src/credentials/command.rs | Per-invocation command cache binds server name, exact raw URL string and argv; credentials subsystem retains this stricter identity under ADR0085. |
| src/config/model.rs | Shared hostname selection, independent of path, port and scheme. |
| src/config/discovery.rs | Shared endpoint key/equality ignores only trailing literal slashes. |
| src/commands/runtime/shared/connection/target.rs and connection/mod.rs | Config/inline connection identity, host extraction and resolved-target observation; shared by server_url. |
| src/commands/auth.rs | Captured endpoint identity before storing auth state; shared by server_url. |
| src/commands/runtime/shared/connection/detect.rs | Detection persists only into discovery matching the captured connection URL; shared by server_url. |
| src/commands/runtime/shared/field_catalogue.rs and src/commands/bug/update/execute.rs | Consume endpoint-bound discovery; shared by server_url. |
| src/commands/runtime/shared/capability.rs | Endpoint-bound persistence #1427; inline safe display uses HTTP safe_url with local trailing-slash trimming. |
| src/commands/runtime/shared/connection/tls_trust.rs | Shared parsed scheme and target hostname for existing trust decisions. |
| src/commands/config/import_bugzillarc.rs | Imported URL parsing/host naming and exact-string existing-profile matching with specialized input rules; shared by server_url. |
| src/commands/config/keyring.rs and migrate.rs | Retain raw profile URL reporting reads from each command’s existing loaded or updated config; no endpoint comparison is introduced. |
| src/output/resources/config.rs | Configured profile URL display preserves raw spelling. |
| src/commands/runtime/input/url_parser.rs and src/commands/query/mod.rs | Search URL import, saved-query delegation and hostname metadata; shared by server_url. |
| src/commands/bug/search.rs | Compare imported and resolved destination hostnames; shared by server_url. |
| src/commands/bug/view.rs | Named/inline web links, with ADR0230's inline-only validation; shared by server_url. |
| src/tls/mod.rs | Shared tuple-origin comparison and origin display; retains redirect authorization, upgrade guidance and history limit. |
| src/http.rs, src/client/mod.rs::safe_base_url and src/client/response.rs | Shared origin/path mechanics behind HTTP SafeDiagnosticUrl; client retains invalid-input fallback and response parsing consumes safe display. |
| src/client/transport.rs | Consumes safe display; auth-query removal already uses library query pairs and retains its specialized auth policy. |
| src/bugzilla_auth.rs | Host-specific Bearer policy; existing policy retained, hostname reuse considered by shared by server_url. |
| src/error/recovery.rs | Existing inline retry-eligibility predicate; specialized policy retained rather than generalized endpoint equality. |
| content/skills/bzr-dependency-analysis/scripts/collect.py | Embedded custom-URL validation and query classification; #1429. |

Hostname selection, endpoint identity and redirect origin are intentionally distinct.
Changing one to another can change server selection, credential routing or discovery binding.
Credential command-cache identity is stricter still: a trailing slash changes its raw URL
key even when discovery considers the two endpoints equal. Do not substitute endpoint or
origin equality for this existing invocation-scoped credential-cache rule.

## Shared cases and justified exceptions

tests/fixtures/server_urls.json freezes legacy REST/XML-RPC URL serialization and raw
identifier escapes. Its base rows cover ports, IPv6, subpaths, encoded subpaths, slashes,
spaces, backslashes, dot segments, default ports, query/fragment, malformed and non-HTTP
inputs. Identifier rows distinguish raw encoded-looking data from encoded operation paths.
A null destination means the legacy URL parse fails; it does not authorize eager rejection.

The pinned-library experiment compared 31 bases with 6 operation suffixes (186 comparisons).
Adding the installation separator before parsing preserves spaces and backslashes that
parsing first would alter. set_path preserves existing percent escapes. Segment push uses
different escaping for -_.~ and handles whole dots differently; the existing broad encoder
and invalid-identifier errors therefore remain. D195 permits one shared fallback returning
the old request string for invalid prepared URLs, query/fragment and non-HTTP(S) bases.
reqwest still owns request errors at the existing send/build boundary.

TLS certificate capture in src/tls/tofu.rs and the cached HEAD probe in
src/commands/runtime/shared/connection/tls_trust.rs, including the caller in
src/commands/config/set_server.rs, intentionally target the configured
base itself; adding an API suffix would change trust-probe behavior. They consume reqwest
URL parsing without implementing endpoint extension.

agent-skills/install.sh constructs release archive URLs, and tools/check-release-security-notes.sh
validates advisory links; neither is a Bugzilla server URL consumer. tools/record-demo.sh
uses a controlled localhost fixture's version endpoint as harness plumbing. Functional and
unit fixture servers similarly construct test destinations; they are not production policy.
Embedded skill instructions invoke the CLI rather than implementing another Rust URL parser.
#1429 reconciles this inventory and documents any further justified exceptions when it adds
the enforcement gate; this change does not create a competing enforcement implementation.

D196 preserves diagnostic conformance for the moved validation error by adding
src/server_url.rs to tools/http-diagnostics source coverage. Its existing roots remain;
the same reviewed expression, occurrence count and rationale move to the new source site.
This extends the existing diagnostic gate, not #1429's later URL-ownership enforcement.

Bug URL and see-also payloads, saved query URL filters and template URL fields are
resource data, not installation bases. Their owners are the existing types/bug,
types/query.rs and types/template.rs models, commands/bug, commands/query and
commands/template handlers, and output/resources/{bug,query,template}.rs writers.
Retain their resource-level validation, serialization and projection rather than applying
server-base normalization to those values.

#1427 migrated hostname mechanics in model, connection target, search warnings,
imported profile naming and host-specific authentication to server_url::hostname.
Discovery keys and state comparisons use endpoint_key/same_endpoint through
ServerConfig. Target pin and auth writes delegate to matches_endpoint; existing
capability, field-catalogue and detection callers continue using discovery_for.
Bug view delegates inline validation and raw joining to inline_web_base and
bug_web_url. Only inline input is serialized first (ADR0230); named links retain
raw configured spelling. Scheme extraction retains invalid-input probe eligibility.

Search URL imports already own a parsed URL: host_str stays borrowed, with the
existing missing-host error and saved metadata. Bugzillarc retains specialized
URL/authority grammar and exact-string alias reuse; only profile name derivation
uses the shared hostname. Credential command caching receives server.url verbatim
(src/credentials/mod.rs) and compares it exactly (src/credentials/command.rs).
No endpoint helper is used at that boundary. Shared profile_bases, endpoints and
web_links cases distinguish these operations independently of request joining.

Origin/display mechanics in src/server_url.rs compare parsed tuple origins, not hostname
selection or lexical endpoint identity. TLS intentionally retains its HTTP-to-HTTPS upgrade
predicate: its host/port guidance rule differs from same-origin redirect authorization.
It also retains initial-history selection and the ten-entry limit. Diagnostic formatting
preserves the library's opaque-origin serialization; opaque origins still cannot authorize
redirects. HTTP keeps its typed diagnostic facade, capability keeps label slash trimming,
and client keeps its invalid-parse fallback. None of these display strings build requests.
Shared base rows now include literal origin/display expectations; origin pairs are consumed
by shared mechanics and the TLS adapter tests. ADR0233 records this boundary.
