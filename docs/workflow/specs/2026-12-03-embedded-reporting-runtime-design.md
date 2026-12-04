# Python boundary for installed reporting inputs

## Authority and outcome

[Reviewed design charter](https://github.com/randomparity/bzr/issues/1045#issuecomment-7395754502),
claim `q1045-9bf29704`, full-spec M / fixed 250-line denominator. The operator authorized design
of an installed Python 3.9 strict UTF-8/JSON step retaining the shared jq predicates. The operator
subsequently authorized [implementation and verification](https://github.com/randomparity/bzr/issues/1045#issuecomment-7397278023),
including the additional weekly prerequisite. The operator also adopted the bounded
[first-review corrections](https://github.com/randomparity/bzr/issues/1045#issuecomment-7397966632),
including errno-preserving selector stat and verified macOS spool privacy before stdin.
Prior code `968b8993` was unmergeable; its passing gates did not establish byte integrity.
Exclusions stay #1044 installer, #1065 fixture classification and #1047 demos. ADR 0119 retains
runtime ownership and delivery; ADRs 0018/0023 retain offline extraction and immutable publication.

## Evidence and selected boundary

jq cannot own the byte-validity promise. The last independent passes found: raw slurping changes a
valid multibyte character split across a read boundary; jq 1.6 can discard terminal NUL bytes;
structured and raw readers accept malformed UTF-8 and non-JSON numbers such as `01`/`NaN`.
The first loses valid evidence and query identity. The others let damaged files reach publication.
The concrete symlink status repairs and the nine earlier corrections remain required.

Implement **one installed POSIX entrypoint, `scripts/validate-json.sh FILE`**, invoked through `sh`.
It centralizes Python availability/status handling and contains the small standard-library Python
validation program. There is no separate Python executable to discover and no execute-bit promise.
Python owns bytes, JSON syntax and Unicode validity; `report-contract.jq` keeps field, snapshot,
required-field and compatibility policy. Rust keeps query parsing, aliases and override precedence.
Remove jq `parse_document` and every raw-slurp prevalidation path; retain structured jq readers.

This adds Python 3.9+ to weekly-status prerequisites. Dependency-analysis already needs Python 3.9,
but that does not make it an existing prerequisite for weekly-only users. No Python package,
network fetch, Rust command, persisted key, installer behavior or automatic runtime installation is added.
The caller supplies the interpreter; missing/unsupported Python fails as unavailable, never no-match.

## Exact validator contract

The only argument names a stable, replayable regular file; readable links to such files remain valid.
No stdin mode, output format, configuration or schema flag. Refuse nonregular sources before reading
with status 2. One-shot streams/process substitutions are not replayable captures; the stdin entrypoint
spools once. Owned fixtures use files in their private work directory.
The step is read-only and emits no payload on stdout. It reads the complete file in binary mode,
then decodes UTF-8 strictly and parses exactly one JSON value, allowing surrounding JSON whitespace.
A read error never becomes a successful parse of a prefix. It never rewrites or re-encodes the file.

| Input policy | Adopted behavior |
| --- | --- |
| UTF-8 | Reject malformed sequences; accept literal U+FFFD and valid multibyte characters at any read offset. |
| Escapes | Preserve escaped NUL and valid pairs. Reject isolated high and low surrogates; low-surrogate rejection intentionally tightens jq's observed replacement behavior. |
| Signature | Accept one initial UTF-8 BOM, retaining jq 1.6/1.7 behavior; do not accept UTF-16/32 or strip other bytes. |
| Cardinality | Empty, whitespace-only, concatenated values, trailing NUL and other trailing non-whitespace fail. A literal JSON null is syntactically valid, then fails the snapshot predicate. |
| Numbers | Standard JSON grammar; reject leading zeros and NaN/Infinity. Do not introduce a range/precision policy or numeric conversion. |
| Objects | Retain existing jq duplicate-key interpretation; inspect all decoded strings, including shadowed pairs, for invalid surrogates. No new field schema. |

Use Python's strict UTF-8 decoder and configurable
[JSON decoder](https://github.com/python/cpython/blob/v3.9.22/Doc/library/json.rst).
Disable non-finite constants explicitly.
Numeric callbacks need only validate token grammar: avoid float overflow and Python's integer-digit
conversion limits because the validation result is discarded. Preserve object pairs for an iterative
Unicode-string check; do not rebuild records or canonicalize their values in Python. Downstream jq
continues to interpret the original, validated bytes. This is one syntax gate, not a second Bug model.

The shell front door checks Python presence and version using isolated execution, then runs the fixed
Python program as `python3 -I -S - "$FILE"` with a fixed here-document; only the argument supplies data.
There are no project-local module imports or runtime package installations.
It maps unexpected interpreter failures to unavailable. All owned callers first check that this
installed helper is readable; an absent helper is unavailable rather than a data error from `sh`.

| Step status | Meaning and diagnostic |
| --- | --- |
| 0 | Complete UTF-8/JSON validation succeeded; stdout empty. This does not assert snapshot/schema validity. |
| 2 | Invalid source type, UTF-8, Unicode escape or JSON syntax; fixed `validate-json: invalid-input`. |
| 3 | Read/diagnostic I/O failure; fixed `validate-json: io-error` when stderr is usable. |
| 4 | Missing/old Python, missing helper at the caller, parser resource limit or unexpected validation failure; fixed `validate-json: validation-unavailable`. |

The entrypoint never returns 1. Checked diagnostic writes and PIPE handling preserve that invariant.
No raw document, exception representation, bug value or traceback is emitted. Invalid data, I/O and
unavailable validation all stop the caller. Python stdout/stderr are suppressed by the front door and site startup is disabled;
its fixed status diagnostic is authoritative.

## Actual installed consumer bindings

Let `VALIDATOR="$SKILL_ROOT/scripts/validate-json.sh"`. Check readability before invoking it.
Each shell entrypoint resolves its own physical script directory. Normalize relative file spellings
lexically with a `./` prefix before both readers, quote paths and use `--` for jq file arguments.
In particular, the ordinary filename `-` becomes `./-`; it must never select jq's stdin. Do not resolve
ordinary symlinks away or turn missing/access checks into no-match. Validated files stay immutable
through their downstream reads. Process/descriptor streams are not stable file bindings.

Every critical stage preserves its status explicitly. Callable functions use
`sh "$VALIDATOR" "$file" || return $?` (or equivalent) and explicitly return on failed jq/I/O/hash
stages too. Standalone stages use explicit exit/mapping. `set -eu` can supplement these checks but
cannot replace them: an `if`/`||` invocation can disable errexit throughout a function.
There is no failure-losing pipeline between validation, semantic reading and fingerprint output.

| Consumer | Binding and subsequent work |
| --- | --- |
| Query capture recipe | `sh "$VALIDATOR" "$QUERY_JSON"`; then structured `jq -se` requires one envelope with object-valued `.data`, writes the private definition, and invokes fingerprinting. |
| `scope-fingerprint.sh` | Check a private owner-only stdin spool; validate it; run unchanged structured canonicalization into an owned canonical file. Preserve the old no-newline hash bytes (`jq -cSj` is equivalent for valid definitions). Select an available supported hasher, check its own status using file/stdin redirection before extracting the digest, and emit no fingerprint on absence/failure. Clean owned temporaries; no raw reader or hash-to-awk status loss. |
| Builder file recipe | Validate `$BUGS`; run existing structured `jq -e -f build-snapshot.jq` on that same capture. Keep nonempty snapshot-output check. No `.verified-bugs.json` rewrite. |
| `select-baseline.sh` | Validate CURRENT before selection and every discovered history file before compatibility/ranking. Map step 2/3/4 to selector 2/3/4, then run existing structured jq predicates. |
| Comparator file recipe | Validate actual current/prior files before binding them with `--slurpfile`. Deliberate first-run remains scalar `--argjson previous null`, with no prior file to validate. |
| `publish-run.sh` | Validate staging snapshot before its jq predicate and before rename/latest. Data rejection stays 2; validation-step I/O/unavailability propagates 3/4. Other existing native operational failures remain. |

The comparator filter and builder filter still accept structured jq values with their existing
bindings and native error conventions. They cannot inspect bytes already consumed by a jq parser.
Owned file callers therefore perform the syntax gate; arbitrary external file callers must adopt it.
The installed comparator instructions and repository fixture/installed runners are owned here.
#1047 owns demo recipe reconciliation; do not claim demo compatibility before its owner updates them.
Existing Python dependency-analysis programs retain their independent schemas and behavior.

Snapshot file consumers also apply the existing prohibited-key predicate to every original member
occurrence using structured jq streaming before semantic decoding or publication. Ordinary duplicate
members keep their jq last-value semantics. The selector uses an errno-preserving Python stat for
both input path roles before retaining the existing missing-entry and dangling-link policy.
Fingerprinting verifies owner/mode on the new temporary directory before stdin. On macOS its private
program removes ACLs from that owned directory and checks volume ownership through `getattrlist`;
unverifiable privacy is 3, unavailable Python is 4. No temporary parent or installer is changed.
Rendering applies escaping directly to fields in validated structured snapshots. Collection supplies
`--limit 100 --paginate`, reaching an empty page even when the saved limit is absent or zero.

The new prerequisite's absence is 4 at the shared step and its owned file callers. Selector 1 remains
reserved for genuine no-match. Existing downstream jq/native error conventions are retained; this
proposal does not normalize every utility's nonzero code. Every nonzero outside selector no-match stops.

## Retained reporting contracts

- Collect canonical fields with `--fields <set> --exclude-fields "" --paginate --json`; never mutate the
  saved query or duplicate Rust aliases. Constructor fields include id even for an empty result.
- Rows have exact declared keys, unique positive IDs, and rule-required evidence. Present JSON null is
  observed; missing keys are not. Historical empty v1 records retain their valid non-id projections.
- Keep v1 allowed keys, actual nullable metadata types, UTC calendar round trips, unique stored rules,
  sensitive-key exclusions and bug-key/id consistency. Constructor normalization and unique rule
  reordering remain; readers do not repair damaged records or migrate fingerprints.
- Required fields must be in current before either comparator branch. Compatible history matches
  format/server/scope/rules and covers required fields. Fully validated unsupported positive versions
  are skipped with `format_version`; unsupported current is invalid.
- Only jointly observed fields produce transitions/unchanged attention. Preserve real null transitions.
  Scalar null alone denotes deliberate first-run; empty/null/multiple snapshot files never do.
- Selector outcomes remain 0 path / 1 genuine absence / 2 invalid / 3 I/O / 4 unavailable. Include hidden
  runs, exclude CURRENT aliases, preserve deterministic timestamp/name ranking and readable symlinks.
  Inaccessible root links with either trailing-slash spelling and inaccessible final CURRENT links are 3.
  Any damaged/inaccessible history aborts, even with an older valid candidate. Summarize skipped mismatch
  dimensions on normal and error exits; unusable diagnostics cannot produce status 1.
- Preserve the publisher's validation-before-rename, atomic pointer behavior and post-rename orphan
  semantics. No new retention, rollback, locking, migration or installer transaction is introduced.

## Parser limits and compatibility

There is no new application file-size, numeric-size or nesting cap. Memory use is O(input size), like
existing whole-record handling. Memory/decoder recursion failures return 4; they never bless a prefix.
Use an iterative string walk rather than adding recursive validation. Stock Python 3.9.6 accepted
nesting 256/512 and hit its resource limit around 1000 in the probe; jq 1.7.1 accepted 256 and rejected
257. These are measured tool limits, not new promises for every interpreter. Existing jq consumer
limits remain after syntax validation; success of the syntax step does not override them.

No valid field values are converted by the barrier. Literal and escaped forms of the same Unicode
scalar sequence yield the same existing jq canonical fingerprint; there is no NFC/NFD normalization.
Valid files retain their original bytes, including an optional BOM.
Previously tolerated non-JSON numbers, malformed encoding or incomplete documents intentionally fail.
Unavailable Python becomes a visible new operational failure for weekly-only users.
`bzr skills install` extracts its embedded payload offline. Standalone offline installation of its retained six core skills needs a
local checkout/payload or local archive; its default remote bootstrap fetch requires network access.
Standalone selection does not include reporting applications.
Neither path provisions interpreters. Operator adoption is recorded above.

Lone high-surrogate escapes already failed on the measured jq arms; lone low-surrogate escapes were
accepted and replaced by U+FFFD. Rejecting both isolated halves is intentional tightening. Valid
literal U+FFFD and valid pairs remain accepted. A retained snapshot fingerprinted through the faulty
raw reader may become scope-incompatible; select another compatible run or establish a fresh baseline
under the existing rule. Do not rewrite history, accept a second hash form or infer original values.

## Failure and threat model

- Actors/deployments: local operators/CI in supported POSIX environments, including nonprivileged
  macOS/Linux users with installed helpers and Python 3.9+. Inputs can be stably damaged or inaccessible.
- Assets/invariants: truthful values and scope identity, complete input accounting, no damaged-history
  fallback, no new run/latest change on validation failure, installed sibling resolution and offline delivery.
- Accepted classes: concurrent mutation after validation and hostile local runtime replacement remain
  outside the immutable-input model; no lock, transaction or universal resource bound is added.
- Covered elsewhere: #1044 installer lifecycle, #1065 classification, #1047 demos; existing live API,
  output-escaping and publication tests retain their roles. Python imports use isolated stdlib execution.

## Fresh-install proof plan

Feasibility is distinct from implementation: stock Python primitives rejected terminal NUL, bad UTF-8,
leading-zero/non-finite numbers and unpaired escapes, while retaining BOM and valid Unicode. A copied
binary's installed structured builder preserved a literal character at byte offset 4093 exactly; the
unchanged pre-raw canonicalizer gave equal hashes for literal/escaped definitions. These probes preceded the implemented helper.

For implementation verification, copy the final binary outside checkout, install into a space-containing project and
run all owned file consumers from `/`, using no installed test fixtures. Exercise Python 3.9 minimum
and a later runtime, jq 1.6/Linux and jq 1.7/macOS. Cover terminal NUL with no following bytes, NUL plus
junk, malformed UTF-8, truncated sequences, leading-zero/non-finite numbers, concatenated/empty captures,
separate lone-high/lone-low escapes, a valid pair, valid U+FFFD, escaped NUL, literal/escaped Unicode across offsets 4093–4097, BOM,
valid large numeric tokens and existing jq/parser depth boundaries. Assert exact values, equal hashes,
unchanged source bytes and no usable output/baseline/publication for invalid cases.

Cover missing/old Python, missing/unreadable validator, resource failure, input I/O, closed diagnostics
and stdin-spool failure. Prove inherited macOS read/search grants are removed before stdin and
mock only the external volume API for error/ownership-disabled refusals. Preserve a disposable
caller-directory sentinel when fixture allocation fails. Prove distinct projected pages and the
empty terminator, shadowed prohibited members versus benign duplicates, future-version diagnostics
and both rendering commands' exact Unicode. Invoke the actual capture function under `if`/`||` and assert exact failure
status plus no fingerprint for malformed bytes that jq would normalize. Test a literal `-` capture
against distinguishable stdin, relative paths and readable regular-file links. Replace process-
substitution fixtures with private files. Test absent/failing hashers and require nonzero/no fingerprint. Repeat nonprivileged current/root symlink cases with trailing separators and
mixed histories; latest must remain unchanged. Retain every earlier regression and native-error case.
Bypass the syntax check to observe invalid UTF-8/number tests fail, then restore. Final implementation
requires skills/lint/full Rust and real-container gates plus bounded matching reviews on the exact head.
The adopted implementation requires the executable and installed proof above; the original design-only phase did not run expensive suites.
