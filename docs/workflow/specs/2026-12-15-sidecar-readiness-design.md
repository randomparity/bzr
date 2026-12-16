# Sidecar proxy readiness

## Problem

In #1289 a listener can answer while the newly launched proxy has yet to bind.
The comparison phase immediately uses the returned endpoint.

## Global Constraints

Keep Bash 3.2 support, Docker and Podman, and ADR 0050's private mount and sidecar probes.

## Success

Keep the decision in `pybz_proxy_start` for both Red Hat and TLS. Each start replaces
its log before launching the child. Both Python programs flush `BZR_PROXY_READY <port>`
after binding. Read the first complete line from that fresh log before connecting.
Match the whole line against the requested decimal port. This reuses the existing
signal and avoids another file or a second protocol. Host helpers manage different
processes and would check the wrong network namespace.

Return the existing log path only after the sidecar socket probe and PID check also
succeed. Preserve the 30 attempts, one-second connection timeout, retry delay and
existing stop path on exhaustion or failed PID check. Exercise the race using the
fake runtime and run the comparison phase against a live server.

## Failure model

- Actors and deployments — developers and CI running sequential launches in a
  checkout-scoped comparison sidecar on Docker or Podman.
- Invariants and assets at stake — an unrelated listener, stale log, partial line
  or wrong port cannot establish readiness for the launched child.
- Accepted failure classes — a child can exit after confirmation. The next client
  call reports that failure. Unexpected startup output before the marker can cause
  bounded failure because the staged programs emit readiness first on normal startup.
- Covered elsewhere — ADR 0050 assigns final process cleanup to sidecar removal.
