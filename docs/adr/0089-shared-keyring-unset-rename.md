# 0089. Preserve shared keyring entries on unset and rename

## Status

Accepted for issue #996 on 2026-12-02 by the operator's approved scope and rename rule.

## Context

ADR 0088 protects shared entries during removal. Unset and rename need the same
same-config effective-coordinate lifetime rule. Rename must also avoid overwriting
a destination credential belonging to another profile or actor.

## Decision

Consolidate the survivor predicate in the config command keyring module, retaining
KeyringRef's default-resolution ownership. Unset and rename decide cleanup in their
locked unvalidated config mutation. Default-account rename refuses referenced,
occupied or unreadable destinations before mutation, copies only to proven absence,
then commits config. Explicit-account rename never moves credentials. Delete an
unreferenced old entry only after config commits. Preserve shared old credentials.

## Consequences

A failed copy/config write retains the source. A pre-replacement config failure can leave
a destination orphan; a directory-sync error after replacement can expose the new config.
Both skip source cleanup. Inspect config before retry/cleanup; unsafe rollback is absent.
A cleanup error can occur after config commits. Config locks do not serialize external
keyring writers or protect references in other config files. Logical coordinate identity
retains ADR 0088's Windows backend-alias limitation; #997 owns physical identity.
No persisted model or backend redesign is required. Invalid survivors protect references.

Default-account rename holds the config directory's lock for destination checks, source retrieval
and credential copy. A prolonged unlock/permission prompt during these calls can make other config
writers wait, including a different config file in that directory. Linux Secret Service permits
very long prompt waits. Final source cleanup runs after the config lock is released. Answer the
prompt or terminate the pending rename to release its lock; inspect config before any copy cleanup
after cancellation.

## Considered & rejected

- Always delete old credentials. judgment: conflicts with the shared-reference outcome.
- Reuse an equal destination secret. judgment: violates the operator's occupied-destination rule.
- Roll back the copied destination after config failure. judgment: risks deleting a credential
  acquired by an actor outside the config lock.
- Introduce global ownership or atomic keyring transactions. judgment: expands the explicitly
  excluded cross-config/backend scope.
