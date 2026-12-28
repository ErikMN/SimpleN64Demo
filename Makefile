DOCKER_IMG := n64_tool_chain_img
DOCKER := $(shell command -v docker 2> /dev/null)
OS := $(shell uname)
APT := $(shell command -v apt 2> /dev/null)
DNF := $(shell command -v dnf 2> /dev/null)

SHELL := $(shell which sh)
d := $(CURDIR)

.PHONY: build init_n64_env setup_n64_toolchain

# Run Docker cmd with provided image:
# https://dzone.com/articles/docker-x11-client-via-ssh
DOCKER_CMD := docker run --rm -it \
              -w $(d) \
              -u $(shell id -u):$(shell id -g) \
              -v $(d):$(d) \
              -v /etc/passwd:/etc/passwd:ro \
              -v /etc/group:/etc/group:ro \
              --net=host \
              -e DISPLAY \
              -v $(HOME)/.Xauthority:/root/.Xauthority:rw

# Print help:
.PHONY: help
help:
	@echo "Build inside Docker:"
	@echo "  Run 'make docker-build-image' once, then choose a demo below."
	@echo "  docker-build-image         : Build or refresh the runnable Docker image"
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
	@echo "  docker-list                : List Docker image"
	@echo "  deps                       : [OPTIONAL] Install Linux host dependencies for Debian/Ubuntu/Fedora"
	@echo "  manual                     : Open the online N64 manual"
	@echo "  clean                      : Clean build artifacts"

# Check that Docker is installed:
.PHONY: checkdocker
checkdocker:
ifndef DOCKER
	$(error Please install Docker first!)
endif

# Setup n64chain using Docker:
.PHONY: export-toolchain
export-toolchain: checkdocker
	@./export-toolchain.sh

# Update Gopher64 without rebuilding the host toolchain:
.PHONY: update-gopher64
update-gopher64:
	@test -d n64chain/tools/bin || { echo "No host toolchain found. Run 'make export-toolchain' first." >&2; exit 1; }
	@./tools/install-gopher64.sh n64chain/tools/bin

# Build the runnable Docker image without exporting n64chain:
.PHONY: docker-build-image
docker-build-image: checkdocker
	@$(DOCKER) buildx build --target builder --load -t $(DOCKER_IMG) .

# Build and run a demo inside Docker:
.PHONY: docker-build-libultra-demo docker-build-nusys-demo
docker-build-libultra-demo: checkdocker
	@$(DOCKER_CMD) $(DOCKER_IMG) ./build.sh libultra

docker-build-nusys-demo: checkdocker
	@$(DOCKER_CMD) $(DOCKER_IMG) ./build.sh nusys

# Open a shell in a new container:
.PHONY: docker-shell
docker-shell: checkdocker
	@$(DOCKER_CMD) $(DOCKER_IMG)

# List Docker image:
.PHONY: docker-list
docker-list: checkdocker
	@docker image list $(DOCKER_IMG)

# Build and run a demo on the host:
.PHONY: build-libultra-demo build-nusys-demo
build-libultra-demo:
	@./build.sh libultra

build-nusys-demo:
	@./build.sh nusys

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
