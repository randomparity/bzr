# 0175: Bound the functional-run exemption

## Status
Accepted by operator decision on 2026-12-16 for issue #1193.

## Context
The existing rule requires containers for Markdown, ignore-list and comment-only edits.
The operator approved an exemption while preserving binary and harness coverage.

## Decision
AGENTS.md remains the single guidance owner through the CLAUDE.md symlink.
A change confined to Markdown, .gitignore, comments or rustdoc may omit functional runs
only when both the compiled binary and functional harness are unchanged. Embedded skills
payload and harness changes remain covered regardless of file extension.

## Consequences
Contributors must inspect the effect of their diff rather than its extensions alone.
Runtime observations remain host-specific evidence, not fixed verification budgets.
This policy-changing PR itself follows the preceding functional-run requirement.

## Considered & rejected
- Blanket functional runs: judgment: unnecessary container cost for inert edits.
- Exempt every documentation file: judgment: too broad when Markdown ships in embedded skills
  or changes harness behavior.
- Separate guidance copies: judgment: duplicates policy ownership without serving the request.
