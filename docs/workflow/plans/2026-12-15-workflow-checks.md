# Workflow checks (#1253)

Goal: detect broken release ordering and workflow findings on PRs to main.
Architecture: keep commands in Makefile. CI owns scheduling and checkout.
Stack: GNU Make, POSIX sh, GitHub Actions, actionlint, zizmor.
Expected implementation size: 70–95 changed lines (M) — 24 pin lines plus jobs, recipes and docs

## Global Constraints

Keep Rust 1.89.0, components and targets, read-only checkout without
persisted credentials and the existing release guard. Use actionlint 1.7.12
and zizmor 1.33.1 in Ubuntu x86-64 CI. Use PATH locally.

## File map

Extend Makefile for installation and checks, .github/workflows/ci.yml for
scheduling and pins, .github/workflows/site.yml for portable recursive copy
and CONTRIBUTING.md for local setup. Existing callers stay in place.

## Task 1. Install and gate workflow checks

**Interfaces**. Consume `make ci-shell-tools`, `make check-release-workflow`,
RUNNER_TEMP and GITHUB_PATH. Provide the three new phony targets below.

### Verification

- Mode: focused-test. Check CI wiring with
  `rg -n 'make (check-release-workflow|ci-shell-tools ci-workflow-tools|check-actionlint|check-zizmor)' .github/workflows/ci.yml`.
  Initially absent. Require four commands, installer before lint and no path conditions.
- Mode: focused-test. With an empty temporary directory and path file, run
  `make ci-workflow-tools` with RUNNER_TEMP and GITHUB_PATH pointing to them.
  Initially missing. Expect one PATH entry and verified Linux binaries. Change each
  digest in a scratch Makefile and repeat. Expect failure without PATH output.
- Mode: focused-test. Run `make check-actionlint` and `make check-zizmor`.
  Both initially lack rules. Bare `actionlint` flags SC2336 at site.yml:49.
  Both targets must pass after the changes. In scratch workflows check an unknown job
  key and a checkout persisting credentials respectively. Expect nonzero statuses.
- Mode: focused-test. Run authenticated `zizmor .github/workflows/ci.yml` locally.
  Expect 12 version mismatches before and none after. Verify the v1 commit with
  `gh api repos/dtolnay/rust-toolchain/commits/v1 --jq .sha`.
- Mode: task-test-not-applicable. Contributor prose has no executable consumer.
  Compare commands and versions with the actual recipes.

### Steps

1. Run the initial checks. Add the following after check-release-workflow in Makefile.

```make
.PHONY: ci-workflow-tools check-actionlint check-zizmor
ci-workflow-tools:
	@set -eu; \
	: "$${GITHUB_PATH:?Requires GitHub Actions}"; \
	dir=$$(mktemp -d "$${RUNNER_TEMP:?}/workflow-tools.XXXXXX"); \
	cd "$$dir"; \
	actionlint_url=https://github.com/rhysd/actionlint/releases/download/v1.7.12; \
	zizmor_url=https://github.com/zizmorcore/zizmor/releases/download/v1.33.1; \
	curl -fsSL "$$actionlint_url/actionlint_1.7.12_linux_amd64.tar.gz" -o actionlint.tgz; \
	curl -fsSL "$$zizmor_url/zizmor-x86_64-unknown-linux-gnu.tar.gz" -o zizmor.tgz; \
	actionlint_sha=8aca8db96f1b94770f1b0d72b6dddcb1ebb8123cb3712530b08cc387b349a3d8; \
	zizmor_sha=3e6a301c7a820a2501915f5a9de8c0486da82bdec7965f068477538a98743d43; \
	echo "$$actionlint_sha  actionlint.tgz" | sha256sum -c -; \
	echo "$$zizmor_sha  zizmor.tgz" | sha256sum -c -; \
	tar -xzf actionlint.tgz actionlint; \
	tar -xzf zizmor.tgz zizmor; \
	printf '%s\n' "$$dir" >> "$$GITHUB_PATH"

check-actionlint: ## Lint GitHub Actions workflows
	actionlint

check-zizmor: ## Check GitHub Actions workflows offline
	zizmor --offline --min-severity low --strict-collection .github/workflows
```

2. Replace `cp -r docs/assets _site/docs/assets` in site.yml with
   `cp -R docs/assets _site/docs/assets`. In ci.yml replace each Rust action line with
   `- uses: dtolnay/rust-toolchain@d915a31d3cb64096b97269d1c7dd6373c82e7d31  # v1`.
   Append this after the functional ID step of Test Layout, before its Rust action.

```yaml
      - run: make check-release-workflow
```

3. Add this peer job before Clippy.

```yaml
  workflow-lint:
    name: Lint workflows
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1  # v7.0.1
        with:
          persist-credentials: false
      - run: make ci-shell-tools ci-workflow-tools
      - run: make check-actionlint
      - run: make check-zizmor
```

4. Document local versions, commands and offline threshold under Development setup.
   Repeat the checks and run `make check-release-workflow`, `make lint`, `make test`
   and `make functional-test`. Require successful exits and green PR CI. Dispose of
   scratch inputs. Revert the implementation commit to undo this change.
