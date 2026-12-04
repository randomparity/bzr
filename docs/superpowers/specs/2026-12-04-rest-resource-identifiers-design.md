# REST resource identifiers

[#1117](https://github.com/randomparity/bzr/issues/1117) covers REST requests
that place an exact resource identifier in a URL segment. Bugzilla owns name
rules and determines whether each representable identifier exists.

## Resource contracts

| Operation | What Bugzilla accepts | Client boundary |
| --- | --- | --- |
| Product update | Numeric ID or product name. The model trims new names and requires non-blank text. | Validate the REST target. Product lookup uses a query parameter. |
| Group update | Numeric ID or group name. The model trims new names and requires non-blank text. | Validate the REST target. Group lookup uses a query parameter or XML-RPC. |
| User update and group membership changes | Numeric user ID or login. Login syntax is server-configured. | Validate the user segment. Membership group names travel in the JSON body. The CLI also sends the `user update` target as a login in body `names`. |
| Classification view | Numeric ID or classification name. The model trims new names and requires non-blank text. | Validate the REST target, including lookups by name during enumeration. |
| Bug field values | Server field name or ID, with client aliases such as `status`. | The field adapter resolves aliases and already checks for empty names and dot segments. |
| Comment tag search | Free-text tag match. | The comment adapter encodes the query as search text with its existing behavior. |

The Bugzilla 5.0, 5.2 and 5.3 fixture sources use digit-only REST segments as IDs
and other segments as names for the first four rows. Their product, group and
classification name validators do not forbid names made of periods. A server
can assign an ID to a record whose name cannot be sent in a URL path segment.
The published API describes these endpoints in the
[Bugzilla 5.0 API reference](https://bugzilla.readthedocs.io/en/5.0.4/api/)
and the [Bugzilla 5.2 API reference](https://bugzilla.readthedocs.io/en/5.2/api/).
The corresponding 5.3 REST resources are in
[Bugzilla's fixture source](https://github.com/bugzilla/bugzilla/tree/365d007426d8348e4f400270d666ce82b6ff55aa/Bugzilla/API/1_0/Resource).

## Local handling

Product, group and user updates, both membership mutations, and classification
lookups share one check at REST path construction. An empty identifier, `.`
or `..` returns the existing structured input-validation error naming the
resource field. The message asks for a different identifier. Numeric IDs are
a fallback for product/group updates, membership operations and classification
views. Use the account login for `bzr user update`.

The URL parser normalizes whole dot segments even when percent encoded,
and an empty identifier supplies no resource segment. Reject these values
before building or sending the resource request. Classification enumeration
skips null or empty field values and propagates lookup errors.

Other strings retain the existing encoder and server interpretation, including
embedded periods, spaces, login punctuation and numeric IDs. Formatting, name
lengths, collations and login policy stay with the server. Direct bug lookup
follows #1014. Query and body inputs, XML-RPC behavior, field lookup and comment
tag search retain their current handling.

## Failure and verification

A rejected input must return exit code 7 through the CLI and build no resource
request. Caller-controlled values in the local error are limited to the three
fixed rejected forms. A valid target must preserve its bytes through the
existing percent-encoding step. Tests exercise all six resource paths,
representative names and IDs, and the absence of resource requests on local
failure. The enumeration test permits its prerequisite field request and
checks the error returned for an unrepresentable classification name.
Functional phases exercise the changed commands against disposable Bugzilla
with credentialless classification coverage.
