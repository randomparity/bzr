# The Python runner supplies literal paths, including any Make or shell metacharacters.
override BZR_NATIVE_TARGET := $(value BZR_NATIVE_TARGET)
override BZR_NATIVE_REPORT := $(value BZR_NATIVE_REPORT)
override BZR_NATIVE_MANIFEST := $(value BZR_NATIVE_MANIFEST)
export BZR_NATIVE_TARGET BZR_NATIVE_REPORT BZR_NATIVE_MANIFEST
override native_reference_arg := \
  --target-dir "$$BZR_NATIVE_TARGET" --manifest-path "$$BZR_NATIVE_MANIFEST"
include Makefile
