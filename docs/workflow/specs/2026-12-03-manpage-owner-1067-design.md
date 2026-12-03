# Manpage generator ownership (#1067)

## Scope

Record the bounded ownership comparison and active callers in
`docs/dev/manpages.md`. Retain `xtask`, its arguments and every caller.
The campaign dispatcher approved retaining this interface after comparing the
alternatives, grounded in accepted ADR-0001 and current release consumers.
Stale generated-output removal belongs to #1066.

## Design

The root crate owns the clap command tree; `xtask` owns development-time roff
rendering. Keep that boundary. Document the existing `make man` entry point,
the explicit CI/release invocation, and the advisory-triage dependency root.

Compare retaining the separate package with a root-package optional binary,
a development example, and a hidden product subcommand. The comparison must
distinguish observed behavior from tradeoff judgments. No new interface,
package restructuring, dependency change or caller migration is warranted.

## Failure model

Accepted: documentation can misstate callers or feature isolation; check each
claim against manifests and direct consumers. Existing generation errors and
output ownership remain unchanged and are outside this documentation change.
Deployment: local generation, Linux CI/release manpage jobs, and Intel macOS
Homebrew source installs.

## Validation

- Mode: task-test-not-applicable. The changed contract is human-readable
  ownership guidance with no executable consumer; no wording snapshot or
  invented behavioral test would establish that the comparison is sound.
- Inspect every named caller and run the existing generator through `make man`
  and the CI/release argument form into independently empty output directories;
  compare their generated file sets and bytes.
- Run repository guards and the required container functional tier before PR.

## Success

A maintainer can identify the generator owner, find each active caller and
understand why the existing boundary is retained without changing behavior.
