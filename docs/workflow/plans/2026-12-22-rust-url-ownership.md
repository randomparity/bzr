# Implement Rust URL ownership enforcement

Goal: enforce #1436's approved static syntax and reconcile production consumers.
Architecture: one new URL visitor consumes the existing Fact/discovery/checker boundary.
HTTP diagnostic collection remains the existing owner. Make's canonical URL gate invokes both.
Tech stack: Rust/syn/proc-macro2, Make; synthetic Rust fixtures.
Expected implementation size: 800–1200 changed lines (L) — measured reusable visitor340/tests307/policy68 plus type-identity and diagnostic fixtures, shared plumbing and inventory docs.

## Global Constraints

Rust 1.89.0; existing syn 3.0.10 and proc-macro2 1.0.107 only. No dependency, policy or
toolchain changes. Preserve runtime URL behavior. No real credentials or keychain access.

## File map

- Create tools/http-diagnostics/src/server_urls.rs and server_urls_tests.rs: bounded URL
  candidate collection, source scan and its synthetic fixtures.
- Modify tools/http-diagnostics/src/main.rs and main_tests.rs: policy-label/remedy parameters
  and exact count/location detail; preserve HTTP fact identities and diagnostic coverage.
- Create tools/http-diagnostics/server-urls.tsv: reviewed URL expression approvals, separate
  from tools/http-diagnostics/policy.tsv, which must remain unchanged.
- Modify Makefile check-server-urls: invoke the Rust URL mode in the established recipe.
- Modify docs/development/url-consumers.md: reconcile production consumers, syntax limits,
  both manual matches! checks and distinct identity policies.

One cohesive task follows; there is no caller migration outside the static checker and no
obsolete runtime path. Reuse only approved blobs from 01cc8b8ca00354ee19c2518760e8ebac258f705d;
never alter that preserved branch. Compare the actual diff against the current base.

## Task: Type-owned static URL classifications

### Interfaces

Consumes existing `normalized(Span) -> String`, `Fact`, `counts(&str, &[Fact])`,
`discover(&Path, &mut Vec<PathBuf>)`, and `policy_path(&Path) -> String` in main.rs.
Introduce `server_urls::run(&Path, bool) -> Result<(), String>` and private
`collect(&str, &str) -> Result<Vec<Fact>, String>`.
Generalize `parse_policy_for(&str, &str)` and `check_classifications_for(actual, locations,
approved, label, remedy) -> Result<(), String>`; keep HTTP wrappers and keys unchanged.
The URL visitor owns its lexical site stack and aliases/bindings, independent of HTTP scope.
CLI developer mode becomes `http-diagnostics [--server-urls] [--inventory]`.

### Verification

- Mode: focused-test; contract implementing-type identity; server_urls_tests.rs
  `identical_methods_on_distinct_types_require_distinct_approvals`; without impl tracking,
  equality of two keys makes assert_ne fail. Green command:
  `cargo test --locked --manifest-path tools/http-diagnostics/Cargo.toml --quiet`.
- Mode: focused-test; contract supported syntax/bindings; retained server_urls_tests.rs
  candidates, aliases, endpoint/macro vocabulary, typed locals/parameters, block/function
  scope and shadow initializer cases. Red if URL join is omitted or filesystem join leaks;
  same exact green command.
- Mode: focused-test; contract policy reconciliation/diagnostics; exact-count, malformed,
  duplicate, stale and multiline location tests in sibling tests. Red if a moved approval
  passes, a missing rationale is accepted or earlier duplicate location is absent;
  same exact green command.
- Mode: focused-test; contract integration and approved production inventory;
  `make check-server-urls` must fail before Rust mode/classifications exist, and pass after
  integration; preserve HTTP/Python/collector output and zero exit.
- Mode: task-test-not-applicable; human consumer inventory wording and exception rationale
  require source-to-document review, not a prose snapshot test.

### Steps

1. Fresh baseline: make setup, make check-commit, make lint in detached base checkout.
   Capture exact base, environment, exits and CI evidence. Stop on unresolved failures.
2. Stage shared policy helpers, module registration and the matching location type first.
   Install the retained visitor/tests, then add the ownership regression and observe the
   exact assert_ne red failure before implementing impl identity. A compile failure is not proof.
3. Reuse the preserved URL visitor/tests; use a separate impl scope component containing
   normalized node.self_ty and node.trait_ path. Traverse impl only when not cfg(test).
   Update lexical bindings only after visiting each initializer. Preserve block/function
   snapshots and explicit filesystem overrides. Restore after deliberate mutation proof.
4. Generalize existing policy helpers to accept label/remedy; retain wrappers for HTTP.
   Store URL occurrence lines as a vector per key; report observed/approved counts and each
   matching file:line on mismatch, plus policy row for stale records. Add synthetic tests
   for duplicate earlier/later lines, malformed policies and identical moved methods.
5. Add the new Rust mode Make invocation before creating server-urls.tsv; run
   `make check-server-urls` and require failure naming the missing URL inventory. Inventory using `cargo run --locked --quiet --manifest-path
   tools/http-diagnostics/Cargo.toml -- --server-urls --inventory`.
   Review each candidate against current source before writing rationale. Compare retained
   approvals to newly type-qualified sites; retain only live, correctly owned expressions.
6. Keep existing Make recipe checks intact; write reviewed inventory and run the same
   Make command green. Reconcile production inventory and document unsupported syntax, both manual checks and
   unchanged hostname/endpoint/origin/raw-cache distinctions.
7. Run focused tests and make check-server-urls; expect all pass. Format standalone package,
   run make check-commit and make lint; inspect diff and commit logical implementation.
8. Archive this reviewed plan under private .agent/sdd and remove the newly created plan
   after Forge, checking durable docs have no links to it. Preserve spec/ADR. Commit removal
   before branch review; do not claim review of a later authored commit from an earlier HEAD.
9. Build release on the committed candidate, fix HEAD and binary digest; run approved
   bz50/bz52/bz53 functional arms sequentially and verify checkout-container absence after
   each. Run independent exact-HEAD branch review and security review if triggered, simplify,
   then publish through the quest delivery gates and hand off without merge.

### Cleanup and rollback

Synthetic fixtures use in-memory source strings; any filesystem test uses unique temporary
paths and cleans its own state. Restore deliberate mutation immediately after the expected
red run. Revert this branch's commits to remove enforcement if necessary; no runtime data or
migration needs rollback. Leave other worktrees, claims, images and tags untouched.

### Ownership change code

The retained module's impl visitor is replaced with this complete method:

```rust
fn visit_item_impl(&mut self, node: &'ast syn::ItemImpl) {
    if test_only(&node.attrs) {
        return;
    }
    let owner = normalized(node.self_ty.span());
    let owner = match &node.trait_ {
        Some((path, _)) => format!("{} for {owner}", normalized(path.span())),
        None => owner,
    };
    self.scope.push(format!("impl[{owner}]"));
    visit::visit_item_impl(self, node);
    self.scope.pop();
}
```

Regression fixture (private collect/facts helpers are in the retained sibling test module):

```rust
#[test]
fn identical_methods_on_distinct_types_require_distinct_approvals() {
    let left = facts("impl First { fn endpoint() { Url::parse(base); } }");
    let right = facts("impl Second { fn endpoint() { Url::parse(base); } }");
    assert_eq!(left.len(), 1);
    assert_eq!(right.len(), 1);
    assert_eq!(left[0].tokens, right[0].tokens);
    assert_ne!(left[0].key("src/fixture.rs"), right[0].key("src/fixture.rs"));
    assert_eq!(left[0].site, "impl[First]::endpoint");
    assert_eq!(right[0].site, "impl[Second]::endpoint");
}
```

For the deliberate proof, run this test against the retained unmodified impl visitor first;
expect assert_ne to fail, with both keys owning only endpoint. Install the method above and
rerun the same test; expect pass. For trait identity add First/Second implementations with
the same self type and assert distinct sites containing the respective trait path. For the
policy move fixture build an approved map from First, reconcile against Second and assert
both an unclassified source location and stale policy row. Count/location fixtures use two
identical expressions separated by newlines and a one-count approval, then require both
file:line entries and observed 2 / approved 1 in the error.
