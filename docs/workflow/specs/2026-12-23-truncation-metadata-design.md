# Machine-readable truncation (#1331)

## Authority and outcome

[Issue #1331](https://github.com/randomparity/bzr/issues/1331) and its
[approved charter](https://github.com/randomparity/bzr/issues/1331#issuecomment-7986875771)
govern this change. JSON consumers of bug list/search/my, query run, and bug links
receive the existing observed truncation evidence in a typed result. NDJSON consumers receive
an automatic structured truncation event on stderr. Combined my queries report
independent category windows without implying one continuation offset for their union.
Count output and unrelated commands retain their current shapes.

## Contracts

The existing envelope retains `schema_version` and unchanged `data`; it gains
optional top-level `meta`. These result-producing commands include `meta.truncated`
for both true and false. The additive schema version is `4.0.10` per ADR0007.

Single search metadata is `{truncated, limit?, offset, next_offset?}`. Offset is the
initial effective request offset, default 0. Limit is the effective request limit
when present, including 0 for unbounded search. `next_offset` appears only on a
truncated bounded page and equals initial offset plus limit. Existing checked
window arithmetic remains authoritative; metadata construction introduces no new
arithmetic failure. `--paginate` and unbounded requests report false, no next cursor,
and the original request window rather than the final internal traversal offset.
An empty final page reports false, including a requested offset beyond the result set.

A single-category my invocation uses the single-search shape. A combined my invocation
(`--all` or `--created --cc`) uses `{truncated, categories}` where category keys are
only the queried members of `assigned`, `created`, and `cc`. Each value has the single
search shape. Aggregate truncation is their OR. No aggregate `next_offset`, `limit`,
or `offset` claims to represent the deduplicated union. Table truncation guidance
for combined categories recommends `--paginate`, without a numeric offset.

Bug links metadata is `{truncated, limit: LINKS_MAX_NODES}`. Existing traversal cap
semantics are retained. It has no offset or next_offset; depth/relation behavior stays
as today. JSON includes this metadata even for an empty traversal.

For NDJSON only, a truncated result emits exactly one compact stderr object
`{"event":"truncated", ...metaFields}` without requiring `--progress`. It replaces
the current truncation prose; stdout remains the bare domain records. Nontruncated
NDJSON adds no event. Table footers and existing JSON stderr guidance retain their
human-readable role, except combined my removes its misleading numeric continuation.
Existing page/done/error progress events and save-query failure ordering stay intact.

## Architecture and alternatives

Extend the existing output envelope owner with optional borrowed serializable
metadata. Existing plain `write_json` callers omit it. Add a focused
`output::pagination` module owning serializable page, categories, and links metadata.
The bug collection writers receive metadata; JSON uses it and NDJSON retains bare
rows. Search callers construct metadata from `Page` and their effective request window;
the shared output seam supplies the same value to its truncation event.
`execution.rs` migrates its duplicate rendering path to that shared seam. The
resolved `plan.params.offset` is authoritative; remove the redundant CLI-only
`SearchExecutionPlan.offset` and its search/query initializers. My owns
category evidence and aggregation, links owns traversal evidence. No filtering or
fetch ownership moves; no compatibility path or second envelope implementation.

A generic optional-field bag would be shorter initially but permit impossible
traversal cursors and combined global offsets. An untagged enum with page,
categories, and links variants expresses the approved shapes directly. A stderr-only
channel cannot satisfy JSON metadata criteria. Wrapping NDJSON records changes their
established stream contract. See [ADR0244](../../adr/0244-machine-readable-truncation.md).

The embedded dependency collector accepts optional valid search success metadata
only when its own constructed preflight/list-scope call explicitly admits it. Older
two-key success envelopes remain accepted; bug detail success and error envelopes
retain their strict keys. Metadata is validated but does not change collector paging
or synchronize its supported-version declaration (owned by #1343). Existing dependency
collector users rerun `bzr skills install` with their existing agent and scope after
upgrading the binary to replace previously extracted strict-reader copies.

## Failure model

1. Deployments/operators: CLI users and agents running the supported Rust1.89
   package on declared Linux/macOS/Windows targets; Bugzilla REST/XML-RPC servers
   reached through existing client/auth boundaries; stdout/stderr independently piped.
2. Assets/invariants: unchanged data projections and NDJSON row shapes, truthful
   observed overfetch/cap flags, independent category windows, checked cursor arithmetic,
   no offset guidance for a union, and existing terminal progress ordering.
3. Accepted classes: a server silently clamping a bounded overfetch probe or
   clamping/ignoring an unbounded request can hide rows because Bug.search supplies no total; this change reports the existing
   detection evidence and does not establish a stronger server completeness guarantee.
   False means no observed truncation; complete enumeration uses --paginate with a
   positive limit so server-clamped short pages still advance until an empty page.
   Existing best-effort writer I/O behavior remains unchanged. Numeric cursors are not
   snapshots: concurrent server mutations may alter later pages.
4. Covered elsewhere: existing paging validation/overfetch/MAX_PAGES checks own invalid
   windows and infinite traversal defense; existing client/auth and TLS controls own
   remote access. The functional matrix owns real-server response interoperability.

No new input, query construction, credential, network access, dependency or permission
is introduced. Existing JSON escaping governs metadata serialization. Embedded
reference edits describe these CLI contracts only.

### Threat model

- Boundary inventory: output serialization remains numeric/boolean evidence from
  validated windows. The embedded collector existing subprocess-output parser widens
  accepted search success records to optional metadata; no new subprocess is launched.
- Actors: the local operator selects the bzr executable and server; remote Bugzilla
  data remains untrusted. The collector does not trust arbitrary success key additions.
- Controls: explicit call-site allowance admits search metadata only on collector
  preflight/list-scope paths; validate closed keys, boolean truncated, integer windows
  and truthful next_offset relation. Strict detail/error envelopes remain. Collector
  existing bounded enumeration owns traversal. No secrets enter metadata.
- Outside this change: a malicious executable can invent data in both old and new
  envelopes; process trust remains with the operator. Existing CLI auth/TLS and
  collector policy controls cover server access; this change preserves them.

## Success and validation

- JSON metadata covers list/search/my/query-run/links with true/false and unchanged data.
- Empty, complete, truncated, offset, unbounded, paginate, and overflow cases preserve
  the stated cursor contract. Projected/custom fields retain their existing payloads.
- Combined my categories expose independent flags/cursors despite overlaps and unequal
  category sizes. Table/NDJSON guidance contains no aggregate numeric next cursor.
- NDJSON emits bare rows plus one automatic truncated event when needed; ordinary
  JSON/table and explicit progress/save ordering have regression coverage.
- Published envelope schema accepts metadata and rejects malformed types/unknown fields.
- CLI guide/README/embedded command recipes and functional assertions describe the
  implemented additive version and metadata, using the required companion surface.

Tests first: output/pagination sibling tests and existing command boundary fixtures;
focused make test-one filters establish failure on the old implementation and green
after each unit. Schema tests exercise the existing schema validator. Real-container
phases exercise credentialed and credentialless pagination, category aggregation,
links metadata and query run, including bare NDJSON and stderr event parsing. Links'
1000-node cap receives a synthetic bounded traversal fixture to avoid
expensive bulk fixture creation; real links runs prove false metadata shape and
NDJSON row homogeneity on ordinary traversals. The synthetic over-cap fixture proves
true and exactly one structured NDJSON truncation event. An imported/saved nonzero
offset is tested with and without CLI override, and a successful paginated search
followed by save failure proves no terminal done event. Embedded collector tests
cover optional metadata, older envelopes, malformed/unknown metadata, disallowed
detail metadata and unchanged strict errors/paging. Run make check-commit, make lint,
make skills-test, and the full supported functional matrix before opening the PR.
