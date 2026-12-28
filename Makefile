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
CONTAINER_USER_ARGS := -v /etc/passwd:/etc/passwd:ro -v /etc/group:/etc/group:ro
endif

# Share the X11 authorization file only when the desktop session has one.
XAUTHORITY ?= $(HOME)/.Xauthority
ifneq ($(shell test -f "$(XAUTHORITY)" && printf yes),)
CONTAINER_XAUTH := -e XAUTHORITY=/tmp/n64-xauthority -v "$(XAUTHORITY):/tmp/n64-xauthority:ro"
endif

CONTAINER_CMD := $(CONTAINER_RUNTIME) run --rm -i $(CONTAINER_TTY_ARG) \
                 -w "$(CURDIR)" \
                 -u $(shell id -u):$(shell id -g) \
                 $(CONTAINER_USER_ARGS) \
                 -v "$(CURDIR):$(CURDIR)$(CONTAINER_VOLUME_LABEL)" \
                 --net=host \
                 -e DISPLAY \
                 $(CONTAINER_XAUTH)

# Print help:
.PHONY: help
help:
	@echo "Build in a container (Docker by default; set CONTAINER_RUNTIME=podman to use Podman):"
	@echo "  Run 'make docker-build-image' once, then choose a demo below."
	@echo "  docker-build-image         : Build or refresh the toolchain image"
	@echo "  docker-build-libultra-demo : Build and run the libultra demo"
	@echo "  docker-build-nusys-demo    : Build and run the NuSystem demo"
	@echo "  docker-shell               : Open a shell in a new container"
	@echo
	@echo "Build on the Linux host:"
	@echo "  Run 'make export-toolchain' once, then choose a demo below."
	@echo "  export-toolchain           : Export the toolchain to n64chain/ for host builds"
	@echo "  build-libultra-demo        : Build and run the libultra demo"
	@echo "  build-nusys-demo           : Build and run the NuSystem demo"
	@echo "  update-gopher64            : Update only Gopher64 in the host toolchain"
	@echo
	@echo "Other targets:"
	@echo "  docker-list                : List the toolchain image"
	@echo "  deps                       : [OPTIONAL] Install Linux host dependencies for Debian/Ubuntu/Fedora"
	@echo "  manual                     : Open the online N64 manual"
	@echo "  clean                      : Clean build artifacts"

# Check that the selected container runtime is available:
.PHONY: check-container-runtime
check-container-runtime:
	@command -v "$(CONTAINER_RUNTIME)" >/dev/null 2>&1 || { \
		echo "Container runtime '$(CONTAINER_RUNTIME)' not found. Install Docker or Podman." >&2; \
		exit 1; \
	}

# Export the host toolchain from a container build:
.PHONY: export-toolchain
export-toolchain: check-container-runtime
	@CONTAINER_RUNTIME="$(CONTAINER_RUNTIME)" ./tools/export-toolchain.sh

# Update Gopher64 without rebuilding the host toolchain:
.PHONY: update-gopher64
update-gopher64:
	@test -d n64chain/tools/bin || { echo "No host toolchain found. Run 'make export-toolchain' first." >&2; exit 1; }
	@./tools/install-gopher64.sh n64chain/tools/bin

# Build the runnable toolchain image without exporting n64chain:
.PHONY: docker-build-image
docker-build-image: check-container-runtime
	@$(CONTAINER_BUILD) --target builder -f "$(CONTAINER_FILE)" -t "$(CONTAINER_IMAGE)" .

# Build and run a demo in a container:
.PHONY: docker-build-libultra-demo docker-build-nusys-demo
docker-build-libultra-demo: check-container-runtime
	@$(CONTAINER_CMD) "$(CONTAINER_IMAGE)" ./tools/build.sh libultra

docker-build-nusys-demo: check-container-runtime
	@$(CONTAINER_CMD) "$(CONTAINER_IMAGE)" ./tools/build.sh nusys

# Open a shell in a new container:
.PHONY: docker-shell
docker-shell: check-container-runtime
	@$(CONTAINER_CMD) "$(CONTAINER_IMAGE)"

# List the toolchain image:
.PHONY: docker-list
docker-list: check-container-runtime
	@$(CONTAINER_RUNTIME) image list "$(CONTAINER_IMAGE)"

# Build and run a demo on the host:
.PHONY: build-libultra-demo build-nusys-demo
build-libultra-demo:
	@./tools/build.sh libultra

build-nusys-demo:
	@./tools/build.sh nusys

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

# Clean build artifacts:
.PHONY: clean
clean:
	$(MAKE) -C SimpleN64Demo clean
	$(MAKE) -C SimpleN64DemoNusys clean
