# Query run filter overrides implementation plan

Goal: allow invocation-only replacement of the sixteen shared saved-query filters.
Architecture: shared clap groups feed borrowed optional overrides into the existing
owned SearchParams copy. Existing normalization, request execution, field/server
selection and saved-query storage remain responsible for their current contracts.
Tech stack: Rust, clap derive, Tokio, wiremock, Bash functional harness.
Expected implementation size: 850–950 changed lines (M) — measured shared argument migration, typed and request coverage, functional cases and guides.

## Global Constraints

Rust/Cargo 1.89.0 is the project floor. No dependencies or toolchain changes.
Preserve the current-thread Tokio runtime. Supported release targets remain
x86_64-unknown-linux-gnu, aarch64-unknown-linux-gnu, powerpc64le-unknown-linux-gnu,
s390x-unknown-linux-gnu, aarch64-apple-darwin, x86_64-pc-windows-msvc and
aarch64-pc-windows-msvc. User output uses Writers. Unit tests use sibling files.

## File map and ownership

- src/cli/query.rs: replace QueryRunFilterArgs with shared RunArgs groups and a
  borrowed filter_overrides method. src/cli/mod.rs removes the obsolete test export.
- src/types/bug/search.rs: additive Overrides fields, private lookup through the existing field macro and
  mapped application; SearchParams continues owning the resulting filter lists.
- src/commands/query/run.rs: consume shared groups, retain execution/selection policy.
- src/cli/query_tests.rs and src/cli/mod_tests.rs migrate private RunArgs patterns
  and cover parser parity. src/types/bug/search_tests.rs covers typed application.
- src/commands/query/run_tests.rs migrates private constructors and proves actual
  requests, saved-content stability, selected server and field behavior.
- tests/functional/phases/14-queries.sh adds bounded real-server query fixtures.
- docs/bzr-cli.md and content/skills/bzr-search-report/SKILL.md describe the changed
  flag surface and invocation-only replacement; no checker or schema changes.
- The spec and ADR0242 record the contract. This newly-created plan is transient:
  archive it under ignored .agent/sdd and remove it after Forge before branch review.
  ADR index is campaign-owned and uncoupled; no tracked links point to this plan.

## Task: Complete the shared run-filter contract

The CLI/type/runtime/test changes form one tightly coupled deliverable. The old
partial argument path is removed, its callers migrate, and no compatibility shim
is retained. Public Overrides retains its existing fields and Default constructors.

### Interfaces

Consumes existing `BugFilterArgs`, `BugActorFilterArgs`, `FieldArgs`, `FilterField`,
`FIELD_MAPPINGS`, `SavedQuery::to_search_params(&self) -> SearchParams` and
`SearchParams::apply_overrides(&mut self, Overrides<'_>)`.
Adds `RunArgs::filter_overrides(&self) -> Overrides<'_>` and a private
`Overrides::filter(&self, FilterField) -> Option<&[String]>` accessor.
RunArgs contains flattened `filters: BugFilterArgs`, `actor_filters:
BugActorFilterArgs`, `field_args: FieldArgs`; old separate url/fields members go away.
Public Overrides gains product/component/status/assigned_to/creator/priority/severity/tags
as Option<&'a [String]>. Other scalar and slice members remain as currently defined.

### Verification

- CLI acceptance and wiring — Mode: focused-test. Extend parser tests in
  src/cli/query_tests.rs to parse the sixteen flags, repeat each new flag, preserve
  order and accept --fields/--exclude-fields. Red: currently unsupported flags
  cause clap errors. Green: `make test-one T=parse_query_run` passes.
- Type replacement/retention/empty slice — Mode: focused-test. Add field-table
  cases in src/types/bug/search_tests.rs for eight new override fields and existing
  slice behavior. Red: new fields fail to compile, then absent application yields
  retained old values. Green: `make test-one T=apply_overrides` passes.
- End-to-end request semantics — Mode: focused-test. Add query_run override cases
  in src/commands/query/run_tests.rs using parser-created RunArgs, isolated Config
  and MockServer. Seed a full saved query for each kind, record its serialization,
  execute repeated replacements, inspect received GET query pairs, assert omitted
  values and quicksearch/raw parameters survive, then compare saved serialization.
  URL fixtures include bug_status=NEW and raw status=RESOLVED: supplied status
  replaces the complete outgoing list; omission preserves both prior inputs.
  Red: new flags fail parsing or old saved pairs remain. Green:
  `make test-one T=query_run` passes, including field/server regressions.
- Existing invalid input behavior — Mode: focused-test. Execute bare actor
  negation and negated filter plus imported raw chart. Expect existing input error
  and no bug-search request. Green: `make test-one T=query_run` passes.
- Live result targeting — Mode: focused-test. Extend phase14 with named fixtures
  that distinguish old saved values from repeated replacement values, including
  actor/tag selection, omitted filters, structured/free-text/imported queries and
  credentialless reads; assert result IDs and unchanged query show output. Red
  against base binary: the added flags are rejected. Green:
  `make functional-test-all` passes for 5.0, 5.2 and 5.3 after root grants runtime.
- Human CLI guide/embedded usage/ADR — Mode: task-test-not-applicable. These
  describe the above execution contract; prose search assertions do not establish
  correctness. Existing skills package and flag drift gates still run.

### Steps

1. Extend parser tests for unsupported flags; run `make test-one T=parse_query_run`
   and retain the expected clap failure. Add type/request tests before behavior.
2. Replace the old run-filter type and flat field members with shared groups.
   Translate the groups with this complete method:

```rust
impl RunArgs {
    pub(crate) fn filter_overrides(&self) -> Overrides<'_> {
        fn supplied(values: &[String]) -> Option<&[String]> {
            (!values.is_empty()).then_some(values)
        }
        Overrides {
            product: supplied(&self.filters.product),
            component: supplied(&self.filters.component),
            status: supplied(&self.filters.status),
            priority: supplied(&self.filters.priority),
            severity: supplied(&self.filters.severity),
            whiteboard: supplied(&self.filters.whiteboard),
            target_milestone: supplied(&self.filters.target_milestone),
            version: supplied(&self.filters.version),
            op_sys: supplied(&self.filters.op_sys),
            platform: supplied(&self.filters.platform),
            resolution: supplied(&self.filters.resolution),
            qa_contact: supplied(&self.filters.qa_contact),
            url: supplied(&self.filters.url),
            tags: supplied(&self.filters.tag),
            assigned_to: supplied(&self.actor_filters.assignee),
            creator: supplied(&self.actor_filters.creator),
            ..Overrides::default()
        }
    }
}
```

3. Add the eight optional public fields and reuse the existing field-access macro
   for the private lookup, placed after the macro definition:

```rust
impl<'a> Overrides<'a> {
    fn filter(&self, field: FilterField) -> Option<&'a [String]> {
        *filter_field_arm!(self, field, assigned_to)
    }
}
```

   Replace the eight old slice-application branches with:

```rust
for mapping in FIELD_MAPPINGS {
    if let Some(values) = o.filter(mapping.field) {
        *self.get_field_mut(mapping.field) = values.to_vec();
        self.raw_params.retain(|(key, _)| key != mapping.struct_field);
    }
}
```

4. In run::handle destructure FieldArgs fields/exclude_fields and remaining
   RunArgs values, use args.filter_overrides(), then preserve the scalar assignment,
   search execution and error remapping. Migrate private tests to shared groups,
   remove obsolete QueryRunFilterArgs export and implementation-specific wiring
   tests in favor of parser/request behavior. No public constructor is removed.
5. Run focused green commands. Prove tests bite by removing one new override
   application, observing failure, restoring and rerunning the relevant case.
6. Add phase14 fixtures and docs examples for per-run product/status/actor/tag
   replacement. Fixture bugs/query names use existing harness unique names and
   cleanup policy; credentialless cases use synthetic isolated config without keys.
   Retain existing server/field precedence cases and add assertions where needed.
7. Regenerate embedded payload with `cargo build --locked`; run `make check-commit`,
   `make lint` and `make skills-test`. Commit the locally green implementation with
   installed hooks. From the clean committed checkout run `cargo build --locked
   --release`; verify `target/release/bzr --version` against `git rev-parse --short=8
   HEAD`. Run the authorized three-version matrix with explicit
   `BZR_BIN="$PWD/target/release/bzr"` and the assigned private image per version.
   Record unchanged committed HEAD and binary digest before/after the live matrix.
   Keep the deliberately failing base-binary check separate from green evidence.
8. Record Forge contract evidence and measure actual implementation lines against
   M250 (over1000 stops for root). Archive/remove this plan in a separate green
   commit, check there are no dangling tracked links, then fresh whole-branch review,
   security review, simplification and verified green PR handoff. Do not merge.

## Cleanup and rollback

No persisted migration or external service change. Reverting the implementation
restores the previous CLI surface. Synthetic files use temporary-directory guards;
functional harness owns its bugs/config/container cleanup. No actual keychain access.
