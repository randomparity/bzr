# 0161. Check workflows on pull requests without credentials

## Status
Accepted (2026-12-15).

## Context
PR CI omits the release gate in ADR 0140 and both workflow linters (#1253).
Developers and fork PRs need the same checks without API credentials.

## Decision
Run the release guard and both linters on PRs to main, independent of changed paths.
Use SHA-256 verified release archives for CI. Run zizmor offline at low severity
and above. Check online provenance separately when updating action references.

## Consequences
CI depends on release downloads. The gate omits informational guidance, including
trusted publishing for crates.io, and cannot detect moving upstream tags.

## Considered & rejected
- **Keep manual checks.** judgment: contributors can miss the release guard.
- **Require online lint.** verified: `zizmor --help` (1.33.1, macOS arm64) lists
  online rules and a GitHub API token option. Judgment: depending on API access
  would make the local check harder to reproduce.
- **Use installer actions.** judgment: direct checksums fit the existing shell tool recipe.
