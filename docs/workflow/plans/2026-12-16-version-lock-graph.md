# Version-only lockfile graph plan (#1043)

Expected implementation size: 100–220 changed lines across the helper, regression test,
Makefile recipe, release workflow and release instructions.

Base: main; branch: feat/preserve-bump-graph-1043; scope token: q1043-ba679744.
Spec: docs/workflow/specs/2026-12-16-version-lock-graph-design.md.
Guardrails: make lint; make check-commit; make check-actionlint; make check-zizmor;
make functional-test; pre-push hook owns final clean-head make test.
No deferrals. Optional assigned ADR0176 is unused; ADR index is not coupled.

## One dependent implementation unit (Cast)

1. Add a fixture test for exact bzr-version-only edits in both lockfiles, multiple compatible
   Windows versions, missing/duplicate local package/version, and locked validation failure.
   Verification: focused-test; bash tools/refresh-version-locks-tests.sh. Red: helper absent,
   or controlled dependency-edge mutation violates expected bytes. Green: same command passes.
2. Add the shared staged edit helper and invoke it from the release workflow. Replace targeted
   Cargo-update instructions in the checklist, automated job description and generated PR body.
   Ownership: helper owns the shared operation, callers retain version selection. Remove both
   old cargo-update calls. Verification: focused-test above covers helper; inspect YAML callers
   and run make check-actionlint and make check-zizmor. Prose wording has no executable consumer
   (task-test-not-applicable); review instructions against implemented behavior.
3. Wire the fixture to make check-release-workflow (CI calls that canonical recipe). Run actual
   root and fuzz workspace metadata --locked on disposable copies after release and dev bumps;
   compare lockfile bytes except for bzr version. Verification: focused-test; regression test
   has an explicit real-workspace mode. No manifest/lock changes survive in the source checkout.
4. Run assembled guardrails, review architecture/code/tests/performance, independent adversarial
   branch review, security review for workflow changes, and simplification; commit green fixes.
