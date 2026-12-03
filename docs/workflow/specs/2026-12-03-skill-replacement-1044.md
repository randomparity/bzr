# One activation transaction for skill installers

Approved for #1044. The operator selected sequential installation and unconditional
refusal of regular-file targets, including when standalone force is requested. Windows
installations apply normal destination inheritance after confirmed activation.

## Existing contract

ADR 0018 governs payload selection. Piped POSIX and PowerShell scripts must run with
their native tools before bzr exists, including from a checkout or a selected archive
with the historical layout. The compiled command installs its embedded bytes offline.
Standalone list, uninstall, force, interactive selection and dry run stay in the scripts.
The target scope and managed sentinel written by each entry point remain compatible.

The existing POSIX and PowerShell install functions stage, detach, activate and restore.
Rust repeats this sequence in src/skills/installer.rs and revalidates the detached
target before activation. The scripts currently treat sentinel presence as ownership.
Rust parses and checks its fields. PowerShell lacks the destination lock used by POSIX
and Rust. These distinctions constrain which transaction guarantees can be shared.

## Proposed owner and distribution

Propose a standard-library Python generator under tools/, with an explicit entry for
its source and any other inputs in the skill CI workflow path filters. Python is a development-only tool. Encode
the finite operation graph once as named states, operations and explicit outcome edges.
Emit the graph as one function in each standalone script and one Rust function.
The standalone regions also carry a verbatim copy of the macOS ACL preflight used by
the compiled installer. Check all three distributed outputs into git.
Require the generator and every input to trigger skill CI. Use deterministic generation. Cargo packages, downloaded
scripts, old archives and end users consume the checked-in outputs directly.
Use byte-for-byte regeneration checks in the existing skill CI job. Generate into scratch
for checking and verify exactly one unambiguous replacement region per target.
Keep rendered path handling and error propagation in ordinary reviewed native functions.
Adapters report operation outcomes. They must never select rollback, retry, or policy
transitions. No executable snippets may come from skill contents or archive metadata.

## Commit boundary and recovery

The reservation and new stage remain owner-private. Detaching an original preserves its
permissions and bytes through rollback or retention, including those of nested files.
Existing readers can retain access to the original at its recovery path on Windows.
On Linux, the installer verifies that its empty reservation is a directory owned by the
effective user, with no group or other access, before writing payloads. If that check
fails, it attempts to remove the empty reservation and reports any cleanup error.
Select a destination that supports private, user-owned directories.
On macOS, staging requires an ownership-enabled volume and a destination whose
inheritable ACL grants access only to the installing user. If volume ownership cannot
be verified, select an ownership-enabled volume. If another principal has an inheritable
allow entry, use a private destination or adjust its inheritable grants before installing. The macOS
adapters run one read-only native ACL check through the system JavaScript for Automation
interpreter. Rust embeds the source; the development tool copies it into each raw
standalone script and checks those copies for drift. After confirmed activation on Windows,
apply the destination’s normal inherited access rules to the installed root and descendants.
An adjustment failure warns with the installed path and preserves its committed bytes.
Backup cleanup still runs. Never adjust access after an uncertain move.

One skill in one destination is a transaction. The commit point is successful movement
of the verified stage into the target name. Earlier successfully installed skills retain
their current outcome. The table defines every generated transaction transition.

| State / operation | Success | Failure |
| --- | --- | --- |
| Inspect destination without following links | Absent goes to activate. Existing candidate goes to detach | Fail and clean owned stage |
| Detach eligible target into previously unused aside | Recheck detached object | Fail and clean owned stage |
| Recheck detached object using caller's ownership and force policy | Activate | Restore aside |
| Activate staged directory at exact target name | Commit, apply destination inheritance, then discard aside if one exists | Restore aside if held, otherwise fail and clean owned stage |
| Apply destination inheritance after commit | Discard aside if present, otherwise finish installed | Warn with the installed path and still discard any aside. If disposal also fails, report both warnings |
| Restore aside at exact target name | Fail with original cause and clean owned stage | Fail and preserve aside and stage, naming both and reporting the restoration error |
| Discard owned aside after commit | Success | Installed with warning naming remaining aside |
| Clean owned stage on an uncommitted failure | Report initiating error | Report initiating error and cleanup error with remaining path |

Every move (detach, activate or restore) has a third result, indeterminate. This result
enters a terminal state immediately; perform no more recovery moves or recursive cleanup.
Report the initiating operation, all candidate locations and which objects are confirmed
present. A missing or uninspectable aside after a successful detach is indeterminate.
A confirmed ineligible detached object enters restoration. Failure edges in the table
apply only when it is known the operation did not move anything.

Inputs to the graph are the caller's verified stage, destination and ownership policy.
The caller guards destination ancestors and stages content on the destination filesystem.
A leaf symlink or Windows reparse point is refused unconditionally, including with force.
Distinguish genuine absence from a metadata error. Force may admit a foreign directory
only where the existing entry point supports it. Recheck the DETACHED entry with the
same policy, including link checks, before using or discarding it. A directory appearing
at a supposedly vacant target during activation or rollback must never become a parent
for a nested move. An ambiguous move result must preserve recoverable artifacts and
report their paths. POSIX mv, PowerShell Move-Item and Rust rename have different
existing-target behavior. Exercise native primitives and record their preconditions.
Initial inspection, detached recheck, and restoration must distinguish symlinks, including
dangling links, from missing paths. Neither a caller nor an EXIT trap may clean a retained
artifact. Reserve scratch names in a private workspace under the target filesystem;
reject existing foreign scratch entries without deletion. Each caller reserves this workspace
before copying any bytes. It passes stage and aside paths to the graph and honors the graph’s
retain decision through outer cleanup. Include the standalone staging prologues in the change. For a changed or occupied
destination, if it is unsafe to restore the original, preserve and report all locations.

## Implementation and validation decision

Adopt the Rust distinction between pre-commit failure and post-commit cleanup warnings
across the standalone install paths. A cleanup warning means successful installation and
exit zero unless a different skill fails. Pre-commit failures retain the caller's failure
aggregation and must not print an installation success for the failed skill.

The three entry points lack a shared writer exclusion protocol. POSIX checks a PID;
Rust locks the PID marker and validates stale PID contents through that handle. PowerShell
takes no equivalent lock. Windows checks every destination for persistent ACL support
before acquiring locks and checks again when creating private space. Windows checks the file
identity of the held marker before moving it into an exclusively reserved private directory.
It removes the empty canonical directory while still holding the marker lock, then closes
the handle and cleans the detached directory. A successor can claim the canonical name
independently of detached cleanup.
A portable pre-check followed by a rename cannot guarantee the destination stays vacant.
The supported shared contract assumes one writer at a time per destination. Check
occupancy immediately before each move, refuse a known occupancy, and test detected
changes. No additional coordinated-writer behavior is promised. Document the precondition
at the script entry points and CLI. Existing lock protocols retain their current behavior.

Reject non-directory targets unconditionally, including with standalone force. Check the
initial target and the detached aside. Refusal must preserve foreign bytes.
A guarantee against unrelated processes that arbitrarily mutate a destination would
need a separate filesystem design. Failure to meet the selected contract holds shipment.

A future implementation should land the graph, all outputs and native adapters together,
replacing the three inline activation flows in the same change. Extend the existing
installer compatibility tests with a producer/consumer matrix for POSIX, PowerShell and
Rust. Seed valid but stale content and check replacement of obsolete files, intact nested
payloads and readable sentinels in both directions. Exercise absent, foreign and linked
targets, force eligibility, and paths containing spaces. Retain historical archive and
no-binary bootstrap tests. Assert actual bytes and directory locations after failures.
Use injected filesystem operations in native test harnesses to trigger detach, recheck,
activation, restore, cleanup and post-commit discard failures. Keep test controls outside
published command flags and environment. Run actual stages and renames for success and
recovery cases on supported POSIX and Windows hosts. Exercise actual scripts and the
matching executable in a native windows-latest skill job, covering junction refusal
with force, a blocked restoration, retained bytes and exit status. Ubuntu pwsh alone
cannot prove Windows behavior. Check a generator-only change triggers the drift gate. Tamper with one generated outcome
edge and verify the drift gate fails; independently break a recovery transition and verify
its semantic test fails. Run skills-test and existing installer/functional guardrails.
Assert every indeterminate outcome invokes no further move or removal and reports
the observed objects faithfully. Check the generated Rust module against Cargo's
package file list and build the packaged source. Exercise both raw standalone
scripts from a directory without the generator using local fixture archives.
