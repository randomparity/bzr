# Distinguish hidden blockers from clear dependencies

## Problem and scope

A user deciding whether to proceed needs a reliable answer even with partial
access. For #1530, test the candidate that #1514 will ship against the two
existing disposable projects. [ADR 0283](../../adr/0283-bug-blockers.md)
already defines the decision. Keep CLI behavior, standalone #1522, the fixture
and the functional matrix unchanged.

## Global Constraints

Use one selected executable, pinned bzr-live, existing uv Python 3.11 triage
and 3.13 canonical environments, and local Docker Compose on macOS and Linux.
Keep Rust 1.89.0, the packaged x86_64 Linux executable and both 180-minute
job limits. Add no dependencies or public options.

## Design and success

1. After #1522 proves identity, group membership, public root and clear
   control, member access and nonmember denial, check JSON `bug blockers`
   before #1529 writes. The member sees one confirmed leaf on the exact path.
   The nonmember sees no rows, incomplete, with inaccessible on that path.
   Reuse the same key in a temporary REST profile without email, as in
   functional 08e. Require undetermined with credential proof failure.
   Anonymous access would allow inaccessible. The clear control must be
   complete and empty without issues.
2. Preserve the storefront to export depth-three links check. Its paths can
   follow inverse edges. By release analysis the tracker dependencies are
   already resolved. Instead, after active triage restore, resume the same
   journal through canonical event 711. As Rosa, verify the open chain
   shipping → warehouse → cart → inventory across fulfillment and storefront
   against the active triage IDs. At depth two the unread third hop must
   give a depth limit and unknown children on cart. At depth three require
   the full chain, known children and complete traversal. After event 1106
   verify inventory is fixed, only two blockers remain and cart is a leaf.
   Resume normally to the remaining strict boundaries.
3. Require separate evidence for both cases in the shared runner and the
   package verifier. Fail before the next stage on missing or repeated
   evidence or failed commands. Keep the existing rollback and cleanup paths.

## Failure model

- Actors and deployments — local operator, weekly and manual CI, release CI.
- Invariants and assets — correct access, paths, open or closed state,
  completeness, selected candidate, private keys and replay continuity.
- Accepted failure classes — none for these observations at this pin.
- Covered elsewhere — cycles and read budgets by #1507, installed analysis
  by #1531, baseline and rollback by #1522 and #1529.

## Threat model

- Boundary inventory — add one private email-free profile. Extend existing
  subprocess and marker handling to blocker responses and two replay stops.
- Actor model — trusted local operator, runner and pinned fixture. Treat
  CLI and server output as fallible and private.
- Controls — temporary home, explicit config, environment key, loopback URL,
  captured argument-vector calls, exact records and fixed public stage names.
  Keep candidate digest checks, strict acceptance and disposable cleanup.
- Out of scope — malicious executable or host, which already controls the run.

## Validation

Change one reader, path, issue, child state, resolution or marker at a time.
Require failure and safe diagnostics. Verify a real bad report on disposable
triage and a successful canonical replay with the four strict stops. Keep
the existing checks for cleanup failures and a mismatched release binary.
