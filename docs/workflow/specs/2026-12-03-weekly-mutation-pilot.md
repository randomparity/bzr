# Weekly retry-classifier mutation pilot

Issue #1061 adopts a weekly check of the four `should_retry_transport` mutations
exercised in PR #1118. Maintainers can also dispatch it manually. The archived
full-sweep scores and existing Make targets serve maintainers investigating test gaps.
Document the commissioned #417 sweep (about 18 hours at eight jobs on an 18-core
host) and #1118's focused run (61 seconds on macOS arm64) as separate measurements.

A standard Linux runner checks out the selected revision with read-only permissions
and discarded credentials, using a full commit SHA for the checkout action. The job has 30 minutes for installation, build, baseline,
four mutations and reporting. Use the project Rust pin and checksum-verified
cargo-mutants 27.1.0 binary with the upstream Linux asset digest pinned in the workflow. Build the library tests with the locked dependencies
and the mutation configuration's feature set, including the native keyring prerequisites.

Select by file and function, independently of Git history. Use the two
`retry_transport` tests and run an unmodified baseline. Success requires that
the baseline pass and that tests catch each constant-return replacement (true,
false) and each swapped Boolean operator once. A missing, extra, unviable,
surviving or timed-out mutant fails the job. Publish the observed outcomes in
the Actions summary, preserving tool errors in the log. A job timeout is visible
in Actions even if it interrupts reporting.

Before activation, rehearse the scheduled command and read the actual job summary.
Verify one successful unmodified baseline and four named, caught mutations, then
record the command, host, elapsed time and outcomes in the PR.
Check rejection of incomplete or unexpected results and lint the workflow. Run
repository guardrails and the default real-container functional tier, obtain an
independent branch review, and hand off a green, mergeable PR.
The workflow accepts no external inputs or secrets. It does not publish releases,
modify source or run on pull requests.
