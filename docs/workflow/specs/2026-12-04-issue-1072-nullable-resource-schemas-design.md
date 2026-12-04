# Nullable resource schemas

[Issue #1072](https://github.com/randomparity/bzr/issues/1072) implements the nullable
resource and validation work from [#1015](https://github.com/randomparity/bzr/issues/1015).

## Schema changes

Match the types produced by the resource serializers. For these properties, add `null` alongside
the existing type.

| Schema | Properties |
| --- | --- |
| `bug` | `summary`, `status` |
| `attachment` | `bug_id`, `file_name`, `summary`, `content_type`, `size`, `is_obsolete`, `is_private`, `is_patch` |
| `comment` | `bug_id`, `text`, `count`, `is_private` |
| `component` | `name`, `description`, `is_active` |
| `classification` | `name`, `description`, `sort_key`, nested product `name` and `description` |
| `group` | `name`, `description`, `is_active`, nested member `name` |
| `product` | `name`, `description`, `is_active`, nested version and milestone `name` and `is_active` |
| `user` | `name`, nested group `id`, `name`, and `description` |

Keep required keys, closed-object rules, numeric bounds, and the product-to-component reference.
An emitted `null` passes the type check. Omitting a required key or supplying an incompatible type
fails. The bug schema continues to allow projected and custom fields. Attachment `data` and bug
time fields keep their existing serialization rules. Named schema framing belongs to #1073 and
mutation result ownership belongs to #1058. The `batch-create-result` failure enum is a separate
contract.

## Test validator

Keep the focused schema test validator. Apply the same primitive type predicate to single types
and type arrays, and recognize JSON numbers so existing bug time schemas accept fractional hours.
Preserve scalar constraints such as `minimum` for matching numeric values. Keep `oneOf`, required
keys, closed objects, array items, and local JSON pointers working. Resolve the relative
`<name>.json` references used by published schemas through the embedded schema registry. Switch to
the referenced document as the root when evaluating its constraints. Invalid test schema types
fail validation and missing registry entries or pointers fail the test with the reference. The
test helper reads committed schema documents and needs no additional dependency or network access.

## Failure model

- Actors and deployments: CLI users and schema consumers using Bugzilla over REST or XML-RPC.
  The focused schema validator runs in local development and CI.
- Invariants: published schemas accept the resource nulls emitted by the existing serializers.
  Required keys, non-null types, bounds, and unknown-property policies retain their meaning.
- Accepted failure classes: the test validator supports the schema forms used by the fixtures.
  It has no external URL resolver because schema references are available in the registry.
- Covered elsewhere: named schema framing in #1073 and mutation result ownership in #1058.

## Verification

Test representative sparse values using the real serialization of all eight Rust resource types.
Exercise nested records with sparse properties and mutate valid samples to test wrong types and
numeric lower bounds. Use a product with a nested component to prove external reference resolution
both accepts a valid component and rejects an invalid one. Exercise external-to-local reference
resolution by wrapping the registered bug adjacency schema and test diagnostics for missing
references. Preserve the existing maximal property coverage.

In the functional schema phase, retrieve the published bug document and check that the summary
and status type arrays admit strings and nulls. Fetch the public fixture bug using both the `test`
and credentialless `public` servers. Compare the emitted summary, status, and duplicate ID types
with the document, including a null duplicate ID. Sparse typed fixtures cover nulls in changed
fields that stock Bugzilla fixtures populate.
