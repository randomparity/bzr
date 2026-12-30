# Check flag queues in a separate triage project

## Problem and scope

People following Bugzilla requests need to know who owes whom a response.
[#1529](https://github.com/randomparity/bzr/issues/1529) brings the #1506
contract ([ADR 0282](../../adr/0282-flag-requests.md)) into #1514's release
checks. The small functional fixture exercises individual directions. A bad
candidate could still include a different pending flag from the same bug or
leave a granted request in a queue.

## Design and success

1. After candidate selection in the common canonical runner, run triage before
   the long replay. Use the same executable, pinned fixture, temporary profiles
   and fresh loopback project as the #1522 launcher. Retain its standalone
   reader check. Reuse the fixture's reader and attachment assertions inside
   the new case while the journal and keys still exist. A second call after
   the standalone case would lose that state. Canonical active triage has its
   own actors and journal and stays separate.
2. At strictly verified `restrict-blocker`, use the journal IDs. The member
   requested review from the nonmember on root. Operator requested signoff
   from observer there. The nonmember requests feedback from the member on
   the notes attachment. Verify these actors and targets directly. Exercise
   default incoming, outgoing and both with each reader's own credentials.
   Require exactly the corresponding pending review and feedback rows, each
   with the opposite login and correct target. Compare modification instants
   across reads. Require a measurable gap between the earlier review and
   subsequent feedback and check oldest first. Equal timestamps would leave
   sorting untested, so fail that setup instead of defining a tie break.
3. Use the private save and restore procedure from ADR 0300. From the same
   pre-attachment checkpoint, create feedback then grant review as nonmember.
   Repeat independently with a clear. Read back the grant versus absence,
   the unchanged unrelated signoff and surviving feedback. Only feedback
   belongs in the readers' queues now. Restore on success or failure, compare
   journal bytes and baseline reads, then discard the separate project.
4. Require successful evidence and cleanup before continuing the weekly,
   manual and packaged gates. Identify failures by stage without exposing
   raw output. Keep the canonical replay and mandatory version tests intact.

## Global Constraints

Use the selected bzr, pinned bzr-live, existing uv Python 3.11 triage and
3.13 canonical environments and local Docker Compose on macOS and Linux.
Keep Rust 1.89.0, the packaged x86_64 Linux executable and both 180-minute
job limits. Add no dependencies or public options.

## Failure model

- **Actors and deployments** Local maintainers and Ubuntu CI on fresh projects.
- **Invariants and assets at stake** Correct user, target, status, order,
  binary, private keys, journal and restored baseline. Refuse failed probes,
  missing evidence, failed restores or failed cleanup.
- **Accepted failure classes** External termination can interrupt cleanup.
  A killed process cannot qualify the candidate. Use existing cleanup guidance.
- **Covered elsewhere** ADR 0298 owns package selection. #1522 owns the
  fixture baseline and #1506 owns the command. #1530 covers hidden blockers.

## Threat model

- **Boundary inventory** Add queue JSON and transition readback. Extend the
  existing private triage launch and checkpoint path to the recurring gate.
- **Actor model** Trust the selected checkout, candidate as executable code,
  pinned fixture and local Docker daemon. Treat CLI results as fallible.
- **Control per boundary** Compare exact rows and dates against known actors
  and resolved targets. Require the same candidate digest around the case.
  Use the profile launcher with fixture keys in the environment. Save and
  restore only inside this run's temporary project. Capture child output and
  report fixed labels, checked identifiers and timings.
- **Explicitly out of scope** Host compromise or malicious executable code
  could rewrite the checks themselves. This test runs trusted local builds.

## Validation

Inject queue, write, rollback, missing-marker and candidate faults. Confirm
the unchanged standalone controls and a full successful replay including
the canonical checkpoints. Follow the [plan](../plans/2026-12-30-live-flag-queues.md).
