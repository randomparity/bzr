# Explicit workflow toolchains (#1194)

## Problem and scope

Seven installer steps imply stable while checkout policy selects MSRV. Operator decision:
“Use 1.89.0 for functional tests and stable for releases and publishing”.
Frozen charter: issue #1194, token q1194-017c888d. No exclusions or narrowing.

## Design and success

Functional tests select 1.89.0 at workflow environment and three installer inputs; release
selects stable at workflow environment and four installer inputs. Reuse ci.yml's verified
dtolnay v1 SHA and comment. Explicitly select stable in the PowerPC Docker container.
Preserve targets, dependencies, features, artifacts, permissions, triggers and publishing gates.
No ownership transition: existing cargo/cross callers inherit workflow environment.
Installer inputs alone lose to the checkout pin; changing that pin would violate MSRV policy.
An alternative cargo +stable at each call is more repetitive and can miss nested invocations.
Add a structural regression guard to the existing release-workflow recipe, with mutations.

## Failure model

- Actors and deployments: functional GitHub jobs; release Linux, macOS and Windows runners;
  PowerPC Linux QEMU; trusted maintainers author workflows.
- Invariants and assets: functional MSRV proof; stable release compiler; release targets and
  publishing ordering/credentials unchanged.
- Accepted failure classes: future stable regressions, by operator choice; no real release or
  publishing execution in this task.
- Covered elsewhere: actionlint/zizmor own workflow validation; existing publication tests own
  ordering; functional harness owns CLI behavior.

## Threat model

- Boundaries: existing installer download and credential-bearing release jobs; none widened.
- Actors: trusted repository configuration; external upstream actions and dependencies.
- Controls: reuse verified SHA pin; preserve permissions/secret placement; inert fixture tests.
- Outside this change: upstream compromise and mutable image provenance retain existing policy.

## Validation

Focused red/green checks cover seven inputs, SHA/comments, workflow environments and container
override. Mutations must expose missing/wrong selections. Real rustup/rustc probes from the
checkout prove precedence. Run setup/baseline check-commit, lint, actionlint, zizmor,
pre-commit check-commit, push-hook full suite and frozen-commit functional-test.

Container validation uses the same image, transferred checkout pin and compiler-selection
argument on the native host architecture; the Podman VM cannot mount this host checkout path. Full PowerPC release execution is not run locally; unchanged QEMU/target
machinery remains a release-matrix validation limitation disclosed in the PR.
