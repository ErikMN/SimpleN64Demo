#!/usr/bin/env bash
#
# Build one N64 demo on the host or in a container.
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
make -j"$(nproc)" -C "$demo" all
