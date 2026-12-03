# Shared validation for installed reporting helpers

## Authority and scope

Design only under [the frozen charter](https://github.com/randomparity/bzr/issues/1045#issuecomment-7392344830)
(`q1045-9bf29704`, design cycle 2). The operator directed “Design shared reporting-helper validation”
for effective projection, invalid/empty snapshots, and inaccessible history versus genuine no-match.
The operator subsequently [adopted this reviewed contract for implementation](https://github.com/randomparity/bzr/issues/1045#issuecomment-7393471232). The design review itself supplies no authority.
Exclusions remain #1044 installer, #1065 fixture classification and #1047 demo implementation.
Retain the installed programs/offline delivery under ADRs 0018/0023 and proposed ADR 0119.

## Recommended owner and alternatives

Add one weekly-owned `scripts/report-contract.jq` module. Existing builder, comparator, selector and
publisher consume its field/snapshot/compatibility predicates; remove the publisher's copied predicate.
The selector alone owns filesystem enumeration and access classification. No Rust, Python, installer,
package or persisted field is added. Dependency-analysis already enforces its returned projection and
keeps its independent schemas/programs. Markdown orchestrates helpers rather than duplicating validation.

File-based jq consumers import the sibling module with metadata `search:"./"`; a fresh-installed-path
probe on jq 1.7.1 resolved this from `/` without `-L`. Shell consumers resolve their own script directory
and pass it internally through `-L`. Existing program paths and valid invocation arguments remain.
The official [jq module documentation](https://jqlang.org/manual/#modules) describes relative search paths.

Rejected alternatives: continuing caller-side stderr/permission/JSON guards repeats policy and cannot
make selector status 1 trustworthy; a new Python reporting executable adds a weekly runtime dependency;
a new Rust command expands the CLI instead of repairing the skill-owned boundary.

Internal module interfaces (no new public CLI): `parse_document` decodes one complete raw JSON input
with a fixed error; query-capture and builder recipes, the fingerprint helper, selector and publisher
use it at their file/standard-input boundaries. The comparator already consumes complete slurpfile bindings.
The [operator-approved residual repair](https://github.com/randomparity/bzr/issues/1045#issuecomment-7394790547)
adds this shared byte boundary while preserving the structured builder stream and valid invocations.
Other internal module interfaces: `one_document(values)` returns its sole
value or fails; `require_rows(rows; fields)` checks array/object/key sets and positive integer IDs;
`require_snapshot(document)` returns the unchanged valid v1 object; `incompatibilities(old; current;
required)` returns the sorted mismatch dimensions. Existing consumers call these rather than copying
predicates. Unsupported-version classification precedes v1 validation in the selector.

## Effective projection

The producer always supplies a nonempty, canonical report field set including `id` and fields required
by active rules (`status` for terminal-state rules, `last_change_time` for staleness rules).
Use existing `query run --fields <set> --exclude-fields "" --paginate --json`: the explicit empty
per-run exclusion overrides saved exclusions without changing the saved query. An installed copied CLI
probe against a local HTTP fixture verified both the previous missing-status result and its restoration.
This chooses the report's explicit projection over stored exclusion preferences; it is an operator choice.
Rust remains the owner of field aliases and include/exclude precedence; do not recreate that parser in jq.

The shared validator requires each returned bug object to contain exactly the declared canonical keys;
it rejects missing and extra keys instead of silently trimming or inventing evidence. An empty bug array
is valid. Builder input retains the verified CLI envelope with a `.data` array; bare arrays are not added. Its output remains a
normal jq stream (one snapshot per input value); canonical callers use `jq -e` plus a nonempty-output check (jq 1.6 may exit 0 on EOF), and file consumers
always require one complete snapshot value. A producer's empty file is never evidence of an empty bug set.

## Snapshot and compatibility contract

One snapshot file contains exactly one JSON object: zero-byte, whitespace-only, JSON null, malformed,
or multiple-value files are invalid. Scalar-null absence is a comparator argument, never a snapshot file. Move the existing publisher's v1 checks into the shared module:
allowed/required keys, second-precision UTC syntax, identity/rule/field shapes, bug-key/id consistency,
and prohibited sensitive keys. Add truthful projection (bug keys equal declared fields) and required-rule
field membership. Presence means a JSON key: existing legitimate JSON null values remain allowed, not
confused with an unobserved field. Keep existing value typing; this does not define a new Bug model.
Tighten calendar validity explicitly: parse and format `created_at` must round-trip to the original UTC
string. The old numeric parse normalizes impossible dates. Loaded duplicate terminal-status entries
are invalid under the already published schema; only the builder keeps its existing normalization of
constructor field/rule arrays before validating the resulting record. Readers never normalize damaged files.

Snapshot format remains v1 with no added persisted keys or automatic rewrite. Stricter acceptance is
intentional: a historical v1 file claiming fields absent from its bugs fails validation rather than
quietly becoming a baseline. Operators restore a known-good backup or choose a fresh report root while retaining the damaged history;
no automatic rewrite, compatibility reader or silent migration is added. A well-formed object identifying a different positive format version is
unsupported for this comparator, not parsed as v1; the selector skips it with `format_version` incompatibility.
Missing/noninteger/nonpositive format markers are invalid. The current snapshot must be supported v1.

Compatibility retains equal format/server/scope/rules and an old field set covering required fields.
Required fields must be a subset of current before selection or either comparator branch; otherwise current input is invalid,
not a clean no-match. Both records must contain their declared keys. The module supplies the predicate
to selector and comparator. Transitions use only the existing transition-capable fields observed in
both projections; adding or dropping a projection is not a Bugzilla change. An observed JSON null can
still be a transition. Unchanged-state attention compares rows projected onto their joint field set,
not unequal full-row shapes, and means unchanged observed evidence, not unknown uncollected fields.
The selector may skip valid incompatible records, but any damaged or inaccessible candidate aborts the
whole selection even when an older compatible record exists. It must not silently extend the interval.

The comparator's `current` remains a slurped array containing one valid object. Its `previous` binding
is either scalar `null` (only deliberately supplied using `--argjson previous null` after selector 1)
or a slurped array containing one valid snapshot object. A real file containing JSON null binds to
`[null]` and is invalid, as are empty arrays/files and `/dev/null`. These cannot collide with scalar
absence. No new flag or persisted format is added. Result object shape and the first-baseline message
stay; false transitions/unchanged-state results caused by unequal projections are corrected as above.

## History discovery and machine outcomes

Validate current/required-field inputs before history selection. An absent runs directory, empty directory,
or complete scan containing only valid incompatible records is genuine no-match. Redundant trailing directory separators preserve the final component for unresolved-link checks.
An existing runs path
must be a readable/searchable directory. Every immediate run directory must be searchable; child read
permission is unnecessary for its fixed snapshot filename. Each run's snapshot must be a readable regular
file containing one value. A missing snapshot in an existing run is invalid history, not absence.
Non-directory entries are not runs. Exclude CURRENT itself before ranking, including equivalent paths
to that same file; a history containing only CURRENT is genuine no-match. Preserve readable symlink
behavior; do not add a new link policy.

Use effective access checks plus checked reads, not mode-bit guesses or `jq` inside a boolean `if` that
loses its status. Native read failures classify as I/O, parse/semantic failures as invalid, and unavailable
validation as operational failure. Check selected output writes too; status 1 is reserved for no-match.

| Entry point | Success / deliberate absence | Failure and caller action |
| --- | --- | --- |
| `select-baseline.sh CURRENT RUNS REQUIRED_JSON` | 0: one path and newline; 1: no path, genuine no-match | 2: invalid/unsupported current, invalid required fields or damaged history; 3: inaccessible/read/write I/O; 4: missing tool/module or unexpected validator failure. Stop on 2–4. |
| `build-snapshot.jq` | unchanged jq record output for valid input | jq nonzero for invalid input values; canonical `-e` detects no output. No baseline semantics. |
| `compare-snapshots.jq` | same result schema, with explicit scalar-null first-run and corrected projected-evidence comparison | jq nonzero for cardinality/schema/compatibility failure. Never interpret an empty prior file as no-match. |
| `publish-run.sh ROOT RUN STAGING` | 0: unchanged published path | 2 for explicit validation rejections; operational failures may propagate other native nonzero statuses. Abort on every nonzero; do not normalize the established interface. |

Selector error diagnostics use fixed prefixes `select-baseline: invalid-input`,
`select-baseline: io-error`, or `select-baseline: validation-unavailable`, optionally followed by safe
reason codes or canonical field/run identifiers. Do not print bug values, query
values, credentials or raw jq input. Native jq filters retain jq's nonzero-error convention; callers abort
on any nonzero. Selector must emit one bounded incompatibility summary listing the union of sorted mismatch dimensions
whenever it skips incompatible history, including when it returns 0 or 1. Stderr emptiness is no longer an outcome classifier. Owned callers remove their
stderr-sniffing guards and use the status contract. The publisher still validates before rename; existing
post-rename pointer failure/orphan semantics remain unchanged.

## Callers and compatibility choice

| Consumer | Owner / required action after approval |
| --- | --- |
| weekly `SKILL.md` | #1045: explicit empty exclusion; canonical `jq -e`; status cases; scalar-null sentinel; remove duplicated guards |
| weekly fixture runner | #1045: truthful fields, scalar-null sentinel, unique-status reordering stays compatible; duplicate statuses become invalid; common invalid/access tests |
| installed-runtime test and its runner/functional phase | #1045: execute installed module/helper graph and fault matrix outside checkout |
| existing weekly selector/publisher/filter entry points | #1045: shared predicates and trustworthy statuses; keep valid paths/arguments/output shapes |
| `tools/run-weekly-status-demo.sh` and recorder | #1047: external consumer, no edit in this design; current nonempty valid-run calls remain compatible. Its projection/exclusion and fingerprint/interpreter recipes need owner reconciliation before claiming demo compatibility. |
| binary/bootstrap installers | #1044: automatically deliver the additional module through canonical payload; no activation, staging or rollback changes |
| dependency Python pipeline | retained behavior; no caller migration or new dependency |
| arbitrary external helper users | document 2–4 selector errors, required summaries when history is skipped, strict validation and explicit null first-run sentinel; do not add a legacy fallback |

Adoption intentionally changes invalid-input behavior (ambiguous selector 1 becomes 2/3/4), rejects
empty/null prior files and duplicate rules previously tolerated by direct comparator/selector calls,
and requires the scalar-null first-run binding. Reordered unique statuses remain compatible. Valid
same-projection comparison results stay; unequal projections no longer manufacture changes or hide
unchanged observed state. Preserve selector 0/1 on valid histories, paths, result schemas, query storage,
v1 persisted keys and the publisher's actual explicit/native nonzero and atomic behavior.
Stored-definition fingerprinting retains the existing `.data`/rename fixes; this proposal adds no
projection/limit normalization. Changing unused saved projection metadata can conservatively establish a
new baseline. Explicit per-run field overrides are recorded in snapshot fields.
The operator explicitly adopted these compatibility changes in the implementation charter linked above.

## Failure and threat model

- Actors/deployments: local operators and CI using installed helpers in a POSIX environment on macOS/Linux;
  nonprivileged operators may encounter stable damaged/unreadable history. Root-only tests do not prove denial.
- Assets/invariants: truthful projected evidence, no damaged-history fallback, unchanged previous `latest`
  when input validation fails, installed sibling resolution and current offline delivery.
- Accepted classes: hostile local users and concurrent mutation after validation remain outside the original
  immutable-history model; this adds no lock/transaction. Missing runtime tools fail explicitly. Rule data
  retains existing v1 value typing; core CLI owns Bugzilla deserialization. No new universal field schema.
- Covered elsewhere: #1044 installer lifecycle; #1065 payload classification; #1047 demos; existing functional
  API coverage and output-escaping tests. No new retention policy, network fetch or package.

Boundaries: Bugzilla row data crosses to snapshot validation; operator-owned files cross to validated
records; history names/access cross to baseline choice. Shared shape/key checks and checked access/read
control those crossings. Diagnostics contain fixed categories/dimensions rather than data. Validation
has no mutation, network or authority grant; publisher alone owns existing atomic publication.

## Fresh-install validation plan

Proposed tests, not implementation results: copy the final binary outside checkout, install into a fresh
project, execute installed programs through interpreters, and never import source/test fixtures.
Test saved `exclude_fields=status` and alias/custom exclusions with the real CLI + mocked HTTP boundary;
explicit empty override restores requested keys, saved query is unchanged, and unexpected row loss/extra
keys fail before publication. Test valid empty bug arrays separately from empty producer files.

For each current/prior reader cover zero-byte, whitespace, null, malformed, multiple-value, wrong-schema,
field-metadata mismatch, duplicate rules, impossible calendar dates and missing-rule-field records.
Reject a valid prefix followed by raw NUL and malformed bytes in snapshot, query-definition and producer
captures; retain legitimate escaped-NUL values. Cover inaccessible RUNS links with both trailing-slash
spellings and inaccessible final CURRENT links, with their accurate I/O category.
Explicit `--argjson previous null` yields first-run; `--slurpfile previous` reading JSON null, empty or
whitespace files fails. Reordered unique rules, a valid leap day and legitimate field nulls stay valid. Cover valid incompatible/unsupported histories, all-incompatible no-match,
valid older plus damaged newer (must abort), current-in-history/current-only, and timestamp/name ties.
Cover dropped and added projections with no fabricated transitions, required fields absent from current
(must fail), observed null (real transition), and unchanged attention over shared evidence. Assert required
incompatibility summaries for both all-incompatible and mixed histories. Test publisher explicit rejection
2 separately from an existing native operational failure such as a non-directory root.

As a nonprivileged user cover absent/empty runs, root mode 0300, unsearchable child, unreadable snapshot,
searchable-but-unlistable child (must remain usable), and missing snapshot. Assert selector 0/1/2/3/4,
stdout/diagnostic contract and unchanged latest/no published run on each failure. Root environments skip
only denial cases with a named reason; at least one nonprivileged arm is required before PR.

Deliberately bypass shared field validation, snapshot cardinality and directory access checks and observe
the matching test fail, then restore. Verify each consumer uses the installed module with cwd `/` and a
space-containing install path. Existing valid collection/analysis/rendering, escaping, scope rename,
comparison and atomic-publisher tests remain. Implementation gates: skills/lint/full Rust tests and the
required real-container tier on final code; no full suite is needed for this prose-only design phase.
