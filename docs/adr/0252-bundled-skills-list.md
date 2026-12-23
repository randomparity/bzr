# ADR 0252: Bundled skill inventory digests

## Status

Accepted for #1443 by the root-delegated scope approval.

## Context

Users need to inspect the skill payload compiled into bzr without installing it.
A reproducible content identifier must distinguish path and content boundaries
and remain independent of install destinations and build provenance.

## Decision

Expose argument-free `bzr skills list` with name, description, source_version,
source_commit and sha256 in table, JSON and NDJSON using existing output conventions.
Hash only the selected skill's embedded files, sorted lexically by full relative
path including the skill directory. For each file hash the unsigned 64-bit
big-endian byte length of its UTF-8 path, the path bytes, then the unsigned 64-bit
big-endian content length and exact content bytes. Emit lowercase SHA-256 hex.
Read only embedded data; installed-copy inspection is a separate change (#1444).

## Consequences

Consumers can reproduce digests from the packaged payload and compare content
without an installation. Version and commit remain provenance; they are not hashed.
Changing path framing is a public contract change. Literal `unknown` remains a valid
source_commit. Description parsing supports the canonical single-line metadata form.
No claim about installed content, signature or trust is made.

## Considered & rejected

- Install to inspect. judgment: adds a side effect to an informational command.
- Hash unframed concatenation. judgment: ambiguous boundaries weaken content identity.
- Hash build provenance too. judgment: identical payloads should retain content identity.
- Include installed state now. judgment: separate authority and platform readers make
  the split bundled-only change easier to verify independently.
