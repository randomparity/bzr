# Dependency-policy toolchain pin implementation (#958)

Branch: `feat/dependency-toolchain-pin-958`; base: `main`.
Spec: `docs/workflow/specs/2026-12-01-dependency-toolchain-pin-958-design.md`.
Expected implementation size: 1–2 changed lines (S), excluding design artifacts.
One tightly coupled Cast task; no worker implementation or ADR needed.

## Task 1: verify and replace the immutable reference

Files: modify `.github/workflows/dependency-policy.yml:24` only.
Interfaces: consumes the operator-approved upstream commit and unchanged Rust 1.89.0 contract;
produces the existing `uses:` action invocation for the dependency-policy Ubuntu job.

Verification inventory:
- Mode: focused-test. Contract: exact approved immutable SHA and accurate toolchain comment.
  Temporary assertion checks the workflow action line; expected red: original SHA/comment differs.
  Green command (run this same assertion for red/green/mutation observations):

  ```sh
  python3 - <<'CHECK'
  from pathlib import Path
  sha = "d92bbbb03544f480ed5c7ba4b54020e4ed2c4f65"
  expected = f"      - uses: dtolnay/rust-toolchain@{sha}  # 1.89.0"
  lines = Path(".github/workflows/dependency-policy.yml").read_text().splitlines()
  assert expected in lines, "action pin/comment mismatch"
  CHECK
  ```
  Mutate back to the original line, observe failure, then restore and observe success.
- Mode: task-test-not-applicable. Surface: upstream source/signature interpretation and design prose.
  A new local behavioral test cannot prove upstream provenance; inspect immutable GitHub metadata
  and direct old/new action files, retaining evidence in the PR. Prose has no executable consumer.

Steps:
1. Read both upstream endpoint action definitions and verified commit metadata; inspect shell,
   destinations, fixed version and bounded retry delta. Stop on conflicting provenance.
2. Run the focused assertion against the old line and record failure.
3. Replace the line with:
   `      - uses: dtolnay/rust-toolchain@d92bbbb03544f480ed5c7ba4b54020e4ed2c4f65  # 1.89.0`
4. Run the assertion green, controlled reversion red, and restore green.
5. Run `actionlint` (no directory argument) and authenticated online
   `zizmor .github/workflows/dependency-policy.yml`; expect no diagnostics in the changed workflow.
6. With verified cargo-deny 0.21.0 on PATH, run `cargo deny check`,
   `cargo metadata --locked --manifest-path fuzz/Cargo.toml --format-version 1`, and
   `cargo deny --manifest-path fuzz/Cargo.toml check --allow unmatched-skip`; expect exit 0.
7. Run `make lint`, `make test`, and `make functional-test` using Docker (exclude the unavailable
   podman binary from PATH); expect exit 0. The mandatory pre-push hook owns final full tests
   of the candidate. Commit the logical pin change after green checks, using Conventional Commits.

Acceptance: SHA/comment match, Rust declarations and remaining workflow steps unchanged,
upstream delta reviewed, policy and repository guards green. Failure stops delivery for diagnosis.
Rollback restores the prior action line through a revert; temporary proof files stay outside Git.
