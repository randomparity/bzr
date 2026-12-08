# Demo recordings

Three scripts under `tools/` regenerate the terminal demonstrations published in
`docs/assets/`. They are maintainer tooling and are not shipped in the `bzr` binary.

## Governing decisions

- **Keep all three scripts.** The #1047 inventory found an active caller for every script
  and mode, and no obsolete script. The operator kept the live two-run weekly demo, which
  records a baseline, updates a seeded bug, and records the comparison.
- **The weekly demo follows the installed helper contract.**
  [ADR 0145](../adr/0145-embedded-reporting-runtime.md) owns the installed
  `bzr-weekly-status` helpers and leaves the external demo recipes to #1047.
  `tools/run-weekly-status-demo.sh` therefore runs the installed recipe:
  - every helper runs through `sh`;
  - every captured JSON file passes `validate-json.sh` before it is read;
  - the fingerprint comes from the extracted query definition;
  - collection uses `--limit 100 --paginate`;
  - selector failures stop the run.
- **A failed run keeps the published artifact.** Each mode records into a temporary location.
  It replaces a file under `docs/assets/` only after recording, the privacy check, and rendering
  have all succeeded.

## Scripts and callers

| Script and mode | Output | Documented callers | Automated callers |
| --- | --- | --- | --- |
| `tools/record-demo.sh` (default) | `bzr-demo.gif` | `README.md` hero image | `make check-shell` (`tools/record-demo-tests.sh`) |
| `tools/record-demo.sh --weekly-status` | `bzr-weekly-status-demo.gif` | `README.md` weekly-status section; `bzr-weekly-status` skill | `make check-shell` (`tools/record-demo-tests.sh`) |
| `tools/record-demo.sh dependency-analysis` | `bzr-dependency-analysis-demo.cast`, `.gif` | `docs/bzr-dependency-analysis.md` | `make check-shell` (`tools/record-demo-tests.sh`); `content/skills/bzr-dependency-analysis/tests/skill-contract.sh` (`make skills-test`) |
| `tools/record-demo.sh release-readiness` | `bzr-release-readiness-demo.cast` | `docs/bzr-release-readiness.md` | `agent-skills/tests/release-readiness-recorder-test.sh` (`make skills-test`) |
| `tools/record-demo.sh project-manager-reporting` | `bzr-project-manager-reporting-demo.cast` | `docs/bzr-project-manager-reporting.md`; `bzr-project-manager-reporting` skill | none |
| `tools/run-weekly-status-demo.sh` | snapshot runs in the demo's temporary project | none | `tools/record-demo.sh --weekly-status`; `tools/record-demo-tests.sh` |
| `tools/run-release-readiness-demo.sh` | release-readiness Markdown report | none | `tools/record-demo.sh release-readiness`; `tests/functional/phases/18e-release-readiness.sh`; `agent-skills/tests/release-readiness-recorder-test.sh` |

`make check-shell` also lints all three scripts.

## Regenerating

The default and `--weekly-status` modes seed a product, so they need a fresh functional
container. Run `make functional-stop && make functional-start` first. The fixture modes read data
left by a kept functional run. Run `BZR_FUNC_KEEP=1 make functional-test` first. Every mode needs
`asciinema` 3 or later, `jq`, `curl`, and a release build of `bzr` (`cargo build --release`, or
set `BZR_BIN`). The GIF modes also need `agg`, and `dependency-analysis` needs `python3`. The
weekly demo needs the installed skill's prerequisites from its `SKILL.md`, including Python 3.9
or later.
