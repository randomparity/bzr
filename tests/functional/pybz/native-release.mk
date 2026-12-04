# The outer comparison target supplies the same expanded command as its release recipe.
# A standalone runner receives ordinary Make syntax in CARGO.
CARGO ?= cargo
ifneq ($(origin BZR_COMPARE_CARGO_RECIPE),undefined)
override CARGO := $(value BZR_COMPARE_CARGO_RECIPE)
endif

# Keep the runner's pathname literal when GNU Make exports it to the recipe shell.
override export BZR_COMPARE_REFERENCE_DIR := $(value BZR_COMPARE_REFERENCE_DIR)
.PHONY: native native-reference
native: override target_arg :=
native-reference: override target_arg := --target-dir "$$BZR_COMPARE_REFERENCE_DIR"
native native-reference:
	@$(CARGO) build --locked --release --bin bzr --message-format=json-render-diagnostics $(target_arg)
