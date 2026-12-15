# Protect the Homebrew tap during stable release retries

## Scope and success

For #1254, extend the release workflow at each existing tap read. Follow
[ADR 0162](../../adr/0162-tap-version-guard.md). The formula format stays
with the existing template. No caller migration is needed.

Use one shared step after checkout or Homebrew setup. Compare the single
formula version to the release numerically. A newer tap results in a logged
successful skip. On equal versions preserve the existing retry path.
An older tap allows the bump but cannot supply bottles for the tag.
Run bottle work on the checked local tap with automatic updates disabled.
Require explicit permission from this step for render, push, bottle build,
artifact upload, artifact download and merge. Recheck on a bottle-only retry.

Exercise the decision and its wiring locally through the release gate tests.
Explain failed-job recovery for skipped crates and the limit for pre-guard tags.

## Global Constraints

Keep ADR 0140 job conditions, permissions and action pins. Support stable
vX.Y.Z tags, Linux and macOS 15 runners and local Bash 3.2. Use local
fixtures only. Release maintainers own live publication.

## Failure model

- Actors and deployments
  - Maintainers retry stable tags on GitHub-hosted runners.
- Invariants and assets at stake
  - Preserve newer formulas and keep bottle metadata tied to its release.
  - Maintain independent verified crates.io publication.
- Accepted failure classes
  - A competing push can fail a job. Retry reads the new tap.
  - An in-flight matching bottle build may finish for its own tag after
    the tap advances. The merger checks again.
- Covered elsewhere
  - ADR 0140 covers prereleases and upstream verification.
  - Maintainers provision the initial formula per homebrew/README.md.

## Threat model

- Added boundary. Read tap version text as data. No widened permissions.
- Actors. Trust release and tap maintainers and the existing runners.
  An incorrect or unexpected formula may come from the external tap.
- Controls. Require a single canonical version and stable tag, reject
  missing or malformed input before writes, and report only validated
  versions or a fixed diagnostic. Keep publisher credentials in existing steps.
- Outside scope. Compromised publisher accounts and arbitrary formula Ruby
  remain under the existing tap and repository trust policy.
