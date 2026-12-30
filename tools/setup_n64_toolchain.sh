#!/usr/bin/env bash
#
# SIMPLE N64 DEMO
#
# Build the N64 cross-compiler and install the Nintendo SDK, emulators,
# and n64rom into n64chain/ at the project root. Completed setup steps
# are reused when you rerun the script after a failure.
#
# Usage:
#   ./tools/setup_n64_toolchain.sh [--without-n64rom] [--without-cen64] [--without-gopher64]
#
#   --without-n64rom:    Skip n64rom when another Docker stage supplies it.
#   --without-cen64:     Skip CEN64 and its boot data.
#   --without-gopher64:  Skip Gopher64.
#
# NOTE: For normal use, prefer 'make export-toolchain' or
# 'make docker-build-image'. Docker supplies the tools needed to build
# the older N64 compiler.
#
# Sources:
#   https://ultra64.ca/resources/software/
#   https://github.com/gopher64/gopher64
#
set -eu

#==============================================================================#
# Initialization section:

# Print colors:
FMT_RED=$(printf '\033[31m')
FMT_GREEN=$(printf '\033[32m')
FMT_YELLOW=$(printf '\033[33m')
FMT_BOLD=$(printf '\033[1m')
FMT_RESET=$(printf '\033[0m')

TOOLS_DIR="$(dirname "$(readlink -f "$0")")"

INSTALL_N64ROM=1
INSTALL_CEN64=1
INSTALL_GOPHER64=1
for option in "$@"; do
  case "$option" in
  --without-n64rom) INSTALL_N64ROM=0 ;;
  --without-cen64) INSTALL_CEN64=0 ;;
  --without-gopher64) INSTALL_GOPHER64=0 ;;
  *)
    echo "Unknown option: $option" >&2
    exit 1
    ;;
  esac
done

N64_TOOL_CHAIN="$(dirname "$TOOLS_DIR")/n64chain"

SDK_URL="https://ultra64.ca/files/software/other/sdks/n64sdk.7z"

#==============================================================================#
# Cross-compiler and SDK:

# Build the cross-compiler once and record its completion separately from
# the full setup so an SDK or emulator failure does not force a rebuild.
build_toolchain() {
  # Older setups only have the marker for the full installation.
  if { [ -f "$N64_TOOL_CHAIN/.cross_compiler_built" ] || [ -f "$N64_TOOL_CHAIN/.toolchain_built" ]; } &&
    [ -x "$N64_TOOL_CHAIN/tools/bin/mips64-elf-gcc" ] && [ -x "$N64_TOOL_CHAIN/tools/bin/mips64-elf-ld" ]; then
    echo "${FMT_YELLOW}*** N64 cross-compiler already built${FMT_RESET}"
    return
  fi

  echo "${FMT_BOLD}${FMT_GREEN}*** Build N64 toolchain${FMT_RESET}"
  "$TOOLS_DIR/build-cross-compiler.sh" "$N64_TOOL_CHAIN/tools" || {
    echo "${FMT_RED}*** Failed to build N64 toolchain${FMT_RESET}" >&2
    return 1
  }
  # Keep the compiler on retry even if the SDK or an emulator fails later.
  touch "$N64_TOOL_CHAIN/.cross_compiler_built"
}

# Check for the key SDK headers, libraries, and boot object used by both demos.
# Report the first missing or empty file.
check_sdk() {
  local sdk="$1"
  local file

  for file in \
    ultra/usr/include/ultra64.h \
    ultra/usr/lib/libgultra_rom.a \
    ultra/usr/lib/libgultra_d.a \
    ultra/usr/lib/PR/rspboot.o \
    ultra/GCC/mipse/lib/crtkmc.o \
    ultra/GCC/mipse/lib/libkmc.a \
    nintendo/n64kit/nusys/include/nusys.h \
    nintendo/n64kit/nusys/lib/nusys.o \
    nintendo/n64kit/nusys/lib/libnusys.a \
    nintendo/n64kit/nusys/lib/libnusys_d.a; do
    if [ ! -f "$sdk/$file" ] || [ ! -s "$sdk/$file" ]; then
      echo "Missing or empty N64 SDK file: $sdk/$file" >&2
      return 1
    fi
  done
}

# Reuse a complete SDK and leave an incomplete one alone.
# For a fresh install, extract and normalize the archive in a temporary directory.
install_sdk() (
  local sdk="$N64_TOOL_CHAIN/N64_SDK"
  local archive="$N64_TOOL_CHAIN/n64sdk.7z"
  local work gcc_dir
  if [ -e "$sdk" ] || [ -L "$sdk" ]; then
    if ! check_sdk "$sdk"; then
      echo "Incomplete N64 SDK at '$sdk'. Move it aside and rerun setup." >&2
      return 1
    fi
    echo "${FMT_YELLOW}*** N64 SDK already installed${FMT_RESET}"
    return
  fi

  work=$(mktemp -d "$N64_TOOL_CHAIN/.sdk.XXXXXX")
  trap 'rm -rf -- "$work"' EXIT
  if [ ! -f "$archive" ]; then
    archive="$work/n64sdk.7z"
    wget -O "$archive" "$SDK_URL" || {
      echo "Failed to download the N64 SDK. Rerun setup to try again." >&2
      return 1
    }
  fi

  if ! 7z x "$archive" -o"$work/sdk"; then
    echo "Failed to extract the N64 SDK from '$archive'." >&2
    if [ "$archive" = "$N64_TOOL_CHAIN/n64sdk.7z" ]; then
      echo "Move the cached archive aside before retrying." >&2
    fi
    return 1
  fi

  # Match the paths used by the demo Makefiles on case-sensitive filesystems.
  gcc_dir="$work/sdk/ultra/GCC"
  if [ -d "$gcc_dir/MIPSE" ]; then
    mv "$gcc_dir/MIPSE" "$gcc_dir/mipse"
    mv "$gcc_dir/mipse/LIB" "$gcc_dir/mipse/lib"
    mv "$gcc_dir/mipse/lib/CRTKMC.O" "$gcc_dir/mipse/lib/crtkmc.o"
    mv "$gcc_dir/mipse/lib/LIBKMC.A" "$gcc_dir/mipse/lib/libkmc.a"
  fi
  check_sdk "$work/sdk"
  mv -T -- "$work/sdk" "$sdk"
)

#==============================================================================#
# Run setup:

build_toolchain
install_sdk
if [ "$INSTALL_CEN64" -eq 1 ]; then
  "$TOOLS_DIR/install-cen64.sh" "$N64_TOOL_CHAIN"
fi
if [ "$INSTALL_GOPHER64" -eq 1 ]; then
  "$TOOLS_DIR/install-gopher64.sh" "$N64_TOOL_CHAIN/tools/bin"
fi
if [ "$INSTALL_N64ROM" -eq 1 ]; then
  "$TOOLS_DIR/n64rom/install.sh" "$N64_TOOL_CHAIN/tools/bin"
fi
echo "${FMT_BOLD}${FMT_GREEN}*** N64 toolchain and SDK setup OK!${FMT_RESET}"
touch "$N64_TOOL_CHAIN/.toolchain_built"
