# Implement machine-readable truncation

Goal: implement #1331's approved JSON metadata and automatic NDJSON event contracts.
Architecture: output formatting owns the optional envelope field; typed metadata
owns the three permitted shapes. Shared search output consumes paging evidence;
my aggregates categories, links provides traversal-cap evidence.
Stack: existing Rust, serde, serde_json, wiremock and shell functional harness.
Expected implementation size: 950–1400 changed lines (L) — typed output and caller migrations plus regression/schema/functional coverage and required documentation.

## Global Constraints

The existing envelope retains `schema_version` and unchanged `data`; it gains
optional top-level `meta`. These result-producing commands include `meta.truncated`
for both true and false. The additive schema version is `4.0.9` per ADR0007.
Count output and unrelated commands retain their current shapes.
No new input, query construction, credential, network access, dependency or permission
is introduced. Existing JSON escaping governs metadata serialization. Embedded
reference edits describe these CLI contracts only.
Rust/Cargo1.89.0, current-thread tokio, existing declared release targets retained.
No new dependencies. Follow Writers and sibling test conventions. No actual keychain.

## File map

- Create src/output/pagination.rs and pagination_tests.rs: typed result metadata.
- Modify src/output/{mod,formatting,progress}.rs and sibling tests: optional metadata
  serialization, version4.0.9, automatic truncated event, preserving existing writers.
- Modify src/output/resources/bug.rs and bug_tests.rs: required metadata input on
  collection/links writers, unchanged domain projection/table rendering.
- Modify src/commands/runtime/search/{paging,setup,execution}.rs and sibling tests:
  migrate duplicate result writing to shared seam, remove old prose-only NDJSON path.
- Modify src/commands/bug/{list,my,links}.rs and relevant sibling tests; search and
  query run retain their entry points and get shared rendering changes with boundary tests.
- Modify content/skills/bzr-dependency-analysis/scripts/collect.py and
  content/skills/bzr-dependency-analysis/tests/test_collect.py: opt-in valid search
  success metadata, retain two-key success and strict detail/error shapes; no version sync.
- Modify tests/integration.rs: exact three keys on affected searches and exact two
  on unrelated/count outputs.
- Modify schemas/envelope.json and src/commands/schema_tests.rs: validate optional meta.
- Modify README.md, docs/bzr-cli.md, content/skills/bzr-reference/reference/{commands,json-recipes}.md:
  explain metadata, events, independent categories; update current version references.
- Modify tests/functional/phases/{08b-bugs-paging,09c-bug-links,12-my-bugs,14-queries,
  18a-json-envelope,08-bugs,08e-bugs-restricted-access,18d-dependency-analysis}.sh
  as required by changed assertion contracts; no unrelated harness change.
- Modify tools/functional-phase-tests.sh: add the missing raw-JSON and empty-stderr
  assertion doubles in its removal-only fixture; real phase assertions use existing helpers.
- ADR0244 and specification remain; this newly created plan is archived privately and
  removed after implementation before whole-branch review. No link may target the removed plan.

No owner moves outside the shared search rendering consolidation. Direct callers
write_bug_page (list/my), search execution (search/query run), and write_bug_links
migrate atomically. Resource-writer test helpers migrate signatures. Existing plain
write_json users keep the no-meta call. No old alternative rendering path remains.

## Task1: implement typed result output and all affected callers

One independently verifiable deliverable: consumers receive truthful metadata and
homogeneous NDJSON for the named commands. File map above is its exact scope.

### Interfaces

New output::pagination types (derive Serialize):

```rust
pub(crate) struct PageMetadata {
    pub(crate) truncated: bool,
    pub(crate) limit: Option<u32>, // serde skip_none
    pub(crate) offset: u32,
    pub(crate) next_offset: Option<u32>, // serde skip_none
}
pub(crate) enum ResultMetadata { // serde untagged
    Search(PageMetadata),
    Categories { truncated: bool, categories: std::collections::BTreeMap<&'static str, PageMetadata> },
    Links { truncated: bool, limit: usize },
}
```

PageMetadata::new(truncated: bool, limit: Option<u32>, offset: Option<u32>) -> Self
uses offset.unwrap_or(0) and checked_add(limit) only when truncated. The existing
fetch validation is the source of overflow rejection. ResultMetadata::truncated(&self)
returns its aggregate boolean using exhaustive variants.

Envelope remains private with borrowed data plus optional borrowed serializable meta.
write_json(value, out) calls write_json_with_metadata(value, None::<&()>, out).
New formatting seam: write_json_with_metadata<W: Write + ?Sized, M: Serialize + ?Sized>
(value: &(impl Serialize + ?Sized), meta: Option<&M>, out: &mut W).
Bug collection writer adds &ResultMetadata next to the existing bugs argument;
links writer adds &ResultMetadata next to links. Their JSON arms use the new seam,
NDJSON uses existing write_ndjson, tables retain existing rendering.
progress::truncated_event(metadata: &ResultMetadata, err: &mut dyn Write) serializes
one object with event="truncated" and flattened metadata, unconditionally when called.

Shared write_bug_page takes metadata instead of PageWindow and sends identical data
to the JSON writer and truncation helper. Ordinary callers construct Search metadata
from their effective window. Search execution uses plan.params.offset and removes
the redundant plan.offset field plus search/query initializer fields. My retains names with SearchParams, stores PageMetadata
per query before consuming bugs, and uses Categories only for multiple searches.
The truncation helper matches format: table human footer, Json human stderr,
Ndjson one structured event. Combined metadata never gets numeric offset prose.
Links uses ResultMetadata::Links, keeps prose warning for Table/Json and emits the
truncated event for Ndjson only; its JSON collection receives metadata in both states.

Collector CommandRunner.run_json(argv, resource_server=None, *, search_metadata=False)
adds a keyword-only allowance; preflight and enumerate_list_scope opt in at their
known search call sites, detail callers retain false. Validate optional meta with
closed keys {truncated,limit,offset,next_offset}, required boolean truncated and
nonnegative integer offset, optional nonnegative integer limit, next_offset only
with truncated true, positive limit and equality offset+limit. Reject booleans as
integers, out-of-u32 windows, unknown keys, and truncated true missing its cursor.
Do not alter existing iteration; metadata is validated and ignored by enumeration.

### Verification inventory

- Mode: focused-test. Contract: JSON envelope optional metadata and unchanged default
  envelope; output/formatting_tests.rs, test filter metadata. Red: metadata API absent
  or meta missing; green: make test-one T=metadata.
- Mode: focused-test. Contract: page/category/traversal shapes and cursor omission;
  output/pagination_tests.rs, metadata filter. Red: type/API absent; green same command.
- Mode: focused-test. Contract: automatic NDJSON truncation and no event when complete;
  output/progress_tests.rs and commands/runtime/search/paging_tests.rs. Red: prose
  cannot parse as JSON event; green: make test-one T=truncation.
- Mode: focused-test. Contract: command envelope metadata with projection preserved,
  zero/unbounded/paginate/offset/complete/truncated behavior; bug/list_tests.rs,
  bug/search_tests.rs, query/run_tests.rs. Red: meta absent; green: make test-one T=metadata.
- Mode: focused-test. Contract: combined my category flags/cursors with overlap and
  mismatched category sizes, no union cursor; bug/my_tests.rs. Red: meta absent or
  misleading numeric guidance; green: make test-one T=my.
- Mode: focused-test. Contract: links cap true/false metadata, no traversal cursor;
  bug/links_tests.rs. Red: meta absent; green: make test-one T=links.
- Mode: focused-test. Contract: published envelope schema admits metadata and rejects
  wrong types/unknown fields; commands/schema_tests.rs. Red: additionalProperties
  rejects valid meta; green: make test-one T=envelope.
- Mode: focused-test. Contract: imported/saved offset and explicit override use
  resolved params.offset; bug/search_tests.rs and query/run_tests.rs, metadata filter.
  Red: wrong offset/next_offset; green: make test-one T=metadata.
- Mode: focused-test. Contract: paginated search followed by save failure emits pages
  but no done; runtime/search/execution_tests.rs test failed_save_has_no_done.
  Red: temporarily move done before persistence; green: make test-one T=failed_save_has_no_done.
- Mode: focused-test. Contract: collector accepts old/new search envelopes and rejects
  malformed/meta-on-detail/error additions, without changing paging;
  content/skills/bzr-dependency-analysis/tests/test_collect.py metadata cases.
  Red: current exact-key rejection; green: python3 -B -m unittest discover -s
  content/skills/bzr-dependency-analysis/tests -p test_collect.py -k metadata.
- Mode: focused-test. Contract: CLI exact two/three envelope keys per command;
  tests/integration.rs cases envelope and saved_search_machine_cli. Red: existing
  assertions reject meta; green: make test-one T=envelope and make test-one T=saved_search_machine_cli.
- Mode: focused-test. Contract: embedded skill packaging/drift/install checks;
  agent-skills existing tests. Red: temporarily remove an embedded required reference and observe packaging failure,
  restore it, then run make skills-test for generated artifact consistency.
- Mode: task-test-not-applicable. Contract: human README/guide/ADR/spec descriptions;
  no executable consumes their explanatory prose. Inspect examples against output;
  do not add a prose snapshot test.

### Steps and evidence

1. Add command tests against existing handlers using wiremock fixtures; run named
   focused filters and retain expected missing-meta/prose failure before implementation.
2. Add typed metadata serialization tests, optional-envelope and automatic-event tests.
   Implement the exact interfaces above with exhaustive enum matching and serde.
3. Atomically migrate resource writers, shared rendering, list/search/query/my/links
   callers, resource-test helpers and integration exact-key assertions, preserving
   projections and checked fetching.
   Remove redundant plan.offset; collect my metadata before dedup. Only after all
   signatures compile run focused metadata/truncation filters; expect zero failures.
4. Add remaining boundary tests; run my/links filters. Cover empty/false, cap/true, overlapping union and complete categories.
5. Add schema tests first; observe valid metadata rejected; update closed meta schema
   shapes and version references. Run envelope filter; expect zero failures.
6. Add collector tests, observe old strict reader rejecting metadata; implement
   explicitly opted-in validation without changing paging/version declaration. Update
   any remaining integration coverage. Extend only removal-only fixture assertion
   doubles for new existing helpers; keep fixture-removal assertions unchanged. Run the named metadata/envelope/saved-search
   filters and complete collector suite. Add failed-save regression and verify its
   controlled ordering violation bites before restoring. Update human and embedded reference docs and functional phase assertions to exercise
   JSON metadata, bare NDJSON and parsed stderr events without --progress. Include
   credentialless search/links paths where supported, untruncated false cases and
   nonzero-offset next cursors. Existing live links verifies ordinary shape; new synthetic
   cap fixture verifies true at LINKS_MAX_NODES without seeding1000 live bugs.
7. Run cargo fmt, make check-commit, make lint, make skills-test sequentially under
   the reserved environment. Any red guardrail stops dependent work; diagnose from
   current artifacts rather than guessing. Commit product fix after green checks.
8. Coordinate full matrix with root's private images/VM; observe its exact candidate
   and command completion before PR. Preserve output references and elapsed durations.
9. Archive plan privately, remove only this created plan, verify no dangling links,
   commit cleanup with guards. Reconcile actual changed lines to estimate/checkpoint.
   Independently review clean committed candidate; fixes take separate commits/reviews.

Acceptance: specification Success contracts all pass their named arms; no extra input
or filtering behavior; count/unrelated JSON retain no meta; save/done ordering unchanged.
Rollback: revert this logical fix; no persisted data or schema migration. Temporary
fixture state cleans up under existing test harness rules. No deployed state changes.
