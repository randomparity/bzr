# Measuring Bugzilla field reversal (#1503)

## Problem

An accepted second write can leave an altered bug or change a neighbour.
[ADR 0288](../../adr/0288-undo-field-evidence.md) sets the evidence standard
for #1508. ADR 0285 permits confirmed writes with missing receipts.

## Global Constraints

Use raw REST on fresh local stock functional images for Bugzilla 5.0, 5.2 and 5.3.
Use synthetic data and existing fixture tools only. Preserve CLI, schemas, normal
functional phases, confirmation, dry run and collision handling (#1500 R1–R6).

## Scope and method

One opt-in experiment owns measurement and its catalogues. Reuse the functional
runtime selector and images. Launch disposable containers without networking
or published ports, since the normal start path can reuse a running instance.
Run curl on loopback inside each instance. Seed only fixtures using stock
administration, matching the suite's SQL approach for missing setup APIs.
No production caller moves. No receipt or undo implementation (#1502, #1508).

* C1. Reconcile UpdateBugParams, BUG_FIELDS and each live field/bug catalogue
  (ADRs 0053, 0062). Group aliases explicitly. Separate controls, read-only
  and other operations. Unknown fields outside this survey remain unsafe.
* C2. On fresh bugs compare typed current values before, after and following
  an attempted inverse. Include PUT changes, history deltas and comment effects.
  Exercise comma-bearing values, requestee flags, workflow and duplicates,
  product moves, groups, custom data and link counterparts. Distinguish missing
  evidence, refusals, ignored writes and genuine changes. An inverse may use
  prior snapshots to diagnose loss. Count it as receipt-reversible only when
  the original value is unambiguous from the receipt and current state.
  Check the entire receipt against ADR 0285 and its reader. Require a single
  matching bug, valid timestamp and string added/removed pairs for every change.
* C3. For both dependency directions, add then remove an edge. Observe both
  bugs across distinct server seconds, check the source clock advanced past
  both prior clocks, and retain relative clock observations for the peer.
* C4. Explain the safe set, precise conditions, irreversible effects, batch
  guards and whether to proceed in ADR 0288 after the three runs.
* C5. Compare reruns to checked-in synthetic evidence. Unexpected REST errors,
  invalid shape or version, failed setup and incomplete runs must fail visibly.

## Failure model

- Actors and deployments
  - Local maintainer, trusted disposable functional images and runtime.
- Invariants and assets at stake
  - No shared state or credentials. No false exact reversal or hidden failures.
- Accepted failure classes
  - A forced host shutdown may leave a disposable container for manual cleanup.
  - Different server configuration can change results, so do not generalize.
- Covered elsewhere
  - Receipt capture and later collision checks belong to #1502 and #1508.

## Threat model

- Added boundaries. Operator selects a stock image. Runtime supplies a container
  ID. Loopback serves JSON to a host script. No widened production boundaries.
- Trust the local operator, engine and stock images. Treat malformed responses
  and unexpected fixture values as possible even on a trusted server.
- Restrict versions, use argument arrays, no pulls or redirects, bounded calls,
  isolated network, synthetic key only inside fixture requests. Publish selected
  synthetic fields, no headers or raw errors. Remove only the created ID on exit.
- A compromised runtime or substituted image is outside this local experiment.

## Validation

Run focused malformed-input and evidence checks plus the experiment on three
real containers. Verify a changed expectation fails. Check the inventory against
the current sources and each observed catalogue. Review documented classifications
against observed values, receipt contents and history. Run the default full
functional suite separately.
