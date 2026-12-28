#!/usr/bin/env bash
#
# Build and run one N64 demo on the host or inside Docker.
# Run from the repository root with "libultra" or "nusys".
# Without an argument, the script builds the libultra demo.
#
# Load the toolchain from /opt/n64chain in Docker or from n64chain/ on the host.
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

# Docker installs n64chain in /opt
if [ -d "/opt/n64chain" ]; then
  SCRIPT_DIR="/opt"
else
  SCRIPT_DIR="$(dirname "$(readlink -f "$0")")"
fi

if [ ! -d "$SCRIPT_DIR/n64chain" ]; then
  echo "Error: n64chain not found"
  exit 1
fi

# Init the build environment:
source "$SCRIPT_DIR/init_n64_env.sh"

# Clean first so the demo uses the current build settings.
make -C "$demo" clean
make -j"$(nproc)" -C "$demo" run
