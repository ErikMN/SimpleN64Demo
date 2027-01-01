CONTAINER_RUNTIME ?= docker
CONTAINER_IMAGE := n64_tool_chain_img
CONTAINER_FILE := oci/Dockerfile
OS := $(shell uname)
APT := $(shell command -v apt 2> /dev/null)
DNF := $(shell command -v dnf 2> /dev/null)

SHELL := $(shell which sh)
CONTAINER_TTY_ARG := $(shell if test -t 0; then printf '%s' -t; fi)

ifeq ($(notdir $(CONTAINER_RUNTIME)),podman)
# Preserve host file ownership when rootless Podman writes to the checkout.
CONTAINER_BUILD := $(CONTAINER_RUNTIME) build
CONTAINER_USER_ARGS := --userns=keep-id
# Use a shared SELinux label on the checkout so repeat runs can mount it.
CONTAINER_VOLUME_LABEL := :z
else
CONTAINER_BUILD := $(CONTAINER_RUNTIME) buildx build --load
endif

# Build directly into the mounted checkout so artifacts stay on the host.
CONTAINER_CMD := $(CONTAINER_RUNTIME) run --rm -i $(CONTAINER_TTY_ARG) \
                 -e FINAL -e DEBUG_SYMBOLS \
                 -w "$(CURDIR)" \
                 -u $(shell id -u):$(shell id -g) \
                 $(CONTAINER_USER_ARGS) \
                 -v "$(CURDIR):$(CURDIR)$(CONTAINER_VOLUME_LABEL)"

# Print help:
.PHONY: help
help:
	@echo "Build in a container:"
	@echo "  docker-build-image         : Build or refresh the image used by the container demo targets"
	@echo "  docker-build-libultra-demo : Build the libultra demo in a container"
	@echo "  docker-build-nusys-demo    : Build the NuSystem demo in a container"
	@echo "  docker-build-todde64       : Build Todde64 in a container"
	@echo "  docker-shell               : Open a shell in a new container"
	@echo "  export-sdk                 : Copy SDK sources from the build image to n64chain-sdk/"
	@echo
	@echo "Build the toolchain in a container and export it to the Linux host:"
	@echo "  export-toolchain           : Use Docker or Podman to put the toolchain in n64chain/ for host builds"
	@echo "  build-libultra-demo        : Build the libultra demo on the host"
	@echo "  build-nusys-demo           : Build the NuSystem demo on the host"
	@echo "  build-todde64              : Build Todde64 on the host"
	@echo
	@echo "Other targets:"
	@echo "  update-gopher64            : Install or update Gopher64 on the host"
	@echo "  docker-list                : List the toolchain image"
	@echo "  deps                       : [OPTIONAL] Install Linux host dependencies for Debian/Ubuntu/Fedora"
	@echo "  manual                     : Open the online N64 manual"
	@echo "  indent                     : Format the demo source files using clang-format 18 in a container"
	@echo "  clean                      : Clean build artifacts"

# Check that the selected container runtime is available:
.PHONY: check-container-runtime
check-container-runtime:
	@command -v "$(CONTAINER_RUNTIME)" >/dev/null 2>&1 || { \
		echo "Container runtime '$(CONTAINER_RUNTIME)' not found. Install Docker or Podman." >&2; \
		exit 1; \
	}

# Export the Linux host toolchain from a container build:
.PHONY: export-toolchain
export-toolchain:
	@CONTAINER_RUNTIME="$(CONTAINER_RUNTIME)" ./tools/export-toolchain.sh

# Install or update the native emulator without rebuilding the toolchain:
.PHONY: update-gopher64
update-gopher64:
ifeq ($(OS),Darwin)
	@./tools/install-gopher64.sh
else
	@test -d n64chain/tools/bin || { echo "No host toolchain found. Run 'make export-toolchain' first." >&2; exit 1; }
	@./tools/install-gopher64.sh n64chain/tools/bin
endif

# Build the runnable toolchain image without exporting n64chain:
.PHONY: docker-build-image
docker-build-image: check-container-runtime
	@$(CONTAINER_BUILD) --target builder -f "$(CONTAINER_FILE)" -t "$(CONTAINER_IMAGE)" .

# Build a demo in a container:
.PHONY: docker-build-libultra-demo docker-build-nusys-demo docker-build-todde64
docker-build-libultra-demo: check-container-runtime
	@$(CONTAINER_CMD) "$(CONTAINER_IMAGE)" ./tools/build.sh libultra

docker-build-nusys-demo: check-container-runtime
	@$(CONTAINER_CMD) "$(CONTAINER_IMAGE)" ./tools/build.sh nusys

docker-build-todde64: check-container-runtime
	@$(CONTAINER_CMD) "$(CONTAINER_IMAGE)" ./tools/build.sh todde64

# Copy the SDK for browsing on the host without installing the Linux tools.
.PHONY: export-sdk
export-sdk: check-container-runtime
	@test ! -e n64chain-sdk && test ! -L n64chain-sdk || { echo "n64chain-sdk/ already exists. Move it aside before exporting again." >&2; exit 1; }
	@$(CONTAINER_CMD) "$(CONTAINER_IMAGE)" cp -R /opt/n64chain/N64_SDK n64chain-sdk

# Open a shell with a prompt that does not require a matching username in the container:
.PHONY: docker-shell
docker-shell: check-container-runtime
	@$(CONTAINER_CMD) -e PS1='n64:\w\$$ ' "$(CONTAINER_IMAGE)" \
		bash -c 'source tools/init_n64_env.sh && exec bash --norc'

# List the toolchain image:
.PHONY: docker-list
docker-list: check-container-runtime
	@$(CONTAINER_RUNTIME) image list "$(CONTAINER_IMAGE)"

# Build a demo on the host:
.PHONY: build-libultra-demo build-nusys-demo build-todde64
build-libultra-demo:
	@./tools/build.sh libultra

build-nusys-demo:
	@./tools/build.sh nusys

build-todde64:
	@./tools/build.sh todde64

# [OPTIONAL] Install host dependencies:
.PHONY: deps
deps:
ifeq ($(OS), Linux)
ifdef APT
	@echo "*** Installing host dependencies using APT"
	@sudo apt install -y `cat ./pkg/debian_dependencies.txt`
else ifdef DNF
	@echo "*** Installing host dependencies using DNF"
	@sudo dnf install -y `cat ./pkg/fedora_dependencies.txt`
else
	$(error This system does not support APT or DNF)
endif
else
	$(error $(OS) is not supported)
endif

# Open the online N64 manual:
.PHONY: manual
manual:
ifeq ($(OS), Linux)
	@xdg-open https://ultra64.ca/files/documentation/online-manuals/man-v5-2/allman52/ > /dev/null 2>&1
else
	@echo "https://ultra64.ca/files/documentation/online-manuals/man-v5-2/allman52/"
endif

# Format the demos with the same clang-format version on every host:
.PHONY: indent
indent: check-container-runtime
	@CONTAINER_RUNTIME="$(CONTAINER_RUNTIME)" ./tools/docker-clang-format.sh

# Clean build artifacts:
.PHONY: clean
clean:
	$(MAKE) -C SimpleN64Demo clean
	$(MAKE) -C SimpleN64DemoNusys clean
	$(MAKE) -C Todde64 clean
