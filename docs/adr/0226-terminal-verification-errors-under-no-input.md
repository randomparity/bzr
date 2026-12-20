# ADR 0226: Terminal verification errors under no-input

## Status

Accepted (2026-12-20), per operator Decisions138–141 for
[#1332](https://github.com/randomparity/bzr/issues/1332#issuecomment-7886728430).

## Context

The no-input policy reports certificate verification refusals without prompts or
implicit trust. Classification after command dispatch can miss an error already
consumed by an optional authentication comparison, retry or protocol fallback.
ADR0056 treats inconclusive comparison legs as evidence to keep the method
valid_login already proved. ADR0052 lets the extensions path try another protocol
after any error. Optional attachment metadata and capability remapping can also
replace the original error. The operator authorized bounded exceptions for
recognized verification refusals under no-input.

## Decision

Under no-input, recognized certificate verification errors terminate the request
recovery path before optional auth comparison, retry, protocol fallback or the
named server/capability remapping can replace them. This includes the final
XML-RPC extensions error and the optional attachment-size fetch. Ordinary mode
and unrelated inconclusive, metadata or transport errors keep
their existing behavior. Apply the existing keyword and pin/issuer marker rules
only to the underlying transport cause, excluding the request URL from both the
terminal decision and typed mapping. Already typed pin/issuer errors remain
recognized. Retain the original non-pin error object/URL and existing typed errors;
diagnostics use the already resolved server name. Ordinary classifiers stay intact.

Propagate a private policy through existing connection/client and request owners.
Public constructors and config structs remain unchanged. This does not accept a
certificate, change a pin or alter established TLS library guarantees. Existing
batch and post-create recovery outcomes retain ADR0063 and ADR0012.

## Alternatives

- Classify only the final error. verified: `git show 221534ae:src/lib.rs` places
  classification after resource dispatch, while the lower recovery paths can
  already have consumed the refusal. This cannot enforce the chosen behavior.
- Disable all retry and fallback under no-input. judgment: changes unrelated
  recovery beyond the operator's bounded exception.
- Add a public client configuration field. judgment: a private setter supplies
  the policy without changing public construction or persisted configuration.

## Consequences

An automated invocation may fail where a later attempt would have succeeded.
Synthetic sequence tests prove that deliberate choice and preserve ordinary and
unrelated recovery controls. Secret input and credential storage policies remain
with their existing owners. No ADR index is changed by this work.
