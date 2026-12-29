# Run the payments checks

Use the disposable fixture at `251783b3ed2a90a2eeaa6be1b7f169bf2fa8154f`.
Run from that checkout in a dedicated uv environment. Use absolute paths for
`BZR`, `STATE` and `CHECK` (this repository's `tests/live/payments.py`).
Use the fixture's numeric loopback port for `PORT`.

Both calls use a temporary profile as Rosa Marin. They compare IDs in the
direct list and saved query in JSON and NDJSON, including closed bugs.

Follow the fixture's [demo runbook](https://github.com/randomparity/bzr-live/blob/251783b3ed2a90a2eeaa6be1b7f169bf2fa8154f/docs/demo-runbook.md) through strict acceptance of
`release-blocker-analysis-closed`. Keep the database and journal together,
writers stopped, and the same binary, state root, port and shell throughout.

```sh
before=$(uv run --locked --python 3.13 python "$CHECK" "$STATE" "$BZR" "$PORT") || exit 1
```

Expect 37 0 on stderr and the verified IDs in `before`. Resume the same replay through
`post-release-cleanup-closed` and pass strict acceptance there before continuing.

```sh
uv run --locked --python 3.13 python "$CHECK" "$STATE" "$BZR" "$PORT" --before "$before"
```

Expect 27 10 on stderr. An error invalidates the comparison. After a reset use a fresh
state root and repeat both checks. Follow the runbook's cleanup steps.
