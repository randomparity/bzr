# Verification guidance refresh — #1193

## Problem
The timing table is stale and the blanket functional rule spends container runs on
changes that cannot affect the binary or harness. The operator approved the narrow exemption.

## Scope
Keep AGENTS.md as guidance owner and CLAUDE.md as its symlink; no caller migration.
Refresh the five existing timing rows from sequential warm runs with host class and date.
Replace fixed timeout advice with guidance based on observed cost, cold builds and contention.
Exempt only changes confined to Markdown, .gitignore, comments or rustdoc when both
compiled binary and functional harness remain unchanged. Embedded skills content and harness
changes remain subject to functional testing regardless of extension. Existing user-facing
phase coverage and non-exempt full-run requirements remain.

## Success
The five rows have current observed times and honest scopes. Guidance explains how to budget
without promising a fixed runtime. The exemption excludes binary/payload/harness changes.
CLAUDE.md remains a symlink. This PR runs functional tests under the pre-change policy.

## Failure model
- Actors and deployments: repository contributors and agents following local verification guidance.
- Invariants and assets: preserve binary and harness coverage; accurate measurement provenance.
- Accepted failure classes: host-to-host timing variation, bounded by labeling observations;
  cold builds are outside the warm samples and explicitly require additional budget.
- Covered elsewhere: executable correctness by make check-commit and functional-test;
  embedded payload packaging by existing skills checks. No deferred findings.

## Threat model
- Added boundaries: none. Widened boundary: permission to omit a functional run for inert changes.
- Actors: contributors classify their own diff; maintainers review that classification.
- Control: both allowed edit classes and unchanged binary/harness are required; extension alone
  cannot exempt embedded payload or executable harness changes.
- Outside scope: deliberate contributor misrepresentation; repository review remains its owner.

## Validation
Use recorded successful commands and elapsed times, inspect scopes against Makefile recipes,
and inspect the diff for payload/harness changes. No prose snapshot tests: human guidance and
observational timing values have no executable consumer whose behavior can fail meaningfully.
Run make setup, make lint, make check-commit and make functional-test; final clean candidate
push hook owns the additional full local make test run.
