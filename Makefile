CARGO ?= cargo
RUST_MIN_VERSION := 1.89.0

.PHONY: setup check-rust ensure-components ensure-coverage-prereqs ensure-checksum-prereq ensure-mutants-prereq install-hooks \
        check-commit build release test test-verbose test-fast test-one coverage fmt clippy lint check-build-script check-test-layout check-functional-test-ids \
        check-no-spawn check-release-security-notes check-release-workflow check-shell clean help man \
        ci-shell-tools skills-test \
        mutants mutants-fast mutants-list audit-mutant-skips \
        functional-build functional-start functional-test functional-stop functional-compare functional-compare-all \
        functional-test-bz50 functional-test-bz52 functional-test-bz53 functional-test-all functional-stop-all \
        functional-test-keyring functional-compare-rhbz

## Setup & Environment

setup: check-rust ensure-components ensure-coverage-prereqs ensure-checksum-prereq install-hooks build ## Set up the development environment
	@echo
	@echo "Setup complete. You're ready to develop bzr."

check-rust:
	@printf "Checking for Rust toolchain... "
	@command -v rustc >/dev/null 2>&1 || { echo "MISSING"; echo "  Install Rust: https://rustup.rs"; exit 1; }
	@command -v cargo >/dev/null 2>&1 || { echo "MISSING"; echo "  Install Rust: https://rustup.rs"; exit 1; }
	@RUST_VER=$$(rustc --version | sed 's/rustc \([^ ]*\).*/\1/'); \
	printf "%s " "$$RUST_VER"; \
	LOWEST=$$(printf '%s\n%s\n' "$(RUST_MIN_VERSION)" "$$RUST_VER" | sort -V | head -n1); \
	if [ "$$LOWEST" != "$(RUST_MIN_VERSION)" ]; then \
		echo "(need >= $(RUST_MIN_VERSION))"; \
		echo "  Upgrade with: rustup update stable && rustup default stable"; \
		exit 1; \
	fi
	@echo "ok"

ensure-components:
	@printf "Checking for rustfmt... "
	@rustup component list --installed 2>/dev/null | grep -q rustfmt || { \
		echo "installing"; \
		rustup component add rustfmt; \
	}
	@printf "Checking for rustfmt... ok\n"
	@printf "Checking for clippy... "
	@rustup component list --installed 2>/dev/null | grep -q clippy || { \
		echo "installing"; \
		rustup component add clippy; \
	}
	@printf "Checking for clippy... ok\n"

ensure-coverage-prereqs:
	@printf "Checking for cargo-llvm-cov... "
	@command -v cargo-llvm-cov >/dev/null 2>&1 || { \
		echo "installing"; \
		$(CARGO) install cargo-llvm-cov; \
	}
	@printf "Checking for cargo-llvm-cov... ok\n"
	@printf "Checking for llvm-tools-preview... "
	@rustup component list --installed 2>/dev/null | grep -q '^llvm-tools-' || { \
		echo "installing"; \
		rustup component add llvm-tools-preview; \
	}
	@printf "Checking for llvm-tools-preview... ok\n"

ensure-checksum-prereq:
	@bash -c 'source ./tests/functional/compare-sha256.sh; comparison_sha256_tool >/dev/null'

install-hooks: ## Install git pre-commit and pre-push hooks
	@echo "Installing git hooks..."
	@HOOKS_DIR=$$(git rev-parse --git-path hooks) && \
	mkdir -p "$$HOOKS_DIR" && \
	printf '#!/bin/sh\nset -eu\ncargo fmt -- --check || { echo "Run cargo fmt before committing."; exit 1; }\nmake clippy\nmake check-test-layout\nmake check-functional-test-ids\n' > "$$HOOKS_DIR/pre-commit" && \
	chmod +x "$$HOOKS_DIR/pre-commit" && \
	printf '#!/bin/sh\nset -eu\nmake test\n' > "$$HOOKS_DIR/pre-push" && \
	chmod +x "$$HOOKS_DIR/pre-push" && \
	echo "Installed pre-commit (fmt + clippy + test-layout + functional IDs) and pre-push (test) hooks."

## Development

build: ## Build in debug mode
	$(CARGO) build

release: ## Build in release mode
ifeq ($(origin native_reference_arg),override)
	@$(CARGO) clean --release --locked -p bzr $(native_reference_arg) && \
	  $(CARGO) build --release --locked --bin bzr --message-format=json-render-diagnostics \
	  $(native_reference_arg) > "$$BZR_NATIVE_REPORT/pending" && \
	  mv "$$BZR_NATIVE_REPORT/pending" "$$BZR_NATIVE_REPORT/success"
else
	$(CARGO) build --release
endif

# Agent ergonomics: `make test` runs quiet by default so agent loops keep
# their context small; VERBOSE=1 (or `make test-verbose`) restores the full
# cargo output for debugging.
test: ## Run tests (quiet by default; VERBOSE=1 or test-verbose for full output)
	$(CARGO) test --workspace $(if $(filter 1,$(VERBOSE)),,--quiet)

test-verbose: ## Run tests with full output (same as VERBOSE=1 make test)
	$(MAKE) --no-print-directory VERBOSE=1 test

test-fast: ## Run unit tests only (--lib; skips the integration suite)
	$(CARGO) test --lib $(if $(filter 1,$(VERBOSE)),,--quiet)

.PHONY: test-runtime test-runtime-test
test-runtime: ## Measure/replay offline Rust test runtimes (ARGS='collect ...' or 'compare ...')
	$(CARGO) run --locked --offline --quiet -p xtask -- test-runtime $(ARGS)

test-runtime-test: ## Run the offline runtime tool's focused tests
	$(CARGO) test --locked -p xtask test_runtime --quiet

test-one: ## Run tests matching a name substring: make test-one T=bug_list_returns_bugs
ifeq ($(T),)
	$(error T=<name-substring> is required, e.g. make test-one T=bug_list_returns_bugs)
endif
	$(CARGO) test $(T) $(if $(filter 1,$(VERBOSE)),,--quiet)

skills-test: ## Build bzr and run agent-skills checks (package, drift, installer, lint)
	$(CARGO) build --locked
	BZR_BIN="$$PWD/target/debug/bzr" sh agent-skills/tests/run.sh

coverage: ## Run tests with coverage via cargo-llvm-cov
	@command -v cargo-llvm-cov >/dev/null 2>&1 || { echo "cargo-llvm-cov not installed"; echo "  Run: cargo install cargo-llvm-cov"; exit 1; }
	@rustup component list --installed 2>/dev/null | grep -q '^llvm-tools-' || { echo "llvm-tools-preview not installed"; echo "  Run: rustup component add llvm-tools-preview"; exit 1; }
	cargo llvm-cov --locked --workspace --all-features --summary-only

fmt: ## Format source code
	$(CARGO) fmt

clippy: ## Run clippy lints
	$(CARGO) clippy --workspace --all-targets --features test-helpers -- -D warnings

check-commit: ## Check formatting, lint and tests before committing
	$(CARGO) fmt -- --check
	$(MAKE) clippy
	$(MAKE) test

lint: fmt clippy check-server-urls check-build-script check-test-layout check-functional-test-ids check-no-spawn check-release-security-notes check-release-workflow check-shell ## Run all linters

.PHONY: check-server-urls
check-server-urls: check-http-diagnostics ## Check reviewed Rust and embedded Python URL operations
	python3 -B tools/check-server-urls-tests.py
	python3 -B tools/check-server-urls.py
	cd content/skills/bzr-dependency-analysis/tests && \
	  python3 -B -m unittest test_collect.CollectorTestCase.test_shared_custom_search_urls
	$(CARGO) run --locked --quiet --manifest-path tools/http-diagnostics/Cargo.toml -- --server-urls

.PHONY: check-http-diagnostics
check-http-diagnostics: ## Check credential classification and HTTP diagnostics
	$(CARGO) fmt --manifest-path tools/http-diagnostics/Cargo.toml -- --check
	$(CARGO) clippy --locked --manifest-path tools/http-diagnostics/Cargo.toml --all-targets -- -D warnings
	$(CARGO) test --locked --manifest-path tools/http-diagnostics/Cargo.toml --quiet
	$(CARGO) run --locked --quiet --manifest-path tools/http-diagnostics/Cargo.toml

check-build-script: ## Run dependency-free build-script validation tests
	@mkdir -p target
	rustc --edition=2021 --test build.rs -o target/build-script-tests
	target/build-script-tests

check-test-layout: ## Verify all test code lives in sibling *_tests.rs files
	@command -v rg >/dev/null || { echo "ERROR: ripgrep (rg) is required for this guard"; exit 1; }
	@if rg -l '^mod tests \{' src/ 2>/dev/null; then \
	  echo "ERROR: inline 'mod tests { ... }' blocks found in src/."; \
	  echo "Move tests to a sibling <name>_tests.rs file linked via"; \
	  echo "  #[cfg(test)] #[path = \"<name>_tests.rs\"] mod tests;"; \
	  echo "See docs/superpowers/specs/2026-05-05-test-sibling-migration-design.md"; \
	  exit 1; \
	fi

check-functional-test-ids: ## Validate stable semantic references in functional tests
	@command -v rg >/dev/null || { echo "ERROR: ripgrep (rg) is required for this guard"; exit 1; }
	bash tools/check-functional-test-ids-tests.sh
	bash tools/check-functional-test-ids.sh .
	bash tools/check-functional-test-ids.sh . tests/functional/run-compare.sh tests/functional/compare

check-no-spawn: ## Guard the single-threaded-runtime assumption (CONC-3)
	@command -v rg >/dev/null || { echo "ERROR: ripgrep (rg) is required for this guard"; exit 1; }
	bash tools/check-no-spawn.sh .
	bash tools/check-no-spawn-tests.sh

check-release-security-notes: ## Validate release-note security assessments
	bash tools/check-release-security-notes-tests.sh

check-release-workflow: ## Verify release gates and workflow compiler policy
	bash tools/refresh-version-locks-tests.sh
	bash tools/check-release-workflow-gates-tests.sh
	bash tools/check-release-workflow-gates.sh .github/workflows
	bash tools/check-workflow-toolchains-tests.sh
	bash tools/check-workflow-toolchains.sh .github/workflows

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

# Ubuntu x86-64 lint jobs use these pins. Local checks use PATH.
ci-shell-tools:
	@set -eu; \
	: "$${GITHUB_PATH:?Requires GitHub Actions}"; \
	dir=$$(mktemp -d "$${RUNNER_TEMP:?}/shell-tools.XXXXXX"); \
	cd "$$dir"; \
	sc=v0.12.0; fmt=v3.14.1; \
	sc_sha=28827970d4166f58329182a0593f506ea54b40e34f18414ff43392baff9dc754; \
	fmt_sha=76e77641faa025814b77f153b29796b8e6fa2fca03e0c76a691608b86c7ea7bf; \
	sc_base=https://github.com/koalaman/shellcheck/releases/download; \
	fmt_base=https://github.com/mvdan/sh/releases/download; \
	curl -fsSL "$$sc_base/$$sc/shellcheck-$$sc.linux.x86_64.tar.xz" -o shellcheck.tar.xz; \
	curl -fsSL "$$fmt_base/$$fmt/shfmt_$${fmt}_linux_amd64" -o shfmt; \
	echo "$$sc_sha  shellcheck.tar.xz" | sha256sum -c -; \
	echo "$$fmt_sha  shfmt" | sha256sum -c -; \
	tar -xJf shellcheck.tar.xz --strip-components=1 "shellcheck-$$sc/shellcheck"; \
	chmod +x shfmt; \
	printf '%s\n' "$$dir" >> "$$GITHUB_PATH"

check-shell: ## Lint shell scripts and run script self-tests
	python3 -B tests/live/test_runner.py
	python3 -B tests/live/test_ci.py
	python3 -B tests/live/test_canonical.py
	python3 -B tests/live/test_focused.py
	python3 -B tests/live/test_collision.py
	python3 -B tests/live/test_receipts.py
	python3 -B tests/live/test_undo.py
	python3 -B tests/live/test_duplicates.py
	python3 -B tests/live/test_query_diff.py
	python3 -B tests/live/test_flag_queues.py
	python3 -B tests/live/test_blockers.py
	python3 -B tests/live/test_installed.py
	python3 -B tests/live/test_reporting.py
	no_proxy=127.0.0.1 python3 tests/functional/redhat-shape-proxy.py --self-test
	bash tools/ci-timing-history-tests.sh
	bash tools/compare-sha256-tests.sh
	bash tools/functional-build-tests.sh
	bash tools/functional-fixture-temp-tests.sh
	bash tools/functional-runtime-env-tests.sh
	bash tools/functional-phase-tests.sh
	bash tools/functional-reclaim-tests.sh
	bash tools/record-demo-tests.sh
	@command -v shellcheck >/dev/null || { echo "ERROR: shellcheck is required for this guard"; echo "  Install: brew install shellcheck  |  apt-get install shellcheck"; exit 1; }
	@command -v shfmt >/dev/null || { echo "ERROR: shfmt is required for this guard"; echo "  Install: brew install shfmt  |  https://github.com/mvdan/sh/releases"; exit 1; }
	shellcheck -s sh install.sh tests/installer/smoke.sh
	shellcheck -s bash tools/*.sh tests/functional/compare-sha256.sh tests/functional/compare-executable.sh tests/functional/test-ids.sh
	# container-env.sh must stay in the shellcheck list below: lib.sh and
	# setup-bugzilla.sh `source` it, and shellcheck only follows that
	# (SC1091, info-only) when the sourced file is a listed input.
	# record-demo.sh's sources are silenced by their own disable=SC1091
	# directives, so listing container-env.sh never changes its result.
	shellcheck -s bash tests/functional/test-ids.sh tests/functional/lib.sh tests/functional/compare-lib.sh tests/functional/run-tests.sh tests/functional/run-compare.sh tests/functional/run-rhbz-compare.sh tests/functional/compare-sha256.sh tests/functional/run-compare-all.sh tests/functional/run-all-versions.sh tests/functional/setup-bugzilla.sh tests/functional/container-env.sh tests/functional/keyring-test.sh tests/functional/phases/*.sh tests/functional/compare/*.sh tests/functional/compare/rhbz/*.sh tests/functional/pybz/*.sh tests/functional/versions/*/entrypoint.sh
	for script in tools/record-demo.sh tests/functional/lib.sh tests/functional/compare-lib.sh \
	  tests/functional/run-tests.sh tests/functional/run-compare.sh \
	  tests/functional/run-rhbz-compare.sh tests/functional/compare-sha256.sh \
	  tests/functional/run-compare-all.sh tests/functional/run-all-versions.sh \
	  tests/functional/setup-bugzilla.sh tests/functional/container-env.sh \
	  tests/functional/keyring-test.sh tests/functional/phases/*.sh \
	  tests/functional/compare/*.sh tests/functional/compare/rhbz/*.sh \
	  tests/functional/pybz/*.sh tests/functional/versions/*/entrypoint.sh; do \
	  bash -n "$$script" || exit $$?; \
	done
	shfmt -d -ln posix -i 2 install.sh tests/installer/smoke.sh
	bash -n tests/functional/test-ids.sh
	shfmt -d -ln bash -i 2 tools/*.sh tests/functional/test-ids.sh

clean: ## Remove build artifacts
	$(CARGO) clean
	rm -rf man

man: ## Generate manpages into man/man1/
	$(CARGO) run -p xtask --no-default-features --release --quiet -- man --out man/man1

## Mutation Testing
#
# MUTANTS_JOBS caps how many cargo build+test pipelines run in parallel.
# Each one can spawn many compile threads, so values >8 risk overwhelming the
# host (cargo-mutants warns above 8). Default 4 leaves headroom for other work
# on the same machine. Override with: MUTANTS_JOBS=N make mutants
MUTANTS_JOBS ?= 4

ensure-mutants-prereq:
	@command -v cargo-mutants >/dev/null 2>&1 || { echo "cargo-mutants not installed"; echo "  Run: cargo install cargo-mutants --locked"; exit 1; }

mutants: ensure-mutants-prereq ## Run cargo-mutants across the whole crate (slow; hours). MUTANTS_JOBS=N to override parallelism (default 4)
	cargo mutants --jobs $(MUTANTS_JOBS)

mutants-fast: ensure-mutants-prereq ## Run cargo-mutants only on lines changed vs. origin/main
	git diff origin/main...HEAD > /tmp/bzr-mutants.diff
	cargo mutants --in-diff /tmp/bzr-mutants.diff --jobs $(MUTANTS_JOBS)

mutants-list: ensure-mutants-prereq ## List all mutants without running tests
	cargo mutants --list

audit-mutant-skips: ## Print every `mutants::skip` site with surrounding context
	@if command -v rg >/dev/null 2>&1; then \
		rg --line-number --context 2 'mutants::skip' src/ || echo "No mutants::skip annotations found."; \
	else \
		grep -rn --include='*.rs' --context=2 'mutants::skip' src/ || echo "No mutants::skip annotations found."; \
	fi

## Functional Tests

.PHONY: live-test
live-test: ## Test this checkout against pinned bzr-live
	python3 -B tests/live/live_test.py

.PHONY: live-canonical
live-canonical: ## Run the complete pinned release replay
	python3 -B tests/live/live_test.py canonical

functional-build: ## Build the Bugzilla container image
	tests/functional/setup-bugzilla.sh build

functional-start: ## Start the Bugzilla container
	tests/functional/setup-bugzilla.sh start

# The runner reclaims its container on exit (ADR 0067). Export BZR_FUNC_KEEP=1 to
# keep it warm across runs; `functional-start` then reuses it as before.
functional-test: functional-start ## Run functional tests against real Bugzilla
	tests/functional/run-tests.sh

# The comparison tier is meant to compare against a server the run set up, and
# `functional-start` reuses a container an earlier `make functional-test` left
# running -- which, since ADR 0067, happens only when that run set BZR_FUNC_KEEP
# or the container was started by hand. The precise coupling is uncharacterised
# (see ADR 0058); `reset` removes the variable for the price of a rebuild.
ifneq (,$(filter functional-compare functional-compare-all,$(MAKECMDGOALS)))
# Keep raw values for a later Make running the release goal. Expanding CARGO here
# would resolve automatic variables in the comparison target instead.
ifeq ($(origin CARGO):$(flavor CARGO),command line:recursive)
# GNU Make 4.4 also exports to shell functions, including the name lookup below.
# The empty append keeps ordinary exports in release and other requested goals.
unexport CARGO
$(sort release $(filter-out functional-compare functional-compare-all, \
  $(MAKECMDGOALS))): export CARGO +=
endif
override native_controls := MAKEFLAGS MFLAGS GNUMAKEFLAGS MAKEOVERRIDES MAKEFILES MAKELEVEL \
                            MAKE_RESTARTS MAKEFILE_LIST MAKECMDGOALS
# Only ordinary names can be used to construct Make directives. Values remain
# opaque until the release goal expands them.
override native_names := $(shell printf '%s\n' '$(subst ','"'"',$(.VARIABLES))' | \
  LC_ALL=C tr ' ' '\n' | LC_ALL=C grep -E '^[A-Za-z_][A-Za-z0-9_.-]*$$')
override native_inputs := $(filter-out $(native_controls) BZR_NATIVE_%,$(native_names))
override native_cli := $(strip $(foreach n,$(native_inputs), \
  $(if $(filter command,$(origin $(n))),$(n))))
override BZR_NATIVE_RECURSIVE := $(strip $(foreach n,$(native_cli), \
  $(if $(filter recursive,$(flavor $(n))),$(n))))
override BZR_NATIVE_SIMPLE := $(filter-out $(BZR_NATIVE_RECURSIVE),$(native_cli))
override BZR_NATIVE_ENV := $(strip $(foreach n,$(native_inputs), \
  $(if $(and $(filter environment,$(origin $(n))),$(findstring $$,$(value $(n)))),$(n))))
export BZR_NATIVE_RECURSIVE BZR_NATIVE_SIMPLE BZR_NATIVE_ENV
define native_snapshot
override BZR_NATIVE_SLOT_$(1) := $$(value $(1))
export BZR_NATIVE_SLOT_$(1)
endef
$(foreach n,$(native_cli) $(BZR_NATIVE_ENV),$(eval $(call native_snapshot,$(n))))
endif
# An environment pathname is literal, as for a direct runner invocation.
ifneq (,$(filter environment%,$(origin BZR_COMPARE_BIN)))
override BZR_COMPARE_BIN := $(value BZR_COMPARE_BIN)
endif
functional-compare functional-compare-all functional-compare-rhbz: export \
  BZR_COMPARE_BIN := $(BZR_COMPARE_BIN)
functional-compare: $(if $(BZR_COMPARE_BIN),,release) ## Compare bzr and python-bugzilla (recreates the container and removes it afterwards)
	bash tests/functional/compare-executable.sh
	tests/functional/setup-bugzilla.sh reset
	tests/functional/run-compare.sh

functional-stop: ## Stop and remove the Bugzilla container
	tests/functional/setup-bugzilla.sh stop

# `make functional-test` is the unpinned form of this target: it runs whatever
# tests/functional/container-env.sh defaults BZ_VERSION to, which is bz50 today.
# The two agree only while that default is bz50; moving it makes them diverge
# silently, since both still succeed.
functional-test-bz50: ## Run functional tests against Bugzilla 5.0
	BZR_BZ_VERSION=bz50 tests/functional/setup-bugzilla.sh start
	BZR_BZ_VERSION=bz50 tests/functional/run-tests.sh

functional-test-bz52: ## Run functional tests against Bugzilla 5.2
	BZR_BZ_VERSION=bz52 tests/functional/setup-bugzilla.sh start
	BZR_BZ_VERSION=bz52 tests/functional/run-tests.sh

functional-test-bz53: ## Run functional tests against Bugzilla 5.3 (master)
	BZR_BZ_VERSION=bz53 tests/functional/setup-bugzilla.sh start
	BZR_BZ_VERSION=bz53 tests/functional/run-tests.sh

functional-test-all: ## Run functional tests against all Bugzilla versions
	tests/functional/run-all-versions.sh

functional-compare-all: $(if $(BZR_COMPARE_BIN),,release) ## Compare bzr and python-bugzilla on all versions
	bash tests/functional/pybz/container-tests.sh
	python3 tests/functional/pybz/test_comparison_artifacts.py
	tests/functional/run-compare-all.sh

functional-compare-rhbz: $(if $(BZR_COMPARE_BIN),,release) ## Run the isolated RHBZ core comparison
	@status=0; \
	BZR_BZ_VERSION=rhbz tests/functional/setup-bugzilla.sh reset || status=1; \
	if [ $$status -eq 0 ]; then \
	  BZR_BZ_VERSION=rhbz tests/functional/run-rhbz-compare.sh || status=1; \
	fi; \
	BZR_BZ_VERSION=rhbz tests/functional/setup-bugzilla.sh stop || status=1; \
	exit $$status

# `stop` now fails when a container survives removal (ADR 0067), so run the three
# as one shell: every version is still attempted, and the target fails if any did
# not come down.
functional-stop-all: ## Stop all Bugzilla test containers
	@status=0; for v in bz50 bz52 bz53; do \
	  BZR_BZ_VERSION=$$v tests/functional/setup-bugzilla.sh stop || status=1; \
	done; exit $$status

functional-test-keyring: ## Run keyring functional test against real OS keychain
	tests/functional/keyring-test.sh

## Help

help: ## Show this help
	@grep -E '^[a-zA-Z_-]+:.*##' $(MAKEFILE_LIST) | sort | awk 'BEGIN {FS = ":.*## "}; {printf "  \033[36m%-15s\033[0m %s\n", $$1, $$2}'
