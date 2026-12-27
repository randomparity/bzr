# Open blockers of one bug

[ADR 0283](../../adr/0283-bug-blockers.md) records the visibility policy for #1507.
Use a separate read so existing links, adjacency and multi-bug analysis keep their contracts.

## Global Constraints

Rust 1.89.0, current-thread Tokio, existing dependencies and release targets.
Support stock Bugzilla 5.0+ via strict REST (including Hybrid) and XML-RPC reads.
Use Writers, escape terminal text and publish additive JSON under ADR 0007.

## Success

- #1507 option A. `bug blockers ID` accepts a positive numeric ID representable as
  signed 64-bit, `--depth` 1–10 (default 5 hops) and `--max-bugs` 1–100 (default 100).
  Read root first even if resolved. Count distinct attempted IDs including root and faults.
- Follow sorted depends_on breadth first. Expand only explicitly open prerequisites.
  Keep one shortest path per open blocker, ties by lexicographic numeric path. Omit
  resolved prerequisites. Missing or null resolution on a prerequisite is undetermined.
- Report `root`, `complete`, `blockers` and `issues`. A blocker has id, path including
  both ends, nullable summary and status, and `has_open_blockers`. True means a known
  direct open child, false requires proven absence, null means unknown. Evaluate after
  collection to reuse shared children. Keep the root out of blockers.
- Issues carry kind, path and diagnostic detail. Show a cycle witness on a back edge
  in the observed graph, including self-loops. A shared descendant alone is no cycle.
  Report depth_limit or bug_limit per cut parent with a first omitted target, depth
  checked first. Known targets require no new visit. Exact fits cause no limit.
- #1500 R1–R5. Strict 101 yields not_found. Apply ADR 0283 to 102 including at root.
  A missing resolution or failed proof gives undetermined, with a safe diagnostic.
  Other read or protocol errors abort before output. Issues make complete false.
  Partial reports exit zero. Only complete empty results indicate no open blockers.
  Show the same evidence in table, JSON and single bare NDJSON. Publish bug-blockers.
- R6. Verify bounds, witnesses, leaves, faults and rendering with controlled graphs.
  Cover access with and without credentials against a real server. Update the CLI
  reference and route single-bug questions in bundled skills.

## Failure model

- Actors and deployments
  - Operators and automation reading public or configured Bugzilla servers.
- Invariants and assets at stake
  - Truthful partial results, credential privacy, safe display and bounded reads.
- Accepted failure classes
  - Concurrent edits can mix observation times. Each ID has a single observation.
  - An omitted relationship within a well-formed list is unobservable to this client.
- Covered elsewhere
  - ADR 0024 owns correlation and complete arrays. The client owns body limits and TLS.

## Threat model

- Added boundaries. Validate operator IDs and bounds before connecting. Treat returned
  IDs as numeric requests only, reject values outside transport range before lookup.
- Widened use. Bugzilla controls relationships, summaries, status and denials. Reuse
  strict parsing and current credentials. Bound admitted state, discard surplus edges
  after noting limits, and format server text with existing output helpers.
- Trust. The selected server controls disclosure. Expose only its returned evidence
  and proof failure categories. Keep credentials and raw proof responses out of reports.
- Outside scope. Server honesty and access policy belong to the deployment. Transport
  and configuration remain with the existing client.
