# The Python runner supplies literal paths, including any Make or shell metacharacters.
override BZR_NATIVE_TARGET := $(value BZR_NATIVE_TARGET)
override BZR_NATIVE_REPORT := $(value BZR_NATIVE_REPORT)
export BZR_NATIVE_TARGET BZR_NATIVE_REPORT
override native_reference_arg := $(if $(value BZR_NATIVE_TARGET),--target-dir "$$BZR_NATIVE_TARGET")
include Makefile
