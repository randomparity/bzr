# 0116: Request metadata for attachment lists

## Status

Accepted (2026-12-03).

## Context

Bugzilla can return every attachment body in a single list response. XML-RPC
requested those bodies even when callers only needed filenames or flags.
ADR 0059 documents why authenticated Hybrid reads start with XML-RPC.

## Decision

Use one metadata projection for XML-RPC lists, including bulk download
enumeration. Keep the existing dispatch order. Only the subsequent download
by attachment ID needs the body.

## Consequences

List results omit binary content across protocols. Callers needing file bytes
use the download command. Metadata alone is still subject to response limits.

## Considered & rejected

- Discard data only in the output writer. This still transfers and parses the
  payload and can exceed the response limit before output begins.
- Prefer REST in Hybrid mode. That changes private attachment visibility on
  Bugzilla versions that ignore the configured REST credential.
