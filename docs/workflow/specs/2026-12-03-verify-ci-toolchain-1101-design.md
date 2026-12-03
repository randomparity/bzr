# Pin the Rust installer independently of the compiler

Main CI installs Rust eleven times. The historical action revision embeds
Rust 1.89.0, but its generated upstream branch has moved. Online zizmor reports
an ancestry error and a version-comment warning at each installation.
[Issue #1101](https://github.com/randomparity/bzr/issues/1101) covers main CI.
[PR #959](https://github.com/randomparity/bzr/pull/959) verified a generated
revision for the dependency-policy workflow.

## Decision

Use the upstream default branch's signed commit
`df2a88e9fe4098bad09cb42c3dec7187f15861fc` at every main CI installation.
GitHub verified the signature, and the upstream Git ref advertised this exact
SHA on 2026-12-03. Use the ref comment `master` and pass the literal action
input `toolchain: 1.89.0` on each call. This revision requires the compiler
argument and forwards separately supplied targets and components to rustup.
The immutable action revision and compiler version can be verified separately.
[Upstream action](https://github.com/dtolnay/rust-toolchain/blob/df2a88e9fe4098bad09cb42c3dec7187f15861fc/action.yml)

Retain all job names, platforms, target triples, components, permissions,
cache keys, and test commands. Update the local toolchain comment to describe
the explicit CI selection. The operator owns other workflows, compiler policy
and branch protection.

## Failure modes and verification

A missing or mistyped toolchain selects the wrong compiler or stops the job.
A dropped target or component can fail only on its specific platform.
Normalize the candidate's installer SHA and remove only the new compiler
argument, omitting a newly empty input map. Compare the entire parsed result
to the base. Check all eleven literal compiler values and all eleven ref
comments separately. Remove one input in a private copy to prove rejection.

Require actionlint and authenticated online zizmor to pass on main CI, with
both ancestry and ref-comment audits enabled. Record the ref at audit time.
If master advances before acceptance, reassess upstream evidence. Require
local lint, tests, Docker functional tests and the applicable hosted checks
to pass on the published candidate. Record any conditional job skip and the
installation coverage it leaves open.
