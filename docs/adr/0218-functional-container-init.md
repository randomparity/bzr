# 0218: Give functional containers a runtime init

## Status

Proposed; operator approved init-first measurement for #1387.

## Context

Apache2::SizeLimit 0.97 distinguishes workers using parent PID > 1. Functional
entrypoints exec Apache as PID 1, so its workers are misclassified and retain
large-request allocations. Concurrent large-attachment coverage exhausted an
8 GiB no-swap guest (#1387).

## Decision

Request `--init` when the existing lifecycle script creates containers. Keep
concurrency, pool sizes and SizeLimit thresholds unchanged during measurement.
Require the unchanged full matrix and OOM/recycling evidence before concluding
this fixes the issue; a residual failure returns to the operator for a decision.

## Consequences

The runtime provides PID 1 and signal forwarding/reaping. Apache workers have
a parent above PID 1 and can use the existing request-cleanup recycling path.
Previously created containers require reset to receive init. Podman requires
its runtime init binary; creation failure remains fatal. Shared images need no
modification; validation still builds current source under private tags.

## Considered & rejected

- **Do nothing.** verified: #1387 records guest OOM kills and interrupted large
  transfers at 011532581400ef645208299b19da71875fb68ae6.
- **Serialize versions or restrict workers now.** judgment: defer the runtime-cost
  and concurrency-policy changes until measuring the existing recycling policy.
- **Custom entrypoint supervisor.** judgment: duplicates the runtime's init behavior.
