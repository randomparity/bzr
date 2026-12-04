# Classify an initial REST 401 before alternate authentication

## Contract

A Bugzilla permission error can arrive over HTTP 401. For an otherwise eligible alternate-auth
attempt, the initial response now determines whether the client sends a second request.
[ADR 0123](../../adr/0123-initial-rest-refusal.md) governs this decision.

| Initial 401 body | Action |
| --- | --- |
| Bugzilla error object with a code other than 300–399 or 410 | Return the original API error and message immediately. |
| Bugzilla authentication error or fully read body with no classifiable code | Apply existing alternate-auth handling. |
| Body exceeds the shared limit or reading fails | Return the ordinary error for that failed read with status 401. |

## Transport and error ownership

Keep the decision at the REST transport boundary. Check existing auth and request-clone
eligibility first. Ineligible responses continue to ordinary status handling. For an eligible
401, consume the body once with the shared bounded reader and the operation name
`error response`. Decode the initial envelope as the existing object-only JsonObject<ErrorResponse> with the
existing code sentinel and auth-code predicate. A positional JSON array gives no named code.
Keep the alternate parser and the ordinary status-to-error conversion on their established
contracts, including when an unclassified initial body ultimately supplies the reported error.
Only construct the original status/body error when it will be returned. The raw body may be
held across the alternate attempt. Each read caps input at 64 MiB independently; a completed
initial body can occupy up to three times its input length after lossy decoding while an
alternate read allocates its own buffer. The design accepts this overlapping lifetime.

Preserve ADR 0057's alternate response precedence. A conclusive alternate response replaces
the initial one, an inconclusive alternate refusal returns the saved initial error, and an
alternate send failure keeps its existing transport handling. Run initial classification for each
eligible initial response under the existing transient retry budget. Strict single-send paths
continue to bypass this machinery.

## Legacy profile behavior

For bz50 and bz52, a legacy pin to header authentication receives a terminal 102 on the
restricted member read. The same pin on bz53 succeeds. Document the explicit query-method
migration in the CLI reference. Change only the existing named server’s TOML auth_method
value, retaining its pin marker, credential reference and TLS state. Verify recovery through
the same migrated alias. Separately exercise a fresh unpinned profile with the
harness email and REST selection. Its normal differential probes select query authentication
on bz50/bz52 and header on bz53. Confirm the selected config value, displayed auth source `detected`, and successful member
read. Select the transport on each read using the global API-mode flag. Previously probed values, untrusted cache stamps and fallback after a probe transport
failure retain their existing connection behavior. The send path never selects a different
initial method on receipt of a 102.

## Failure model

- Actors and deployments — CLI users, automation, configured Bugzilla instances and proxies.
- Invariants — status-aware errors, original refusal precedence, bounded reads and existing
  criteria for eligibility.
- Accepted failures — explicit legacy header pins may refuse legitimate reads. Trusted
  cached methods can be stale. Existing cache handling and profile choices govern recovery.
- Exclusions — replay eligibility (#1071), shared transport (#1052), redaction (#1076)
  and auth discovery (ADRs 0056, 0066, 0069).

## Threat model

A server or its upstream proxy controls the first response, including the claimed reason for a
401. The only new use of these bytes is the local alternate-auth decision. The shared classifier
requires a Bugzilla error envelope and its existing code rules. A proxy challenge, malformed
JSON, or a missing code can still trigger an otherwise eligible retry. This compatibility choice
gives the server influence over when alternate auth is attempted. Method and auth-source
restrictions belong to #1071. No additional request, response-body, or credential logging is
needed. Existing diagnostic policy belongs to #1076.

A failed initial read gives no complete refusal to classify. Use the ordinary status-aware error
mapper, including its bounded preview and the existing response-size category. The transport
must return a terminal error here, including when transient retries were configured.
An initial per-resource code such as 102 remains suppressible for a permissive batch even if
an alternate request could have returned a different code. The saved initial body must survive
an inconclusive alternate response, including a failed read of the alternate body.

## Verification

Count requests with harmless local fixtures and assert the winning error code, message and
status where applicable. Cover authentication band boundaries, policy refusal, missing or
invalid envelopes, truncated or oversized reads and existing retry-result precedence.
Update the permissive batch regression for initial 102. Exercise the CLI's restricted-access
phase on real Bugzilla with a restricted REST account performing a permissive batch read,
asserting the accessible result and the rejected identifier. Keep its credentialless check.
Use local mock request counts for the distinction a stock server's final message cannot show.
