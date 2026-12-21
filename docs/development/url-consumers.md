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
| src/config/model.rs | Hostname selection, independent of path, port and scheme; #1427. |
| src/config/discovery.rs | Endpoint identity ignores only trailing literal slashes; #1427. |
| src/commands/runtime/shared/connection/target.rs | Config/inline connection identity and host extraction; #1427. |
| src/commands/auth.rs | Captured endpoint identity before storing auth state; #1427. |
| src/commands/runtime/shared/field_catalogue.rs | Consumes endpoint-bound discovery; #1427. |
| src/commands/runtime/shared/capability.rs | Endpoint-bound persistence #1427; inline safe display #1428. |
| src/commands/runtime/shared/connection/tls_trust.rs | Host/scheme eligibility for existing trust decisions; #1427. |
| src/commands/config/import_bugzillarc.rs | Imported URL parsing/host naming with specialized input rules; #1427. |
| src/commands/runtime/input/url_parser.rs | Search URL import and hostname metadata; #1427. |
| src/commands/bug/search.rs | Compare imported and resolved destination hostnames; #1427. |
| src/commands/bug/view.rs | Named/inline web links, with ADR0230's inline-only validation; #1427. |
| src/tls/mod.rs | Redirect same-origin policy uses scheme/host/effective port; #1428. |
| src/http.rs and src/client/mod.rs::safe_base_url | Redacted diagnostic origin/path rather than request URL; #1428. |
| src/client/transport.rs | Consumes safe display; auth-query removal already uses library query pairs and retains its specialized auth policy. |
| src/bugzilla_auth.rs | Host-specific Bearer policy; existing policy retained, hostname reuse considered by #1427. |
| src/error/recovery.rs | Existing inline retry-eligibility predicate; specialized policy retained rather than generalized endpoint equality. |
| content/skills/bzr-dependency-analysis/scripts/collect.py | Embedded custom-URL validation and query classification; #1429. |

Hostname selection, endpoint identity and redirect origin are intentionally distinct.
Changing one to another can change server selection, credential routing or discovery binding.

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
src/commands/runtime/shared/connection/tls_trust.rs intentionally target the configured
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
