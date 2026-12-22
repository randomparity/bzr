# Rust URL ownership enforcement

## Problem and authority

Issue #1436, under #1429/#1425, requires a static Rust ownership guard and a
reconciled consumer inventory. The approved scope is
[WORK:SCOPE](https://github.com/randomparity/bzr/issues/1436#issuecomment-7958539099).
D214 approves the concrete design. This changes development enforcement only.

## Architecture

Extend the existing standalone `tools/http-diagnostics` syn visitor with a focused
`server_urls` module. Keep HTTP collection and existing approval identities intact.
The existing `Fact` and exact-count classification checker remain shared owners;
make policy labels and remediation text parameters rather than copy the checker.
The new URL collector alone adds implementing-type identity to its site stack.
No runtime caller migrates. There is no runtime obsolete path or compatibility shim.

URL facts are keyed by kind, repository-relative file, lexical module/function site,
normalized impl self type (and implemented trait when present), normalized expression,
and exact occurrence count. An expression moved between identical method names on
different types is an unapproved new key plus a stale old key. Whitespace is normalized
through existing token parsing; line numbers are diagnostics, not approval identity.
Use `impl[<self type>]` and `impl[<trait> for <self type>]` site components.

Scan the production `src/` tree using existing deterministic source discovery, excluding
`*_tests.rs`, `test_helpers.rs` and explicit `#[cfg(test)]` functions/modules/impls.
Function-local scoping and cfg exclusions cover free functions and impl methods. Default trait
bodies require manual ownership review; implemented-trait identity does not cover declarations.
Tests are not production policy. Parse errors, unreadable sources, missing inventory,
malformed rows, duplicates, zero counts and absent review rationale fail with a remedy.
Unknown candidates or count mismatches report the source file, all matching occurrence
lines, actual and approved counts, owning site and shared-helper/classification remedy.
Stale rows report the policy line and removed source key. Preserve existing HTTP gate
semantics and approved keys; additional count/location detail may clarify its failures.

## Supported syntax

Reuse the bounded parser from preserved commit 01cc8b8ca00354ee19c2518760e8ebac258f705d,
with the implementing-type identity correction. It recognizes Url-qualified parse calls,
renamed Url/percent-encoding imports, direct Url type aliases, URL methods, slash trimming,
and endpoint strings (`rest/`, `/rest`, `xmlrpc.cgi`, `show_bug.cgi`, `buglist.cgi`).
Ambiguous join/path/credential methods require URL lexical names, aliases, or supported
binding evidence. Explicit Url/Path/PathBuf locals and parameters override lexical names.
Parenthesized and reference receivers preserve evidence. Lexical function/block binding
state is scoped; a shadowing initializer is visited with the previous binding before the
new declaration updates its evidence. Include both URL-to-filesystem and reverse reuse.
Formatting/list macro argument expressions are parsed for format, format_args, write,
writeln and vec (including vec repetition). Do not claim macro expansion or type checking.

Record specialized exceptions in `server-urls.tsv`, with expression-specific rationales.
The complete human inventory documents consumers delegated to shared helpers, resource URL
data, trust probes, diagnostic labels and non-production tooling. Document both manual
`matches!` scheme checks at `src/client/mod.rs:292` and
`src/commands/config/import_bugzillarc.rs:236`: macro token trees are not traversed there.
Hostname selection, lexical endpoint equality, tuple origins and exact raw credential-cache
identity remain distinct. The guard does not replace human review of arbitrary inference,
alias scope, dataflow or unsupported macro expansion.

## Integration and constraints

`make check-server-urls` retains the #1435 HTTP prerequisite, Python guard/tests and collector
case. Append the Rust URL mode invocation. Existing lint and CI callers already invoke that
canonical recipe. No CI duplication or new runtime flags.

Rust 1.89.0; existing syn 3.0.10 and proc-macro2 1.0.107 only. No dependency, policy or
toolchain changes. Preserve runtime URL behavior. No real credentials or keychain access.

## Success and validation

The supported syntax named above produces exact, type-owned approval keys. Focused tests
cover candidates, approved shared calls, exact counts, stale/invalid policies, identical
moved methods, filesystem exclusions, binding reuse and initializer order. Deliberately
remove implementing-type tracking and observe the ownership test fail, then restore it.
Integration runs the real command against production sources and proves the current reviewed
inventory passes. Temporarily alter a synthetic fixture's expression/count/type and observe
rejection; do not alter actual runtime behavior for a proof.

Reconcile inventory against production-source searches and record each detected operation's
rationale. Existing HTTP tests remain green. Run make check-commit and make lint; run
applicable skills checks when their boundary is touched. Build the release binary from the
committed candidate and run the supported bz50/bz52/bz53 matrix sequentially using approved
private images. Verify fixed HEAD/binary digest and container cleanup. Observe GitHub CI on
the pushed exact candidate; hand off a reviewed green mergeable PR, without merging.

## Failure model

- Actors and deployments: repository maintainers on macOS/Linux; local lint and CI jobs
  reading this checkout's Rust source and reviewed policy files.
- Invariants and assets: source approval specificity, diagnostic guard coverage, accurate
  actionable failures, reproducible source inventory, unchanged runtime URL/credential rules.
- Accepted failure classes: static approximations outside the supported syntax above require
  human review because this is not a type checker; the two documented matches! checks are
  manually reviewed. No claim of enforcement for arbitrary dataflow or macro expansion.
- Covered elsewhere: #1434 shared examples/installed/live proof; #1435 Python guard/UTF-8/
  initial integration; #1426–1428 runtime mechanics; #1375 precedence/web; #1339 profile edits.

## Threat model

- Boundaries: local source and policy text enter the existing syn parser/checker; no new
  network or runtime boundary is added or widened.
- Actors: repository contributors supply source changes; reviewer-approved classifications
  are trusted. This guard supports review, and does not defend against a contributor who
  controls both source and approvals without review.
- Controls: syntax parse errors fail; exact-key/count reconciliation rejects unreviewed or
  stale supported facts; diagnostics carry locations and remediation without executing source.
- Out of scope: runtime URL validation, actual credentials, arbitrary Rust semantic analysis
  and hostile replacement of the guard itself; runtime owners and human review retain these.

## Decision

[ADR0237](../../adr/0237-rust-url-ownership-enforcement.md) records the ownership boundary.
