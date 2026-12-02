# Bind cached Bugzilla metadata to its connected profile

## Outcome

In #965 a capability or bug-field probe can complete after the operator changes the default
server or assigns a different URL to the original name. The connected Bugzilla client already
holds the resolved name and base URL. Both cache owners should use that pair throughout the
command, including when they report which configured server supplied a capability answer.

## Data flow

For a named connection, look up the client's exact name in the connected configuration file.
Compare the entry's URL with the client's base URL using the client's existing trailing-slash
normalization. Reading also requires the existing cache URL stamp to match the entry and, for
capabilities, the stored allowlist to match. An inline connection bypasses both disk caches.
On a miss the existing probe answers for the current request. Under the configuration write
lock, look up that name again and compare the URL before setting either cache value and its
stamp. Stamp the matched entry's URL in its existing spelling so current caches stay usable.

Keep capability selection, cache hints, field-name limits, known REST fields and fresh field
lookup on a miss under their existing owners. No caller must supply a second server selection.
Building another persisted identity would duplicate data already carried by the client.

## Failure model

- Actors and deployments include a local CLI invocation and another process editing its configuration.
- Invariants include the source of cached metadata, the connected profile in diagnostics and preservation of the replacement profile's cached values.
- An absent entry, unreadable cache or URL mismatch costs a fresh lookup. Existing best-effort persistence and network error behavior apply.
- Existing entries with a matching URL stamp remain readable. An earlier bzr version could have
  written a field catalogue with an incorrect but matching stamp. Clearing the affected
  profile's `bug_field_names` forces the next lookup to fetch its catalogue.
- Credential handling and replay belong to credential/query owners. Other connection caches belong to connection owners. TTL and schema changes belong to config owners.

## Verification

Exercise two names sharing a URL, a named profile whose URL changes and an inline connection.
Use a local synthetic catalogue or extension result and update the config at a deterministic point
to check both the connected answer and the saved profile. Use the normal CLI against the
functional container to exercise configured or inline cache isolation. Existing tests cover
matching cache hits, legacy stamps, allowlists and probe failures. Rust 1.89.0 is pinned.
