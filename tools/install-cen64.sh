#!/usr/bin/env bash
#
# Build CEN64 and install its boot data in an existing N64 toolchain.
# Reuse the source checkout and verify boot data before installing it.
#
# Usage:
#   ./tools/install-cen64.sh N64CHAIN_DIR
#
# Source:
#   https://github.com/n64dev/cen64
#
set -eu

if [ "$#" -ne 1 ]; then
  echo "Usage: $0 N64CHAIN_DIR" >&2
  exit 1
fi

N64_TOOL_CHAIN="$1"
PIF_URL="https://archive.org/download/mame-0.221-roms-merged/aleck64.zip/pifdata.bin"

FMT_YELLOW=$(printf '\033[33m')
FMT_RESET=$(printf '\033[0m')

mkdir -p -- "$N64_TOOL_CHAIN/tools/bin"

#==============================================================================#
# CEN64 emulator and boot data:

# Build CEN64 only if its executable is missing. Reuse the source checkout
# if a previous build stopped before installing it.
install_cen64() {
  local source="$N64_TOOL_CHAIN/cen64"
  local bin="$N64_TOOL_CHAIN/tools/bin"
  if [ -x "$bin/cen64" ]; then
    echo "${FMT_YELLOW}*** CEN64 already installed${FMT_RESET}"
    return
  fi
  if ! command -v cmake >/dev/null 2>&1; then
    echo "CMake is required to build CEN64." >&2
    return 1
  fi

  if [ ! -e "$source/.git" ]; then
    git clone https://github.com/n64dev/cen64.git "$source"
  fi
  cmake -B "$source/build" "$source"
  make -j"$(nproc)" -C "$source/build"
  cp "$source/build/cen64" "$bin/"
}

# Accept only boot data that matches one of CEN64's known NTSC or PAL checksums.
valid_cen64_boot_data() {
  local digest
  [ -f "$1" ] && [ -r "$1" ] || return 1
  digest=$(sha1sum <"$1") || return 1

  # CEN64 recognizes these NTSC and PAL boot ROMs (device/sha1_sums.h).
  case "${digest%% *}" in
  9174eadc0f0ea2654c95fd941406ab46b9dc9bdd | 46cae59d31f9298b93f3380879454fcef54ee6cc) return 0 ;;
  *) return 1 ;;
  esac
}

# Check for usable boot data even when CEN64 is already installed. Verify
# a replacement download before moving it into place.
install_cen64_boot_data() (
  local bin="$N64_TOOL_CHAIN/tools/bin"
  local download
  if valid_cen64_boot_data "$bin/pifdata.bin"; then
    return
  fi

  download=$(mktemp "$bin/.pifdata.XXXXXX")
  trap 'rm -f -- "$download"' EXIT
  if ! wget -O "$download" "$PIF_URL"; then
    echo "Failed to download CEN64 boot data. Rerun setup to try again." >&2
    return 1
  fi
  if ! valid_cen64_boot_data "$download"; then
    echo "The downloaded CEN64 boot data did not match a known NTSC or PAL ROM." >&2
    return 1
  fi
  # Docker builds as root, but the emulator runs as the host user.
  chmod 644 "$download"
  mv -fT -- "$download" "$bin/pifdata.bin"
)

install_cen64
install_cen64_boot_data
