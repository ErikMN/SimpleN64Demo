#!/usr/bin/env bash
#
# Build one N64 demo on the host or in a container.
#
set -eu

usage() {
  echo "Usage: $0 [libultra|nusys|todde64]" >&2
  exit 1
}

if [ "$#" -gt 1 ]; then
  usage
fi

case "${1-libultra}" in
libultra) demo=SimpleN64Demo ;;
nusys) demo=SimpleN64DemoNusys ;;
todde64) demo=Todde64 ;;
*) usage ;;
esac

TOOLS_DIR="$(dirname "$(readlink -f "$0")")"

# Source the script from this checkout for both host and container builds.
# shellcheck source=tools/init_n64_env.sh
source "$TOOLS_DIR/init_n64_env.sh"

# An exported compiler may need shared libraries missing on this host.
# Compile and assemble an empty file before removing the previous build.
bin="$N64_ROOT/tools/bin"
if ! "$bin/mips64-elf-gcc" -mabi=32 -G 0 -x c -c /dev/null -o /dev/null; then
  echo "The N64 compiler or assembler could not run. Check the error above." >&2
  echo "To build inside a container, run 'make docker-build-image' first." >&2
  exit 1
fi

if [ ! -x "$bin/n64rom" ] || [ ! -s "$bin/boot.6102" ]; then
  echo "Missing n64rom or boot.6102 in '$bin'. Run 'make export-toolchain' to refresh them." >&2
  exit 1
fi

# Clean first so the demo uses the current build settings.
make -C "$demo" clean
make -j"$(nproc)" -C "$demo" all
