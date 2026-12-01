# Restore dependency policy on Rust 1.89 — #954

## Problem and authority

Unversioned cargo-deny installation selected a tool requiring Rust 1.95.
The operator approved cargo-deny 0.21.0 and later “Approve the url update in #954”
after the installed tool reported RUSTSEC-2026-0592 against url 2.5.8.
The complete scope is recorded in #954's latest WORK:SCOPE (q954-15617e90).

## Scope and design

Pin the existing workflow and release-guide install commands to cargo-deny 0.21.0.
Change the existing exact url requirement to 2.5.9 and update that package in the root
and excluded fuzz workspace lockfiles, including its required form_urlencoded 1.2.3
minimum. Preserve Rust 1.89 and existing deny policy.
No new entry points, dependency abstraction, ownership transition, or compatibility path.
An MSRV bump or advisory waiver would contradict approved exclusions; no ADR is needed
because the operator selected the bounded versions rather than delegating a tradeoff.

## Success

The isolated cargo-deny 0.21.0 install succeeds under Rust 1.89. Root policy, locked
fuzz metadata and fuzz policy succeed with the approved url patch. Existing unit,
integration, lint and default Bugzilla functional checks cover compatibility.
Record installation separately from policy evaluation; report unrelated gate failures.

## Failure model

1. Actors/deployments: contributors and release operators using Rust 1.89; GitHub's
   Ubuntu dependency-policy job; the CLI and fuzz package consuming url.
2. Invariants/assets: locked graph reproducibility, advisory enforcement, existing
   CLI URL behavior and supported toolchain; no waiver or default-feature change.
3. Accepted failures: registry/network outages and unrelated advisory/CI findings
   remain visible blockers, rather than being hidden or repaired without authority.
4. Other owners: maintainers own unrelated CI/action repairs and MSRV decisions;
   #955 owns its original Dependabot update set and other dependency updates.

## Threat model

The existing crates.io-to-install/build boundary selects third-party source; no new
boundary or widened permission is introduced. Registry publishers control that source;
CI and local operators trust crates.io checksums and the existing action checkout.
Exact selected versions, locked installation and both checked lockfiles constrain
resolution; cargo-deny preserves advisory/license/source policy enforcement.
The existing URL parsing boundary consumes operator/server input; the url patch fixes
nested blob-origin recursion. Existing tests and live Bugzilla exercise CLI behavior.
Compromised registry infrastructure and unrelated action-pin provenance are outside
this patch's controls and remain visible as separately owned concerns.
