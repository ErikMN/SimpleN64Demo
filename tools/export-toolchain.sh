#!/usr/bin/env bash
#
# Export n64chain from a Docker or Podman build to the host workspace.
# This is the recommended way to setup the n64chain on modern Linux hosts.
#
set -eu

# Containers produce Linux executables, not native macOS tools.
if [ "$(uname -s)" != Linux ]; then
  echo "Toolchain export is only available on Linux. Use 'make docker-build-image' to build in a container or 'make export-sdk' to browse the SDK." >&2
  exit 1
fi

# Print colors:
FMT_GREEN=$(printf '\033[32m')
FMT_BLUE=$(printf '\033[34m')
FMT_YELLOW=$(printf '\033[33m')
FMT_RED=$(printf '\033[31m')
FMT_BOLD=$(printf '\033[1m')
FMT_RESET=$(printf '\033[0m')

REPO_DIR="$(dirname "$(dirname "$(readlink -f "$0")")")"

CONTAINER_RUNTIME="${CONTAINER_RUNTIME:-docker}"
CONTAINER_FILE="$REPO_DIR/oci/Dockerfile"
OUT_DIR="$REPO_DIR/n64chain"

echo "${FMT_GREEN}${FMT_BOLD}*** Export N64 toolchain using $CONTAINER_RUNTIME${FMT_RESET}"

if ! command -v "$CONTAINER_RUNTIME" >/dev/null 2>&1; then
  echo "${FMT_RED}*** Container runtime '$CONTAINER_RUNTIME' not found${FMT_RESET}" >&2
  exit 1
fi

if [[ -L "$OUT_DIR" || ( -e "$OUT_DIR" && ! -d "$OUT_DIR" ) ]]; then
  echo "Cannot export to '$OUT_DIR'. Move the file or symbolic link aside first." >&2
  exit 1
fi

# A failed native setup can leave a working compiler and a cached SDK archive.
existing=
if [ -d "$OUT_DIR" ]; then
  existing=$(find "$OUT_DIR" -mindepth 1 -print -quit)
fi
if [ -n "$existing" ]; then
  if [ ! -f "$OUT_DIR/.toolchain_built" ] || ! "$REPO_DIR/tools/check-toolchain.sh" "$OUT_DIR"; then
    echo "No complete toolchain found at '$OUT_DIR'. Existing files were left untouched." >&2
    echo "Resume native setup with ./tools/setup_n64_toolchain.sh or move '$OUT_DIR' aside before exporting." >&2
    exit 1
  fi

  # Refresh n64rom from this checkout without rebuilding the compiler or SDK.
  echo "${FMT_YELLOW}*** Existing toolchain detected, refreshing n64rom and boot.6102${FMT_RESET}"
  "$CONTAINER_RUNTIME" build -f "$CONTAINER_FILE" --target n64rom-export \
    --output type=local,dest="${REPO_DIR}" "${REPO_DIR}"
  exit 0
fi

echo "${FMT_BLUE}*** Building and exporting toolchain${FMT_RESET}"

"$CONTAINER_RUNTIME" build -f "$CONTAINER_FILE" \
  --output type=local,dest="${REPO_DIR}" \
  "${REPO_DIR}"

"$REPO_DIR/tools/check-toolchain.sh" "$OUT_DIR"
echo "${FMT_GREEN}${FMT_BOLD}*** N64 toolchain exported successfully${FMT_RESET}"
echo "${FMT_BLUE}Location: ${OUT_DIR}${FMT_RESET}"
