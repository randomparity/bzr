# CLI aliases and parser constraints (#1373)

## Problem and authority

The live issue #1373 and parent #1335 describe incompatible name spellings,
a broken user example, and missing declarative constraints. D170 approved:
“DECISION: Approve the #1373 design and scope”.
The frozen charter is issue comment 7910859692, token q1373-cd522d08.
The assessment is non-trivial/full-spec, M (250 changed-line denominator), one PR.

## Design

Extend the existing clap declarations; keep commands and runtime ownership.
User create keeps --full-name and gains visible --real-name; update keeps
--real-name and gains visible --full-name. Shared TemplateFields keeps
--rep-platform and gains visible --platform for save/update. Both names
populate the same field, so supplying both follows existing duplicate-option
rejection. Retain serialized rep_platform and existing --clear field names.
Correct the User help example to --full-name.

Attachment descriptions require with_attachment; the existing runtime count
validation still rejects excess descriptions with exit 7. Reset-assigned-to
conflicts with assignee. SortArgs.order requires sort when explicitly supplied;
the asc default must continue to permit commands with neither option.
Apply that shared declaration to bug list/search/my and query save/update/run.
Complete each config set-server key-source conflict list among api_key,
api_key_env and api_key_command. These constraints fail as clap usage errors
(exit 2) before dispatch. Do not change credential resolution.

## Alternatives and compatibility

Adding aliases at the existing owner is smaller than command-side translation
or renaming canonical fields. Renaming would change help or stored configuration
without serving the compatibility requirement. Leaving the declarations alone
would retain the rejected invocations and broken example.
A separate normalizer adds a second policy owner without a new requirement.

## Global Constraints

Rust/Cargo 1.89.0; no dependency or toolchain changes.
Retain the current-thread runtime and declared release targets.
Established spellings and stored template keys remain supported.
File/stdin/privacy belongs to #1374; env/precedence belongs to #1375.
Stored template key migration stays with maintainers under ADR 0034.

## Success

The three alias pairs parse to identical values and appear in relevant help.
The corrected example parses. Established spellings, omitted sort/order defaults,
and valid attachment/reset/credential combinations remain accepted.
Each named invalid combination fails before dispatch in either argument order.
Excess descriptions with at least one attachment retain runtime exit 7.
Template save/update keep the persisted rep_platform key and apply to bug create.

## Failure model

- Actors/deployments: CLI users and agent invocations on supported release targets;
  synthetic Bugzilla container fixtures cover server-dependent behavior.
- Invariants/assets: existing spellings, defaults, stored keys, command ownership,
  parse-before-dispatch rejection, and no real credential or keychain access in tests.
- Accepted failures: duplicate aliases remain a usage error rather than defining
  precedence; unsupported server real-name mutation is not repaired by an alias.
- Other owners: #1374 owns stdin/privacy; #1375 owns env/precedence; maintainers own
  stored-template migration under ADR0034. Neither is needed for these declarations.

## Validation

Follow the plan's focused parser matrix, failing-first observation, and phase
coverage. Run make check-commit and make lint; run at least make functional-test
with isolated container images after requesting the campaign VM reservation.
Review the complete design, audit scope independently, then review the exact
implementation HEAD and verify specified controls statically.

Compatibility decision: [ADR0228](../../adr/0228-compatible-cli-aliases.md).
