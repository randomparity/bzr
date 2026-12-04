# Administrative JSON input overlay

Issue [#1056](https://github.com/randomparity/bzr/issues/1056) covers equivalent input
handling in product, group, and user create and update, plus component create.

## Problem

These seven builders separately load an optional typed JSON object or construct
an empty input. Each then mutates the input through separate string and boolean
merge helpers before assembling the request. The two helpers express the same
precedence rule and the resources repeat the optional-loading branch.

## Scope

`commands::runtime::input::from_json` owns optional typed object loading and
selection between a supplied CLI value and the corresponding JSON value. The
seven callers compose that selection directly when they build their request,
then the old object reader and mutating merge helpers have no callers and are
removed. Existing batch JSON readers retain their object-or-array handling.

Each resource continues to own its typed JSON input, required-field messages,
request fields, defaults, and update selector rules. The typed input structs
keep Serde's existing field names and unknown-field rejection. This preserves
the distinction between an update's selector and its changed fields. It also
keeps CLI spellings such as `disable_login` available in JSON without changing
the Bugzilla request shape.

Component update accepts flag input and requires special validation, rejects
login-token authentication and checks the Red Hat extension before XML-RPC.
Its own output includes both component and product. It has no JSON overlay.
[ADR 0079](../../adr/0079-rhbz-component-update.md) records the server contract.

## Success

- Read and validate a supplied file or stdin before applying CLI options.
- Explicit CLI options take precedence, including empty strings and `false`.
  A JSON field set to `null` has the same meaning as omission. A top-level
  `null` fails the object check. Required-field checks and
  resource-specific defaults run on the selected values.
- Reject both or neither of the positional and JSON update selectors as before.
  Preserve update validation and the user account-disable translation.
- Preserve wire payloads, authentication and extension decisions, dry-run
  payloads, success output, and validation errors.

## Failure model

- A supplied malformed object or one with invalid fields still fails even if
  every corrected field is also given on the command line. The shared loader
  calls the same parser before any overlay is applied.
- A missing or conflicting update selector fails before translating or sending
  changes. A valid selector with no changes still returns the resource error.
- Component update validation, dry-run success, and login-token and extension
  checks follow their existing sequence. No new remote operation is introduced.

## Validation

Exercise the administrative command paths with focused tests for overrides,
required and default fields, malformed input, update selectors, and component
update policy. Run the full local tests and lint, then build the release binary
from the candidate commit for the real Bugzilla functional suite. Exercise both
file and stdin input on stock Bugzilla, including the CLI override. Verify the
RHBZ component-update case when the fixture is available.
