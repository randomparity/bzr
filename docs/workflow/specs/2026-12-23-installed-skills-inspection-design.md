# Installed skill inspection

## Problem and authority

[#1444](https://github.com/randomparity/bzr/issues/1444) extends the bundled-only
listing from #1443. Authority is the complete [frozen charter](https://github.com/randomparity/bzr/issues/1444#issuecomment-8013628352).
Root approved: “Approve read-only installed skill inspection and schema 4.0.12”.
D272 approved: “Approve both path corrections and verification”.
D231 also approved: “Include the existing inventory integration assertion”.
D37/D38 define content-based statuses and foreign continuation; D244/D250 approve
held Unix/Windows readers, no lock/write, and observational concurrency.
[ADR 0254](../../adr/0254-installed-skills-inspection.md) records the reader boundary.

## Scope and ownership

A clean extension keeps `inventory()` as the embedded-only source of metadata and
hashes, with an empty `installations` array. An explicitly scoped collector adds
installation records. The existing description parser, digest framing, ordering,
source provenance and offline resolver isolation remain the #1443 implementation.
The installer keeps destination and sentinel policy; expose those helpers and
constants within the crate without changing installer mutation paths. A private
Reader module owns no-follow filesystem operations. No ownership migration or
compatibility path is needed.

Add optional list arguments beside install: `--agent` requires exactly one of
`--global` or `--project PATH`; either scope requires agent. An unscoped invocation
resolves no filesystem root. Global resolves home only; relative project resolves
current directory only; absolute project resolves neither. Do not canonicalize
inspection roots: traverse their path components with held handles. On Windows,
first use filesystem-free `std::path::absolute` normalization for ordinary paths;
preserve drive/UNC roots and verbatim behavior. Unix traversal stays unchanged.
Reject selected non-Unicode roots with input exit 7 before inspection so string
paths identify the observed targets. Existing
installer scope resolution and validation remain unchanged.

## Public contract

C1. List accepts agent values standard, bob, codex, claude and all. The first three
select the `.agents/skills` layout; claude selects `.claude/skills`; all selects
agents followed by claude, reusing installer destinations. Project and home roots
are absolute before reader traversal; missing home or relative home is an input
error. Missing inspection target components produce missing records; link/reparse
components produce foreign records. Paths identify each selected skill target.

C2. A record adds `installations`, empty without inspection; each entry has exactly
`layout`, `path` and `status`. JSON keeps the existing envelope/array, NDJSON one
bare record per skill. Unscoped table columns stay unchanged; scoped table adds
layout, target and status while retaining metadata. Publish the additive schema
change as 4.0.12, updating direct hard-coded consumers and command references.

C3. Within each selected target: absent is missing; an existing non-directory,
linked/reparse entry, unsupported node, missing/oversized/malformed ownership
sentinel, or sentinel for another skill is foreign. Use the install sentinel
parser, including its existing BOM, newline and required-field rules. A managed
root is installed exactly when payload relative paths, file bytes and directory
shape match the embedded payload, ignoring only its root ownership sentinel.
Different sentinel source-version/source-commit values do not establish drift.
Added/missing/changed payload or changed file/directory type is outdated. A linked
payload/sentinel is foreign. Foreign takes precedence over outdated within a
managed tree. Continue to other skills/layouts after foreign; do not read payload
contents of an unowned target.

C4. Hold the directory object from sentinel validation through payload traversal.
Enumerate and open child names relative to that handle. Unix uses existing rustix
`open`/`openat` with NOFOLLOW/NONBLOCK and `Dir::read_from`; Windows uses existing
windows-sys `NtOpenFile` with RootDirectory/OBJ_DONT_REPARSE/FILE_OPEN_REPARSE_POINT
and handle-based directory enumeration. Check resulting metadata before reads.
Walk directories iteratively to avoid recursion controlled by installed paths.
Read expected files up to expected byte length plus one; bound sentinel reads to
16 KiB plus one. Compare content bytes, not timestamps or metadata provenance.

C5. Errors from actual open, metadata, enumeration and read operations propagate
with the operation, offending target path and an inspection remedy. Missing
payload during concurrent traversal is outdated; missing target is missing;
unsafe nodes are foreign. Only actual missing child lookups count as absence;
Windows unavailable drive/share errors and metadata/read failures remain errors.
Scan observed managed tree entries after a difference
so a later foreign node or genuine error is not hidden by an earlier mismatch.
No path-based follow-up opens, directory creation, lock acquisition, install,
repair, removal, config loading, credential access or Bugzilla request occurs.

## Failure model

- Actors and deployments: local CLI operators and automation on the repository's
  supported Unix and Windows filesystems; isolated synthetic fixture roots in tests.
- Invariants and assets: no link/reparse traversal or listing writes; actual-content
  status; preserved bundled metadata; visible filesystem errors; schema compatibility.
- Accepted failure classes: concurrent writers can yield a mixed observation,
  because listing has no lock or atomic snapshot promise. Filesystem/OS resource
  failures are reported. Informational sentinels and hashes do not authenticate
  publishers. OS-managed read access-time changes are outside listing writes.
- Covered elsewhere: installation/repair/removal/locking and standalone installers
  belong to installer maintainers; real credentials/keychain belong to the operator;
  canonical embedded payload validation belongs to build.rs and #1443 metadata tests.

## Threat model

- Added boundaries: caller-selected installation paths and untrusted installed names,
  sentinel bytes and payload bytes enter read-only inspection. Widened boundaries:
  the existing list output and schema include installation observations.
- Untrusted parties: another local process may replace or rename directories,
  introduce links/reparse points or alter installed files while listing runs.
- Controls: traverse each component without following links, retain handles across
  validation/comparison, use relative child operations/enumeration, reject special
  nodes before reads, bound reads, share ownership policy, encode through Writers.
- Outside this model: authenticating an arbitrary sentinel/publisher and preventing
  concurrent ordinary file mutation. No atomic state guarantee is made. No actual
  credentials or keychain data are used in verification.

## Success and validation

C1: parser cases cover every agent, unscoped listing, missing pair and conflicting
scopes; injected resolvers prove only the selected root is consulted and installer
is never called. C2: output and schema tests cover empty/scoped arrays, exact fields,
status/layout enums, table fields, JSON/NDJSON agreement and version consumers.
C3: synthetic managed fixtures prove all four statuses, unchanged bytes with old
metadata, extra/missing/nested/changed content, foreign continuation and precedence.
C4: native platform tests retain a renamed directory, reject component/sentinel/
payload links and Windows reparse points, and verify handle-relative enumeration.
C5: actual permission/share failures and a write-only fixture handle prove OS read
error propagation with context; before/after filesystem snapshots prove no writes.
The existing binary integration fixture requires six fields and empty installations,
preserves LLVM_PROFILE_FILE and its strict directory proof, and uses synthetic roots.

Run focused red-green checks before implementation, then check-commit, lint and
skills-test sequentially. Existing Windows CI explicitly checks reader/inventory
test presence and runs both modules. Extend credentialless phase18c with all
statuses, selector errors, JSON/NDJSON/table output, missing-root preservation and
content/no-write observations. Run the full three-version functional matrix on
root-coordinated private images. Independent design/scope/branch/security reviews
remain required. No new model, prompt, classifier or agent workflow is introduced;
the embedded reference updates describe the tested CLI contract.
