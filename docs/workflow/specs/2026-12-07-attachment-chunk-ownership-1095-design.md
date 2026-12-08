# Keep ownership of attachment stream chunks

## Problem

`Reader::peek` in `src/client/attachment_stream/mod.rs` receives each body chunk from
`reqwest::Response::chunk()` as a `bytes::Bytes` and calls `.to_vec()`, copying every received
byte into a new `Vec<u8>` before parsing. Issue
[#1095](https://github.com/randomparity/bzr/issues/1095) (parent #1035) asks to measure that
handoff and reuse ownership while keeping stream limits and error semantics.

## Scope

Change `Reader.chunk` and the test-only `Source::Chunks` queue from `Vec<u8>` to `bytes::Bytes`,
and store the chunk reqwest returns without copying. `json.rs` already moves the chunk out with
`std::mem::take` and indexes it as a slice; `Bytes` supports both, so the fast path is unchanged.
Add `bytes = "=1.11.1"` as a direct dependency: reqwest already resolves that exact version, so
the resolved package set, versions, features and native dependencies stay the same. No ownership
transition: `Reader` remains the only owner of chunk state, with no caller migration. The only
obsolete path is the `.to_vec()` copy.

Unchanged: polling order, the `position` cursor and empty-chunk loop, metadata accounting
(`retain`) and `ResponseTooLarge`, base64 staging to the temp file, the `DataIntegrity` to
`Deserialize`/`XmlRpc` mapping, transport errors, and every `pub(crate)` signature.

Threat model: no trust boundary is added or widened. Response bytes from the server are still
untrusted and pass through the same parsers and limits; the new manifest edge points at a crate
already compiled into the binary.

### Failure model

1. Actors and deployments
   - A local operator or CI job downloading an attachment over REST or XML-RPC.
2. Invariants and assets at stake
   - Downloaded bytes and CLI output are identical to the current build.
   - Metadata admission limits and error kinds are unchanged.
3. Accepted failure classes
   - A held `Bytes` chunk may pin its shared receive allocation until the reader advances past
     it; the reader holds one chunk at a time, so this is bounded by one receive buffer.
4. Covered elsewhere: dependency licensing and advisories, held by `cargo deny check` in CI.

## Success

1. A loopback HTTP fixture serves generated REST and XML-RPC attachment bodies to the
   `bzr attachment download` binary, built from the base and the change commits with the same
   temporary `peek` instrumentation. Copied bytes at the reqwest-to-`Reader` handoff equal the
   received bytes before and zero after, for 3 MiB and 65,537-byte payloads. No speed claim.
2. For those four transfers, stdout is byte-for-byte identical to the generated payload.
3. Empty chunks at leading, interleaved and trailing positions parse to the same payload as the
   unsplit input, for both protocols.
4. `Cargo.lock` and `fuzz/Cargo.lock` each gain only the `bytes` edge on `bzr`.

## Validation

- `focused-test`: `mod_tests.rs` empty-chunk regression for JSON and XML; shown to fail when
  the `peek` loop is changed to stop at the first empty chunk.
- `task-test-not-applicable`: copy counts (criterion 1) need pointer-level instrumentation that
  is not committed; the counts are recorded in the PR body.
- `focused-test`: functional download phases on real Bugzilla containers, all versions.
- `task-test-not-applicable`: dependency graph (criterion 4) is checked by the lockfile diffs,
  `cargo deny check` and a nightly `RUSTFLAGS="--cfg fuzzing"` check of `fuzz/Cargo.toml`.
