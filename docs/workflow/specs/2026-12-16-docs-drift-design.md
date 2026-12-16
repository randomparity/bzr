# Correct documentation drift in four instructions (#1273)

## Problem

A first regeneration can stop unexpectedly, the flag list omits commands, quiet mode
can hide a warning, and ADR 0147 predates the XML-RPC retry change.

## Scope

Update the two regeneration notes, Flag Syntax and the README. Then add a dated
amendment under Status in ADR 0147. Existing owners and callers stay in place.
No implementation, generated output or policy changes are needed.

### Failure model

- Actors and deployments — release maintainers and comment reviewers in a checkout,
  CLI users (including Unix users), and readers of the accepted decisions.
- Invariants and assets — preserve unproven pages and accepted history, and describe
  the current flag surface and warning visibility accurately.
- Accepted failure classes — later implementation drift requires another documentation
  review because these explanations are maintained by hand.
- Covered elsewhere — the generator enforces ownership and ADR 0153 defines replay policy.

## Success

- RELEASING.md and the code-comment-reviewer agent explain first-run refusal for
  unproven files in `man/man1` and link to recovery in the manpage guide.
- Flag Syntax lists bug create, clone and update, attachment upload and update,
  and template save and update as accepting repeatable `--flag`.
- README identifies the Unix permissions notice as a tracing warning hidden by `--quiet`.
- The banner links ADR 0153 and identifies XML-RPC as another retry-loop caller.
  The accepted body stays byte-identical.

## Validation

- Mode: task-test-not-applicable — neither regeneration note controls generation.
  Compare the advice with xtask ownership checks and the first-run guide.
- Mode: task-test-not-applicable — Flag Syntax has no executable command inventory.
  Compare the list manually with clap definitions and each command’s help.
- Mode: task-test-not-applicable — README wording has no logging effect.
  Compare with config store tracing and quiet-mode filtering.
- Mode: task-test-not-applicable — the banner explains existing history without
  changing the decision format. Check ADR 0153 and both transport callers.
- Mode: focused-test — for guide and ADR links and accepted body preservation,
  run the temporary structural check `bash "$TMPDIR/doc-links"`. The base lacks
  all three links. Require resolving relative targets and an unchanged ADR body.

Run `make skills-test` for command drift and the repository checks.
