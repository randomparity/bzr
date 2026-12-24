# ADR 0254: Inspect installed skills through held filesystem handles

## Status

Accepted (2026-12-23), under the approved #1444 scope.

> **Superseded by [0269](0269-inspect-below-resolved-root.md)** (2026-12-24) for links at or above
> the selected root only.

## Context

Bundled inventory cannot establish whether installed copies match the binary.
The read-only inspector must share install paths/ownership policy, compare actual
content, report foreign entries and continue, and avoid following links/reparse
points while another local process can change paths.

## Decision

Keep inventory metadata and installer mutation behavior unchanged. Reuse installer
destination resolution and sentinel parsing through crate-local access. Add private
read-only platform readers: Unix held directories with relative open/enumeration;
Windows RootDirectory-relative opens rejecting reparses and handle enumeration.
Retain the inspected root from ownership validation through content comparison.
Under D272, ordinary Windows parent paths are normalized with filesystem-free
`std::path::absolute` before held traversal, preserving drive/UNC roots and verbatim
behavior. Unix traversal is unchanged. Non-Unicode selected roots fail with input
exit 7 rather than producing a lossy target string.

Expose optional agent plus exactly one scope through `skills list`; add installation
layout/path/status entries using installed/outdated/missing/foreign. Metadata
version/commit alone is not drift. Compare payload names/bytes and directory shape.
Propagate genuine filesystem errors, continue past foreign entries, and do no writes
or locking. The observation can mix concurrent ordinary file changes. Schema4.0.12
records the additive result contract.

## Consequences

The existing windows-sys dependency enables its three approved feature modules;
there is no new dependency or toolchain floor. Platform code and native Windows
tests are necessary. Users receive observations rather than an atomic snapshot or
publisher authentication. Installer mutation paths keep their current semantics.

## Considered & rejected

- **Path-based metadata checks followed by reads.** verified: the frozen #1444
  charter requires held directories/handles and relative enumeration/opening;
  path-based-only reads omit that approved contract.
- **Take installer locks.** judgment: violates the approved no-lock observation
  contract and would let listing mutate installation directories.
- **Compare only sentinel version/commit.** verified: #1444 Expected and D37/D38 in
  the frozen charter require actual-content comparison; metadata is provenance.
- **Leave bundled-only listing unchanged.** verified: live #1444 Expected requires
  scoped installed-state reporting after #1443, so this does not meet the outcome.
