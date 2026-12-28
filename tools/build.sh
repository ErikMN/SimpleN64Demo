#!/usr/bin/env bash
#
# Build and run one N64 demo on the host or in a container.
# Run from the repository root with "libultra" or "nusys".
# Without an argument, the script builds the libultra demo.
#
# Load the toolchain from /opt/n64chain in a container or from n64chain/ on the host.
# Clean the selected demo first, then let its Makefile
# build the ROM and launch the emulator with the "run" target.
#
set -eu

usage() {
  echo "Usage: $0 [libultra|nusys]" >&2
  exit 1
}

if [ "$#" -gt 1 ]; then
  usage
fi

case "${1-libultra}" in
libultra) demo=SimpleN64Demo ;;
nusys) demo=SimpleN64DemoNusys ;;
*) usage ;;
esac

TOOLS_DIR="$(dirname "$(readlink -f "$0")")"

# Source the script from this checkout for both host and container builds.
# shellcheck source=tools/init_n64_env.sh
source "$TOOLS_DIR/init_n64_env.sh"

# Clean first so the demo uses the current build settings.
make -C "$demo" clean
make -j"$(nproc)" -C "$demo" run
