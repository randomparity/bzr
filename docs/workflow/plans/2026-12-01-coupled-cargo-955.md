# Coupled Cargo dependency reconciliation plan (#955)

Expected implementation size: 100–220 changed lines (M).
Basis: five manifest replacements, two bounded lockfile package/transitive updates,
one policy selector replacement; design artifacts excluded. Fixed denominator is
250 (M), from WORK:SCOPE q955-dd7d82d0's live #955/#952/#953 and manifest assessment.

Branch: feat/coupled-cargo-updates-955. BASE_BRANCH: main (71f21727).
Spec: docs/workflow/specs/2026-12-01-coupled-cargo-955-design.md.
No open findings, deferrals or follow-up candidates at design entry.

## Global Constraints

Keep Rust 1.89.0, default features, and the existing current-thread runtime.
Keep the declared Linux, macOS and Windows target set; CI supplies platform gates.
Preserve cargo-deny 0.21.0, url 2.5.9 and form_urlencoded 1.2.3 from merged #954.
No new dependency, runtime interface, persisted format or policy exemption.

## Task 1: Reconcile the two dependency graphs

Files: Cargo.toml, Cargo.lock, fuzz/Cargo.lock.
Interfaces: consumes existing exact manifest dependencies; produces locked root/
xtask and standalone fuzz graphs consumed by existing binaries and policy tools.
No Rust function signature or public interface changes.

Verification:
- Mode: focused-test. Contract: both lockfiles match the selected exact pins.
  After manifest-only changes, cargo metadata --locked --format-version 1 must
  reject the stale root lock, and the same command with --manifest-path
  fuzz/Cargo.toml must reject the stale fuzz lock. Preserve output/exit statuses.
  Green commands are those exact metadata commands after targeted updates.
  Inspect returned package versions for the five shared pins, root clap_mangen
  0.3.4, url 2.5.9 and form_urlencoded 1.2.3. Check no unrelated package upgrades.

Replace the exact manifest strings: clap =4.6.7 -> =4.6.8, clap_complete
=4.6.11 -> =4.6.12, webpki-roots =1.0.11 -> =1.0.12, toml =1.1.8 -> =1.2.1,
rpassword =7.5.4 -> =7.5.5. No other manifest edit.
Run cargo update -p clap -p clap_complete -p webpki-roots -p toml -p rpassword;
then cargo update -p clap_mangen --precise 0.3.4. Run the first update command
with --manifest-path fuzz/Cargo.toml for the separate graph. Cargo may update
necessary transitive dependencies; inspect diff and constrain incidental drift.
Run both green locked metadata commands. Expect exit 0 and intended versions.

## Task 2: Preserve the exact license policy

File: deny.toml. Interfaces: consumes resolved webpki-roots 1.0.12 from task 1;
produces version-specific license permission used by both policy checks.
Verification:
- Mode: focused-test. Contract: only the intended webpki-roots version receives
  its existing license permission. Before editing the exception, run cargo deny
  --locked check licenses with the pinned 0.21.0 binary; expect license rejection
  for webpki-roots 1.0.12. Then replace webpki-roots@1.0.11 with
  webpki-roots@1.0.12, retaining CDLA-Permissive-2.0 and other policy entries.
  Green command: cargo deny --locked check licenses; expect exit 0.

Prepend the verified local cargo-deny 0.21.0 binary directory for policy commands;
verify cargo deny --version is 0.21.0. Do not install or change the CI tool pin.

## Task 3: Verify assembled candidate and hand off

Files tested: the four implementation files above; existing tests unchanged.
Interfaces: consumes synchronized graphs and exact exception; produces passed
verification evidence for review, PR and exact-head merge-ready handshake.
Verification:
- Mode: focused-test. Contracts: release/MSRV compatibility and preserved CLI/
  config operation. Run cargo build --locked --release, make lint and make test;
  expect exit 0. Run BZR_BIN="$PWD/target/release/bzr" make functional-test after building that
  release binary; remove /opt/podman/bin from PATH to select usable Docker.
  Expect functional phase summary with no failures using the patched binary.
- Mode: focused-test. Contracts: both dependency policies and fuzz compilation.
  Run cargo deny --locked check and cargo deny --manifest-path fuzz/Cargo.toml
  --locked check --allow unmatched-skip with pinned 0.21.0; expect exit 0.
  Run RUSTFLAGS='--cfg fuzzing' cargo +nightly check
  --locked --manifest-path fuzz/Cargo.toml --bins; expect exit 0. Existing CI
  runs declared platform/coverage gates; require green checks before handoff.

Review the full diff, independently adversarial-review design and scope before
implementation; independently review assembled branch and dependency security;
disposition findings within the bounded workflow. Run simplification. Preserve
reviewed exact head through shipping, and publish evidence with installed helper.
Identify #952 and #953 as superseded in PR body. Stop at CLEAN/MERGEABLE and
MERGE-READY handshake without merge or cleanup. Restore only our temporary
contract-proof mutations before continuing; rollback is a bounded revert.
