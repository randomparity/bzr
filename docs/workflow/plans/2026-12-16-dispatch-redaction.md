# Dispatch redaction plan (#1196)

Scope: WORK:SCOPE q1196-54a5ff4f; full-spec M; fixed denominator 250.

1. Add focused regression coverage for failed/discarded/retained errors and context cleanup.
   focused-test: make test-one T=dispatch_
2. Add DispatchError output snapshot and private dispatch context guard; wrap dispatch errors
   before guard exit, including early validation errors; migrate binary and integration callers.
   focused-test: make test-one T=format_dispatch_error
3. Document the public contract and supersede ADR 0016; extend live error-contract phase.
   focused-test: make functional-test (frozen HEAD)
   task-test-not-applicable: Markdown carries explanatory contract, tested by the caller tests.
4. Run lint/check-commit, review full branch independently, security review, simplify, then push
   with mandatory full-suite hook and verify CI/mergeability before trusted handoff.

Each handled exit (success, failure, cancellation) needs cleanup proof; each returned error
needs stable message/type/code/detail proof. No dependencies or runtime-floor changes.
