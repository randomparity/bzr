# Flag requestees in arbitrary fields (#1221)

## Problem

Both input documents can contain a `flags` key. Readers may expect bzr to
check requestees in raw flag objects just as it checks flag strings.

## Scope

Explain the distinction in the shared arbitrary fields section of
`docs/bzr-cli.md` and include create in the Flag Syntax command list.
Keep ADR 0053 intact. A local exception would restrict structured values
that the server currently gets to evaluate. The existing parsers and
payload builders keep their responsibilities. No caller migration is needed.

### Failure model

- Actors and deployments — CLI users and script authors preparing Bugzilla writes.
- Invariants and assets at stake — accurate guidance on local refusal and server acceptance.
- Accepted failure classes — none.
- Covered elsewhere — dedicated diagnostic handling in #1265.

## Success

For bug create (including JSON create) and update, readers can tell that
bzr leaves requestee validation to Bugzilla for raw `--field-json` flag objects while bzr
checks syntax in `--flag` and `--from-json` flag strings locally.
Explain that an existing nonempty dedicated flag list causes a key collision.

## Validation

- Mode: task-test-not-applicable. Only explanatory prose changes. No executable
  consumer checks whether the explanation assigns validation to the right party.
  Compare the text with the shared flag and extra field parsers and all three
  payload builders. Check raw input, dedicated strings and collisions in dry runs.
