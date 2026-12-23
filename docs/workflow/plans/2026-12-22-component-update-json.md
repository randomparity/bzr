# Component update JSON implementation plan

> Build directly as one coupled Cast unit. Archive this reviewed plan privately
> and remove it after Forge; keep the spec and ADR durable.

Branch: `feat/component-update-json-1377`.
BASE_BRANCH: `main`, pinned `1845eb84dd646347bcbb259b048b879fe01d97ff`.
Scope: https://github.com/randomparity/bzr/issues/1377#issuecomment-7979172617
Spec: `docs/workflow/specs/2026-12-22-component-update-json-design.md`.
ADR: `docs/adr/0241-component-update-json-input.md`.
Expected implementation size: 500–750 changed lines (M) — component resolver, paired CLI/command/schema tests, functional phases and required contract-version companions.
Fixed design denominator: M=250 from live issue #1377 Expected/Proposed approach,
parent #1336 and pinned component CLI/update source, as frozen in scope.
No deferrals. No ownership transition; preserve the public client type and shared
resolver. No new dependencies, configuration, transport or schema framework.

## Task 1: Resolve and validate component update inputs

Files: `src/cli/component.rs`, `src/commands/component/mod.rs`,
`src/commands/component/update.rs`; tests in sibling component CLI/update/mod files.

Interfaces: existing `from_json::read_object_or_default<T: DeserializeOwned + Default>(Option<&str>) -> Result<T>`
and `from_json::overlay<T>(Option<impl Into<T>>, Option<T>) -> Option<T>` feed the
private builder below. `ComponentAction::Update` dispatches to existing
`handle(&UpdateArgs<'_>, &CommandContext, &mut Writers<'_>) -> Result<()>`.
Existing `UpdateComponentParams<'_>` borrows resolved values for the client.

Verification:
- Mode: focused-test. CLI optional targets/JSON source: sibling CLI tests parse
  JSON-only and matching-target flags; expected red is unknown --from-json or
  missing required flags; green `make test-one T=parse_component_update`.
- Mode: focused-test. Agreement/blank/missing/no-change/overlay/null/type/unknown
  validation: sibling update tests use synthetic tempfiles and direct builder;
  red is absent resolver or erroneous acceptance; green `make test-one T=component_update`.
- Mode: focused-test. Dry-run/no connection, supported XML-RPC request omission
  and false, unsupported capability/no dispatch and token refusal: wiremock
  tests in update_tests; expected red is missing JSON resolution or wrong wire
  request; green `make test-one T=component_update`.

Add to the CLI Update variant (retaining its existing editable fields):
```rust
/// Read component fields from a JSON object (`-` reads stdin)
#[arg(long, value_name = "PATH")]
from_json: Option<String>,
/// Product containing the component
#[arg(long, required_unless_present = "from_json")]
product: Option<String>,
/// Current component name
#[arg(long, required_unless_present = "from_json")]
component: Option<String>,
```
Dispatch the new source with `from_json: from_json.as_deref()` and targets with
`product: product.as_deref(), component: component.as_deref()`. Update each
existing exhaustive match/construction in the three sibling test files with
`from_json: None` and optional target values. Extend help with the target
agreement rule and one JSON example.

Replace the old borrowed validation input with this complete private resolver:
```rust
use crate::commands::runtime::input::from_json;
use serde::Deserialize;

pub(super) struct UpdateArgs<'a> {
    pub(super) from_json: Option<&'a str>,
    pub(super) product: Option<&'a str>,
    pub(super) component: Option<&'a str>,
    pub(super) description: Option<&'a str>,
    pub(super) default_assignee: Option<&'a str>,
    pub(super) is_active: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonUpdateComponent {
    product: Option<String>,
    component: Option<String>,
    description: Option<String>,
    default_assignee: Option<String>,
    is_active: Option<bool>,
}

#[derive(Debug)]
struct ResolvedUpdate {
    product: String,
    component: String,
    description: Option<String>,
    default_assignee: Option<String>,
    is_active: Option<bool>,
}

fn resolve_target(cli: Option<&str>, json: Option<String>, name: &str) -> Result<String> {
    let value = match (cli, json) {
        (Some(cli), Some(json)) => {
            if cli != json {
                return Err(BzrError::input_field(
                    format!("--{name} conflicts with --from-json '{name}'; use matching targets"),
                    name,
                    None,
                ));
            }
            json
        }
        (Some(value), None) => value.to_string(),
        (None, Some(value)) => value,
        (None, None) => return Err(BzrError::input_field(
            format!("'{name}' is required; set --{name} or --from-json '{name}'"),
            name,
            None,
        )),
    };
    if value.trim().is_empty() {
        return Err(BzrError::input_field(
            format!("--{name} must not be empty"), format!("--{name}"), None,
        ));
    }
    Ok(value)
}

fn build_update_input(args: &UpdateArgs<'_>) -> Result<ResolvedUpdate> {
    let input: JsonUpdateComponent = from_json::read_object_or_default(args.from_json)?;
    let input = ResolvedUpdate {
        product: resolve_target(args.product, input.product, "product")?,
        component: resolve_target(args.component, input.component, "component")?,
        description: from_json::overlay(args.description, input.description),
        default_assignee: from_json::overlay(args.default_assignee, input.default_assignee),
        is_active: from_json::overlay(args.is_active, input.is_active),
    };
    if input.description.is_none()
        && input.default_assignee.is_none()
        && input.is_active.is_none()
    {
        return Err(BzrError::input(
            "no fields to update; specify --description, --default-assignee, or --is-active \
             (or set them in --from-json)".into(),
        ));
    }
    Ok(input)
}
```
The handler starts `let input = build_update_input(args)?;` and constructs its
existing `UpdateComponentParams` using `&input.product`, `&input.component`,
`input.description.as_deref()`, `input.default_assignee.as_deref()` and
`input.is_active`. Preserve the existing preview/gates/client call unchanged;
the success message/result use `input.product`/`input.component`, not raw args.
Delete the obsolete `validate` function.

Add table-driven builder tests for independent product/component sources,
matching dual targets, each conflict, missing and whitespace targets (assert
structured `--product`/`--component` fields for flags-only blank targets), required
mutable fields, null omission, false and both boolean override directions,
text overrides, malformed/array/scalar/unknown/wrong-type input and missing file.
Retain existing token test and send JSON through supported-capability wiremock.
Assert the actual request omits unsupplied mutable keys and preserves false.
Add unsupported stock wiremock with XML-RPC expectation zero. Invalid inputs
and dry-run tests use an empty isolated config or a mock with zero requests.
Tests must use independent Tokio runtimes per async test and synthetic secrets.

## Task 2: Publish the schema and exercise real CLI sources

Files: `schemas/component-update-input.json`, `src/commands/schema.rs`,
`src/commands/schema_tests.rs`, `tests/integration.rs`,
`tests/functional/phases/04-components.sh` and `18-completion-schema.sh`.

Interfaces: registry `SCHEMAS: &[(&str, &str)]`; existing schema drift helpers
`schema_accepts(name, &Value) -> bool`, `assert_conforms(name, &Value)` and actual
CLI `dispatch` parser. Use the existing integration binary process helpers.

Verification:
- Mode: focused-test. Published schema shape and parser agreement for optional
  nullable target/text/bool properties and closed objects: schema_tests;
  red is absent schema or former removed-schema negative assertion; green
  `make test-one T=component_update_input` and
  `make test-one T=execute_list_json_is_array_of_names` (require nonzero test counts).
- Mode: focused-test. Binary file/stdin and malformed input paths: integration
  tests; red is unsupported flag or wrong preview/error; green
  `make test-one T=component_update_json_cli`.
- Mode: focused-test. Real stock capability refusal, credentialless preview,
  target failures and schema publication: phase04/18; first baseline must fail
  the added JSON tests; final `make functional-test-all` must pass. Coordinate
  exclusive VM/private images with campaign before starting.

Create this complete schema and insert its sorted include after update-dry-run:
```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://github.com/randomparity/bzr/schemas/component-update-input.json",
  "title": "ComponentUpdateInput",
  "description": "Object payload for component update --from-json. Product and component may come from CLI or JSON; repeated targets must agree. CLI editable fields override JSON. This schema describes payload shape; targets and a mutable field are required after merging.",
  "type": "object",
  "properties": {
    "product": {"type": ["string", "null"]},
    "component": {"type": ["string", "null"]},
    "description": {"type": ["string", "null"]},
    "default_assignee": {"type": ["string", "null"]},
    "is_active": {"type": ["boolean", "null"]}
  },
  "required": [],
  "additionalProperties": false
}
```
Replace the two existing schema-absence assertions with presence checks; phase18
retrieval must succeed and assert closed object, five properties, optional
nullable strings and bool. Schema drift tests compare representative accepted
objects (`{}`, nulls, false, target-only, mutable-only and complete) and reject
wrong types/unknown fields/scalars/arrays; separately verify merged command
validation since payload shape does not require targets or changes.

Integration tests run `env!("CARGO_BIN_EXE_bzr")` with an isolated nonexistent
config and `--json --dry-run component update --from-json`, using tempfile path
and piped stdin. Assert identical preview targets and false; malformed input
exits7. A scoped child fixture cleans up process state on failure.

Extend phase04 before its existing owned temporary-directory cleanup. Create a
JSON file containing `FuncTestProd`, `Backend` and `is_active:true`; invoke
credentialless public-server dry-run with `--is-active false` and equal target
flags, asserting false and null for omitted text. Invoke stdin with mixed target
sources; assert same shape. Reject each conflict, missing/blank targets,
malformed/non-object/unknown/wrong-type JSON and no-change JSON with exit7.
Normal JSON update on stock exits15 without a mutation. Existing flag tests
remain. Phase18 schema command runs via the public credentialless server too.

## Task 3: Version, docs and full verification

Files: `src/output/mod.rs`, `src/commands/schema_tests.rs`, `README.md`,
`docs/bzr-cli.md`, `content/skills/bzr-reference/reference/commands.md`,
`content/skills/bzr-reference/reference/json-recipes.md`,
`tests/functional/phases/08-bugs.sh`, `08e-bugs-restricted-access.sh`,
`18a-json-envelope.sh`, `18d-dependency-analysis.sh`.

Interfaces: `pub const SCHEMA_VERSION: &str`; existing version examples and
functional expected-version literals. Change the enumerated current literals
from 4.0.7 to 4.0.8; do not edit historical records or release changelog.

Verification:
- Mode: focused-test. Version consistency: `mutation_schema_version` and existing
  JSON envelope checks; red is expected4.0.8 against old constant; green
  `make test-one T=mutation_schema_version`, then full functional matrix.
- Mode: focused-test. Embedded guide packaging/drift: existing skills checks;
  controlled old binary or mismatched current source must fail drift; green
  `make skills-test` after rebuild.
- Mode: task-test-not-applicable. Human-facing CLI/README guidance: no executable
  consumer validates prose semantics; inspect against CLI help and spec instead
  of snapshotting prose wording.

Update component update's synopsis/table/examples and schema list in
`docs/bzr-cli.md`: optional JSON/target flags, per-target agreement, editable
CLI precedence, false, omission, same dry-run validation and RedHat/API-key
restriction. Add one example/schema reference to affected embedded guides.

Run scoped checks through red/green; prove tests bite by disabling target
conflict rejection, bool CLI overlay and schema closedness one at a time,
observe named failures, restore and rerun. Retain evidence in private ledger.
Then `cargo fmt`, `make check-commit`, `make lint`, `make skills-test`, and
coordinated full `make functional-test-all`. Record first findings and duration.
Run gates bare, preserving original process handles and inherited private temp
binding. Before each commit review the diff and use installed precommit hooks;
prepush must run its full suite on the actual pushed candidate.

After assembled checks, measure added+deleted implementation lines excluding
ADR/spec/plan. Above1000 stop at Forge checkpoint and return exact range and
criterion-linked split mapping for root decision. Correct inaccurate estimate
independently without trimming required coverage. Record Cast final-review
not-required, then archive/remove this transient plan, verify no dangling links,
and commit before independent whole-branch/security reviews. Preserve spec/ADR.
Review fixes must be checked and separately committed; D230 permits at most five
independent branch passes only while findings decline. Push and create the PR
after exact-head local review, simplification and claim gates. Hand off only
after PR CI is green and mergeability is confirmed; do not merge or remove the
branch/worktree.
