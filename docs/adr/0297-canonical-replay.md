# 0297. Verify the release story on a single advancing journal

## Status

Accepted

## Context

#1518 needs evidence that the selected candidate handles the same bugs across
four boundaries. Two independent fixtures can assign the same numeric IDs.

## Decision

Extend the disposable runner from ADR 0293. Keep one binary, database and
journal. Require strict acceptance and fresh candidate reads at each stop.
Observe each signed tracker before allowing its resolution. Keep the earlier
payments IDs in memory. Publish only bounded stage diagnostics.

## Consequences

A failed run starts again from scratch. Pausing at grants costs six short
resumes but avoids depending on the order of tied history timestamps.

## Considered & rejected

- **Leave only smoke.** judgment: It gives no evidence about the release story.
- **Restore prebuilt checkpoints.** judgment: This would test reads on another
  run's mutations and require a separate lifecycle for private state.
- **Compare history rows alone.** verified: At bzr-live
  `251783b3ed2a90a2eeaa6be1b7f169bf2fa8154f`, `git show HEAD:src/bzr_live/verify/observed.py`
  lines 35–41 record unstable same-second ordering on bzr 0.11.0.
