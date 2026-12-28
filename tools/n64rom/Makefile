# Provides shortcuts for building, testing, installing, and inspecting n64rom.
# Uses the exported N64 toolchain for commands that need the MIPS tools.

CARGO ?= cargo
PYTHON ?= python3
DEMO ?=
SPEC ?= SimpleN64Demo/spec
INCLUDE_DIR ?=
TOOLCHAIN_BIN ?= ../../n64chain/tools/bin

.DEFAULT_GOAL := help
.PHONY: help build test test-demos test-demos-linux install inspect-spec emit-linker-script emit-raw emit-startup
.PHONY: rustfmt rustfmt-check clippy

help:
	@printf '%s\n' \
	  'build               Build the Rust tool' \
	  'rustfmt             Format the Rust source' \
	  'rustfmt-check       Check Rust formatting without editing files' \
	  'clippy              Lint Rust code and tests, treating warnings as errors' \
	  'test                Run the tests (no SDK needed)' \
	  'test-demos          Try stock SDK demo builds and write a report (optional DEMO filter)' \
	  'test-demos-linux    Apply Linux build fixes to a temporary SDK copy before testing' \
	  'install             Install n64rom and boot data in TOOLCHAIN_BIN' \
	  'inspect-spec        Show the segments and waves in SPEC' \
	  'emit-linker-script  Print a GNU ld script for SPEC' \
	  'emit-raw            Print assembly that includes the RAW assets' \
	  'emit-startup        Print MIPS startup assembly' \
	  '' \
	  'SPEC defaults to SimpleN64Demo/spec.' \
	  'SPEC and optional INCLUDE_DIR are relative to the repository root.'

build:
	@$(CARGO) build

rustfmt:
	@$(CARGO) fmt

rustfmt-check:
	@$(CARGO) fmt -- --check

clippy:
	@$(CARGO) clippy --all-targets -- -D warnings

test:
	@$(CARGO) test

test-demos-linux: SDK_PATCH_ARG := --linux-sdk

test-demos test-demos-linux:
	@$(PYTHON) tests/build_demos.py --cargo "$(CARGO)" --toolchain "$(abspath $(TOOLCHAIN_BIN)/../..)" \
	  --match "$(DEMO)" $(SDK_PATCH_ARG)

inspect-spec emit-linker-script emit-raw:
	@cd ../.. && PATH="$(abspath $(TOOLCHAIN_BIN)):$$PATH" \
	  ROOT="$${ROOT:-$$PWD/n64chain/N64_SDK/ultra}" \
	  $(CARGO) run --quiet --manifest-path tools/n64rom/Cargo.toml -- \
	  $@ "$(SPEC)" $(if $(INCLUDE_DIR),-I "$(INCLUDE_DIR)")

emit-startup:
	@$(CARGO) run --quiet -- emit-startup

install:
	@CARGO="$(CARGO)" ./install.sh "$(TOOLCHAIN_BIN)"
