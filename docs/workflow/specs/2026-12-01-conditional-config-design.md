# Preserve config files across conditional updates

Issue #971 covers callers whose work can disappear between an advisory read or network
operation and a locked reload. Under ADR 0086 the store accepts an internal write/skip
decision from such callers. Validation, when requested, precedes the decision to persist.
Public unconditional APIs still write on every successful closure. Parsing, locking,
validation and write failures keep their existing caller-specific handling.

Detection checks the eligible auth method, provenance, API mode and version. TOFU
checks the pin, issuer and optional issuer DER. Rotation updates the first two while
retaining DER. Missing profiles skip in these paths. Logout clears only the revoked
token and retains the missing-profile error. Removal writes if it drops an entry or
clears the matching default pointer. Its keyring cleanup still follows a committed write.

## Failure model

- Actors include local CLI users and cooperating local processes that edit a configuration.
- Assets are original file bytes, absence, unrelated profile fields and the current login token.
- A lock or parent directory can be created on a skipped save. An invalid snapshot can
  still fail validation. The command keeps its established handling of these outcomes.
- Endpoint identity belongs to #972, field fixture portability to #973 and capability and
  field caches to #965. Repository maintainers retain TOML, lock, auth, TLS and keyring policy.

## Threat model

The caller reads a fresh locked snapshot after connecting or prompting. Comparing eligible
fields keeps equal values and vanished profiles from initiating an atomic replace. The
transport, trust decision, config path selection and handling of secrets stay under their
existing owners. Verification uses private temporary configs and inert test values.

## Verification

Cover a commented file, absent file, changed value and validation failure. Exercise
each conditional caller and the real credentialless connection path. The Rust version
is 1.89.0. Use the repository guardrails and default Bugzilla functional container.
