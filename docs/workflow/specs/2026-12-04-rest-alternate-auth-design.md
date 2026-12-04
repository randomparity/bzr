# REST alternate authentication eligibility

Issue #1071, scope `q1071-ad4d82a0`.
Decision [ADR 0124](../../adr/0124-rest-alternate-auth-eligibility.md).

## Problem

The generic REST transport applies alternate credential placement independently in
each transient attempt and can apply it to pinned auth or state-changing operations.
The operator approved one query-to-header alternate for proven read-only unpinned
operations. Initial refusal classification landed as ADR 0123.

## Scope

Carry the existing profile pin observation from connection resolution into the
client's REST fallback policy. A standard query-key client on the unpinned named
or inline connection path can qualify. The low-level constructor defaults to no
allowance and receives an internal opt-in only from that connection path. The
absence of a pin alone supplies no permission for unsupported credential types.
Only a parseable base URL suited to the existing REST path construction can qualify.
A configured query or fragment makes that route uncertain, so it gets no allowance.
Ordinary REST subdirectory bases and initial URL behavior are preserved.

The existing REST request helpers and resource call sites identify read-only
operations. Eligibility follows the resulting request. A dynamic selector that
can lose its route identity during URL construction uses ordinary sending and
keeps its existing initial request and error behavior. Bug search with opaque
parameters also uses ordinary sending because the CLI does not establish their
operation semantics. Login and logout use GET to change session state, so they go through
the ordinary sender with no alternate permission. Mutations and operations without
classification use the same default sender. Strict operations use their existing
single-attempt path. The generic transport retains ownership of credential
placement, initial and alternate response selection, and retry accounting.

## Success

1. In one call to the generic REST sender, a replayable and buildable GET or HEAD
   marked read-only may spend one allowance when using automatically selected
   query-key auth and receiving an eligible initial 401 under ADR 0123. No other
   supported operation/auth combination can spend it. Query auth is removed from
   the alternate request while other query values and request semantics survive.
2. Ineligible requests go through ordinary response classification. An eligible
   initial refusal body uses the existing bounded reader and ADR 0123 classification.
   A still-eligible response can start the alternate. A known policy refusal,
   unreadable body or oversized body keeps its established error representation.
3. The alternate's 401/403 behavior retains ADR 0057 selection. An authentication
   code or unusable or inconclusive alternate body keeps the first 401 for that
   attempt. A classified policy refusal from the alternate is surfaced. Other
   statuses follow the existing outer loop. Builder/header conversion errors and
   alternate send errors retain established propagation.
4. Transient retry predicates, budget and backoff retain ADR 0104. Each retry uses
   the original configured method. After spending the alternate allowance, an initial
   401 on a later attempt follows ordinary response classification. The allowance
   is independent of the transient budget and scoped to a single call to the generic
   REST sender. Per-command or Hybrid resource dispatch may make separate sends.

## Failure model

- **Actors and deployments**
  - Local CLI and library call sites on configured Bugzilla or a disposable fixture.
  - Credentialless commands and authenticated clients using named or inline targets.
- **Invariants and assets**
  - Post-refusal method choice, API key placement, and mutation/session semantics.
  - Existing initial errors and the existing transient retry contract.
- **Accepted failure classes**
  - An initial header refusal can now surface where another placement historically
    recovered. Existing detection and explicit query selection cover legacy operation.
  - A later initial refusal can become the command's result once a prior attempt
    spent the alternate allowance. This is the approved per-send bound.
- **Covered elsewhere**
  - Initial refusal classification #1070, transient retry policy #1016 and common
    transport #1052. Hybrid user create protocol choice belongs to #1108. Its
    dispatch policy and the other Hybrid callers still use the returned error.
  - #1054 covers auth pin persistence and recovery assembly. #1092 covers TLS trust
    classification. The per-send guarantee covers the observed pin and prepared REST auth.

## Threat model

- **Boundary inventory**: Existing profile-to-client pin observation, caller-to-sender
  operation intent, HTTP response to retry control, and credential use in the HTTP
  request. New and widened trust boundaries are empty.
- **Actor model**: The profile operator sets credential placement. The endpoint
  and intermediaries control response status and body. Internal callers classify
  operation intent and establish route identity. The transport checks known
  methods and request replayability.
- **Controls**: The connection uses the existing pin observation. The client requires
  a parseable base without a query or fragment before enabling alternate eligibility.
  URL normalization cannot broaden an operation's opt-in. The sender defaults closed, uses the
  existing bounded refusal parser and avoids adding credentials to the alternate URL. It applies
  the existing URL sanitization,
  diagnostic label and error classification on response and send failures.
- **Out of scope**: Detection and TLS recovery, redirection, wider redaction, and
  protocol-level fallback. A pin observed at connection resolution is sticky for
  that client's alternate eligibility; this contract does not cover discovery or
  TLS recovery probes, the method they ultimately prepare, or TOML persistence.

## Validation

Focused local tests cover the permission matrix, pin propagation, query removal,
preservation of error branches and one-alternate accounting across retry iterations.
Use fixed harmless reads for successful evidence. Exercise named explicit methods,
ordinary automatic detection and the credentialless path in the existing restricted
Bugzilla fixture on bz50, bz52 and bz53.
