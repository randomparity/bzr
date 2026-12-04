# Saved resources and user lists

## Problem

Saved query and template commands duplicate local config operations. User search and
group membership commands independently select request detail and dispatch output.

## Scope

Move list, show and delete into shared crate-private command helpers. Each dispatch
supplies its typed map accessor and existing resource writer. List and show load the
selected config once. Delete removes only the named entry under the existing config
lock and writes success after persistence. Share the missing-name error where the
same noun and name currently produce the same message. Remove the six migrated leaf
handlers and attach their command tests to the owning modules.
Keep save and update validation, query URL handling and template defaults in their
own commands. Query save parses dates before locking, then builds and validates the query under
the lock. Template save validates before locking.
Use the insert result to distinguish a new entry from an overwrite. Query update
checks existence before rejecting an empty change and template update does the reverse.
Preserve the query and template models, writers and storage layout.

Both user-list commands validate projection before connection. Keep each client call
and its capability policy with its command. Share conversion of the details flag to
the existing detail level and select the table columns and record writer in the user
output module. Preserve the selected table width and field projection.

### Failure model

Deleting one of two resources with the same name could remove the wrong entry.
Writing success before a failed config operation could give a false acknowledgment.
Selecting detail independently for fetching and rendering could hide detailed data.
Both call GET /rest/user. Search supplies the query as match. Membership sends
the group and a wildcard match. Removing either filter changes the result set.

## Success

The equivalent local operations and user detail selection each have one owner.
Both resource families retain their own serialized shapes, mutation verbs, errors
and table layouts. Existing commands accept the same flags and require the same access.

## Validation

- focused-test: Exercise query and template list, show and delete through dispatch,
  including both resource kinds under the same name. With an invalid server in parseable
  config, a missing delete reports the missing name first. Show and existing delete
  report the config error. Both delete failures in this fixture leave bytes intact and stdout empty.
  Verify existing save, overwrite, update and query execution behavior.
- focused-test: Check basic and detailed table output, projected JSON and NDJSON,
  both request filters and include_fields values. Invalid JSON/NDJSON projection wins
  over config failure. Table mode warns once and keeps its columns.
- Run formatting, lint and unit/integration tests, then exercise the real command paths
  on the supported Bugzilla containers with the functional harness.
