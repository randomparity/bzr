# Verify triage visibility and attachment requests

Use the [live smoke prerequisites](../functional/README.md#live-smoke-with-bzr-live).
From the bzr checkout, build a trusted candidate and pass its path explicitly.
The example uses Cargo’s default native layout. With a custom target directory
or target triple, substitute the executable your build produced in both checks.

```sh
cargo build --locked
python3 -B tests/live/triage.py target/debug/bzr
python3 -B tests/live/test_triage.py target/debug/bzr
```

The first check requires the checkout revision in the binary version and
prints the executable digest. It runs the triage case at
bzr-live revision `251783b3ed2a90a2eeaa6be1b7f169bf2fa8154f`.
At `restrict-blocker`, both authenticated readers see the public root.
The member reads its open blocker. The nonmember gets denial 102, requests
`feedback?` on the notes attachment and names the member as requestee.
The member checks the attachment, parent bug, pending request and both logins.
Expect `triage passed`.

The second command runs two fresh controls. Its `delegated_sha256` identifies
your binary. The per-run digests identify the temporary wrappers.
Expect `detected bad bug adjacency`
and `detected bad attachment update`. They simulate visible blocker data for
the nonmember and an acknowledged write that saves nothing. Review the
assertion locations and digest when updating the fixture pin in `live_test.py`.
Omit the binary argument from the second command to run the offline tests.

Each run uses temporary profiles and discards its own database. A failed
assertion reports the pinned fixture source line when available. Keep only
the reported revisions, digests, boundary, stage and timings. If cleanup
fails, inspect the reported project with `docker compose ls --all` before
removing leftovers. Keep raw output, keys and journals private.
