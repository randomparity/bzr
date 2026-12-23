# Bundled skill inventory

## Problem and authority

#1443 lets users inspect the skills compiled into bzr without installing them.
The approved scope is [the frozen charter](https://github.com/randomparity/bzr/issues/1443#issuecomment-8001826995).
The root approved: “Approve the bundled-only inventory and schema 4.0.11”.
[ADR 0252](../../adr/0252-bundled-skills-list.md) records the digest contract.

## Scope and architecture

Add the argument-free `bzr skills list` subcommand beside `install`.
Its command arm calls an embedded-only inventory collector and the skills writer.
Keep installer dispatch and resolver functions confined to the install arm.
The collector consumes `embedded::files()` and does not use installer helpers.
Existing embedded entrypoint validation and source-commit fallback remain unchanged.
This clean extension needs no ownership move, compatibility shim or caller migration.

Inventory owns metadata parsing and hashing; the existing skills output module owns
serializable records and presentation, consistent with its install result types.
No new dependencies, target features, build interfaces or platform readers are needed.
Installed-copy inspection belongs to #1444. No inspection arguments or status fields ship here.

## Public contract

C1. For the current build's embedded skill names, return records in lexical name order.
Each record has exactly `name`, `description`, `source_version`, `source_commit`, `sha256`.
The first is the embedded skill directory name; version is the compiled Cargo package version;
commit is the existing BZR_GIT_SHA value, including literal `unknown` when unavailable.
No installation information is emitted.

C2. Description comes from the SKILL.md entrypoint for that skill. Accept the current
canonical frontmatter form: opening and closing `---` lines, exactly one
`description: ` line with nonblank content, valid UTF-8. Preserve its value verbatim.
Reject a missing entrypoint, invalid UTF-8, missing/empty/duplicate description or missing
delimiter with DataIntegrity, naming the skill and instructing a canonical rebuild.
This is a parser for the embedded canonical form, not general YAML support.

C3. Sort that skill's embedded files by their full slash-separated relative path,
including `<skill>/`. For each file append u64 big-endian path-byte length,
UTF-8 path bytes, u64 big-endian content-byte length, then exact content bytes.
SHA-256 that concatenation using existing sha2 and emit 64 lowercase hexadecimal digits.
No timestamps, source version/commit or installation sentinel enter the digest.
The algorithm is reproducible independently from the packaged embedded payload.

C4. Use existing Writers and output conventions. Table has Skill, Description,
Version, Commit and SHA-256 columns. JSON is the versioned envelope whose `.data`
is the record array. NDJSON emits one bare record per line in the same order.
Publish `skills-list` as the schema for the bare record and expose it through
`bzr schema`; the JSON envelope and array remain the existing output wrappers.
Schema 4.0.11 is an additive patch to 4.0.10; update direct hard-coded readers/examples.

C5. Listing calls no home/current-directory root resolver, config loader, server,
credential source or installer. It creates no filesystem entry and inspects no
installed file. CLI verification runs the binary with invalid HOME and malformed
config and an unreachable server, checks it succeeds, compares isolated filesystem
snapshots, and independently recomputes the payload digests. Functional coverage
uses the real binary in the credentialless container harness for table/JSON/NDJSON
and standalone schema publication. No real credentials or keychain are touched.

## Failure model

- Actors and deployments: local CLI operators and automation on the repository's
  supported Unix/Windows hosts, using the canonical compiled payload.
- Invariants and assets at stake: deterministic path/content identity, published
  field/output compatibility, and no installation/config/network side effects.
- Accepted failure classes: build-provided commit may be `unknown`; provenance is
  not a signature. General YAML and caller-replaced binaries are outside this deployment.
- Covered elsewhere: installed-copy state/read safety belongs to #1444;
  install/repair/removal/locks belong to installer maintainers; canonical payload
  symlink/path/entrypoint validation stays in build.rs and its tests.

## Threat model

- Boundary inventory: adds local CLI selection of embedded inventory; widens no
  network or filesystem boundary. Embedded bytes cross into metadata/output.
- Actor model: operators choose arguments; maintainers supply the compiled payload.
  No server, installed file or credential is trusted as inventory input.
- Control per boundary: clap rejects list-specific target/scope arguments;
  canonical frontmatter validation rejects corrupt metadata with skill/rebuild context;
  existing Writers/table escaping and JSON serialization encode values for output.
- Explicitly out of scope: hostile replacement binaries and provenance authentication
  are not established by this informational command; installed-state threats are #1444.

## Success and validation

C1–C3: synthetic collector fixtures cover order, exact framed vectors, non-ASCII
path byte lengths, file/path/content changes, distinct concatenation boundaries,
metadata failures and the compiled inventory. Independently walk current payload
using Python hashlib and compare every binary record.
C4: parser rejects scoped flags; output tests compare JSON/NDJSON objects and table
fields; schema validation accepts current inventory and `unknown`, rejects missing,
extra and invalid fields; schema registry publication stays complete.
C5: injected action-selection tests assert zero home/current-dir/installer calls,
including discarded resolver results. Process-level isolated fixtures cover invalid home, preserved malformed config,
no created roots, table/JSON/NDJSON and empty stderr, plus credentialless functional tests.
Use targeted red-green tests first, then check-commit, lint, skills-test and the full
three-version functional matrix. Deliberately break each new executable contract,
observe its focused failure, restore and record the proof privately.
