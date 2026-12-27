#!/usr/bin/env bash
#
# Sets up the N64 toolchain on a modern Linux system using these resources:
#
# https://ultra64.ca/resources/software/
# https://github.com/tj90241/n64chain
# https://github.com/n64dev/cen64
# https://github.com/gopher64/gopher64
#
# NOTE: It is recommended to run this script inside a Docker container to avoid
# issues with modern host tools. Please see export-toolchain.sh for more details.
#
set -eu

# Print colors:
FMT_RED=$(printf '\033[31m')
FMT_GREEN=$(printf '\033[32m')
FMT_YELLOW=$(printf '\033[33m')
FMT_BOLD=$(printf '\033[1m')
FMT_RESET=$(printf '\033[0m')

SCRIPT_DIR="$(dirname "$(readlink -f "$0")")"

FORCE_REBUILD=0
INSTALL_N64ROM=1
for option in "$@"; do
  case "$option" in
    --rebuild) FORCE_REBUILD=1 ;;
    --without-n64rom) INSTALL_N64ROM=0 ;;
    *) echo "Unknown option: $option" >&2; exit 1 ;;
  esac
done

N64_TOOL_CHAIN="$SCRIPT_DIR/n64chain"
OS=$(uname)

SDK_URL="https://ultra64.ca/files/software/other/sdks/n64sdk.7z"
PIF_URL="https://archive.org/download/mame-0.221-roms-merged/aleck64.zip/pifdata.bin"

GOPHER64_VER="1.1.14"
GOPHER64_URL="https://github.com/gopher64/gopher64/releases/download/v${GOPHER64_VER}/gopher64-linux-x86_64"

build_toolchain() {
  if [ "$FORCE_REBUILD" -eq 0 ] && [ -f "$N64_TOOL_CHAIN/.toolchain_built" ]; then
    echo "${FMT_YELLOW}*** N64 toolchain already built${FMT_RESET}"
    return 0
  fi
  echo "${FMT_BOLD}${FMT_GREEN}*** Build N64 toolchain${FMT_RESET}"
  git clone https://github.com/tj90241/n64chain.git "$N64_TOOL_CHAIN" || echo "${FMT_YELLOW}*** N64 toolchain already cloned${FMT_RESET}"

  BUILD_SCRIPT="$N64_TOOL_CHAIN/tools/build-posix64-toolchain.sh"

  # Use HTTPS instead of FTP:
  sed -i 's/BINUTILS="ftp:/BINUTILS="https:/' "$BUILD_SCRIPT"
  sed -i 's/GCC="ftp:/GCC="https:/' "$BUILD_SCRIPT"
  sed -i 's/MAKE="ftp:/MAKE="https:/' "$BUILD_SCRIPT"

  # Build the tool chain (takes some time):
  "$BUILD_SCRIPT" || {
    echo "${FMT_RED}*** Faild to build N64 toolchain${FMT_RESET}"
    exit 1
  }
  echo "${FMT_GREEN}*** Build N64 toolchain done.${FMT_RESET}"
}

intall_tools() {
  if [ ! -d "$N64_TOOL_CHAIN/tools/bin" ]; then
    echo "${FMT_YELLOW}*** N64 toolchain is not setup?${FMT_RESET}"
    return 1
  fi
  echo "${FMT_GREEN}*** Setup SDK and tools${FMT_RESET}"

  # Download SDK and tools:
  wget -nc -P "$N64_TOOL_CHAIN" "$SDK_URL" || {
    echo "${FMT_RED}*** Failed to download N64 SDK${FMT_RESET}"
    return 1
  }
  # Install SDK:
  if [ ! -d "$N64_TOOL_CHAIN/N64_SDK" ]; then
    7z x "$N64_TOOL_CHAIN/n64sdk.7z" -o"$N64_TOOL_CHAIN/N64_SDK"
  fi

  # Rename these files:
  if [ -d "$N64_TOOL_CHAIN/N64_SDK/ultra/GCC/MIPSE" ]; then
    mv "$N64_TOOL_CHAIN/N64_SDK/ultra/GCC/MIPSE" "$N64_TOOL_CHAIN/N64_SDK/ultra/GCC/mipse"
    mv "$N64_TOOL_CHAIN/N64_SDK/ultra/GCC/mipse/LIB" "$N64_TOOL_CHAIN/N64_SDK/ultra/GCC/mipse/lib"
    mv "$N64_TOOL_CHAIN/N64_SDK/ultra/GCC/mipse/lib/CRTKMC.O" "$N64_TOOL_CHAIN/N64_SDK/ultra/GCC/mipse/lib/crtkmc.o"
    mv "$N64_TOOL_CHAIN/N64_SDK/ultra/GCC/mipse/lib/LIBKMC.A" "$N64_TOOL_CHAIN/N64_SDK/ultra/GCC/mipse/lib/libkmc.a"
  fi

  echo "${FMT_GREEN}*** Setup SDK and tools done.${FMT_RESET}"
}

setup_emulator() {
  if ! command -v cmake &>/dev/null; then
    echo "${FMT_RED}*** CMake is not installed.${FMT_RESET}"
    return 1
  fi
  if [ -e "$N64_TOOL_CHAIN/tools/bin/cen64" ]; then
    echo "${FMT_YELLOW}*** N64 emulator is already installed${FMT_RESET}"
    return 0
  fi
  echo "${FMT_GREEN}*** Setup N64 emulator${FMT_RESET}"

  git clone https://github.com/n64dev/cen64.git "$N64_TOOL_CHAIN/cen64" || {
    echo "${FMT_RED}*** Failed to clone N64 emulator${FMT_RESET}"
    return 1
  }
  cmake -B "$N64_TOOL_CHAIN/cen64/build" "$N64_TOOL_CHAIN/cen64" || {
    echo "${FMT_RED}*** Failed to initialize N64 emulator build${FMT_RESET}"
    return 1
  }
  make -j"$(nproc)" -C "$N64_TOOL_CHAIN/cen64/build" || {
    echo "${FMT_RED}*** Failed to build N64 emulator${FMT_RESET}"
    return 1
  }
  cp "$N64_TOOL_CHAIN/cen64/build/cen64" "$N64_TOOL_CHAIN/tools/bin" || {
    echo "${FMT_RED}*** Failed to copy N64 emulator to N64 toolchain${FMT_RESET}"
    return 1
  }
  wget -nc -P "$N64_TOOL_CHAIN/tools/bin" "$PIF_URL" || {
    echo "${FMT_RED}*** Failed to download pifdata${FMT_RESET}"
    return 1
  }
  # Install gopher64 (Linux only):
  if [ "$OS" = "Linux" ]; then
    if [ -e "$N64_TOOL_CHAIN/tools/bin/gopher64" ]; then
      echo "${FMT_YELLOW}*** gopher64 is already installed${FMT_RESET}"
    else
      echo "${FMT_GREEN}*** Setup gopher64 emulator${FMT_RESET}"
      wget -nc -O "$N64_TOOL_CHAIN/tools/bin/gopher64" "$GOPHER64_URL" || {
        echo "${FMT_RED}*** Failed to download gopher64${FMT_RESET}"
        return 1
      }
      chmod +x "$N64_TOOL_CHAIN/tools/bin/gopher64"
    fi
  fi
}

# Run the setup functions:
build_toolchain || exit 1
intall_tools || exit 1
setup_emulator || exit 1
if [ "$INSTALL_N64ROM" -eq 1 ]; then
  "$SCRIPT_DIR/tools/n64rom/install.sh" "$N64_TOOL_CHAIN/tools/bin"
fi
echo "${FMT_BOLD}${FMT_GREEN}*** N64 toolchain and SDK setup OK!${FMT_RESET}"
touch "$N64_TOOL_CHAIN/.toolchain_built"
