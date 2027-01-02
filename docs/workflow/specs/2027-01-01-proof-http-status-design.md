# Server failures during credential proof

## Goal and scope

People and automation inspecting Bugzilla dependencies need to distinguish a service outage
from a rejected credential (#1535). [ADR 0311](../../adr/0311-current-proof-http-status.md)
extends the shared current-method proof. Sign-in detection and automatic retry stay separate.

## Global Constraints

Keep Rust 1.89.0, the current-thread runtime and the existing dependencies.
Use the existing error fields and exit codes on Linux, macOS and Windows.

## Design and success criteria

1. In `prove_valid_login_current_method`, use the same status predicate as sign-in detection.
   For 429 or 500–599 return `HttpStatus` with local text. Attach response metadata once
   using the existing helpers. Only 429 and 503 carry supported numeric retry seconds (C1).
2. Preserve refusal as `Auth`, including 401 and a false result. Keep today's proof triggers
   and one strict request using the selected method without retries or redirects (C2).
3. Preserve caller decisions (C1–C3). Adjacency stops with 5/http or 9/auth and empty stdout.
   Blockers keeps the HTTP status on undetermined denials. Query comparisons succeed with
   `outcome` set to `undetermined` and `error` set to `http` for these server failures.
4. Check wire responses through adjacency and comparison tests, retain existing blocker
   coverage and exercise a restricted bug with a local status proxy and an anonymous control.
   Document exits (C4). The dependency collector uses `bug view` and already treats
   `http` as fatal (`content/skills/bzr-dependency-analysis/scripts/collect.py`, C3).

## Failure model

1. Operators and scripts use REST or XML-RPC bug reads and REST proof on configured servers.
2. A failed proof cannot establish access or produce a successful adjacency result.
   Wrong classification can misdirect recovery. Keep server content out of status errors.
3. A server can report an outage even for a bad key. Its status gives insufficient evidence
   to diagnose the key. Access can change between the denial and proof (ADR 0024).
4. ADR 0222 governs delay parsing and replay safety. ADR 0275 and #1534 own detection.

## Threat model

1. Existing boundaries carry the selected credential to Bugzilla, accept the remote response
   and report diagnostics to CLI consumers. This change adds or widens no boundary.
2. Trust local configuration and the existing strict client. A server or intermediary controls
   status, headers and body.
3. Keep redirects disabled. Classify the status before body parsing. Emit the numeric status,
   supported delay and local message without reflecting a URL, body or raw header.
4. Server-side credential handling and proof of a truthful server remain outside this change.
   The configured server necessarily receives the selected credential.
