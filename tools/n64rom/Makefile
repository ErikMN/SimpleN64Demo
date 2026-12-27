CARGO ?= cargo
SPEC ?= SimpleN64Demo/spec
INCLUDE_DIR ?=
TOOLCHAIN_BIN ?= ../../n64chain/tools/bin

.DEFAULT_GOAL := help
.PHONY: help build test install inspect-spec emit-linker-script emit-startup

help:
	@printf '%s\n' \
	  'build               Build the Rust tool' \
	  'test                Run the tests (no SDK needed)' \
	  'install             Install n64rom and boot data in TOOLCHAIN_BIN' \
	  'inspect-spec        Show the segments and waves in SPEC' \
	  'emit-linker-script  Print a GNU ld script for SPEC' \
	  'emit-startup        Print MIPS startup assembly' \
	  '' \
	  'SPEC defaults to SimpleN64Demo/spec.' \
	  'SPEC and optional INCLUDE_DIR are relative to the repository root.'

build:
	@$(CARGO) build

test:
	@$(CARGO) test

inspect-spec emit-linker-script:
	@cd ../.. && PATH="$(abspath $(TOOLCHAIN_BIN)):$$PATH" \
	  ROOT="$${ROOT:-$$PWD/n64chain/N64_SDK/ultra}" \
	  $(CARGO) run --quiet --manifest-path tools/n64rom/Cargo.toml -- \
	  $@ "$(SPEC)" $(if $(INCLUDE_DIR),-I "$(INCLUDE_DIR)")

emit-startup:
	@$(CARGO) run --quiet -- emit-startup

install:
	@CARGO="$(CARGO)" ./install.sh "$(TOOLCHAIN_BIN)"
