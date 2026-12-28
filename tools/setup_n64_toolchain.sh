#!/usr/bin/env bash
#
# SIMPLE N64 DEMO
#
# Build the N64 cross-compiler and install the Nintendo SDK, emulators,
# and n64rom into n64chain/ at the project root. Completed setup steps
# are reused when you rerun the script after a failure.
#
# Usage:
#   ./tools/setup_n64_toolchain.sh [--without-n64rom] [--without-gopher64]
#
#   --without-n64rom:    Skip n64rom when another Docker stage supplies it.
#   --without-gopher64:  Skip Gopher64 when Docker installs it separately.
#
# NOTE: For normal use, prefer 'make export-toolchain' or
# 'make docker-build-image'. Docker supplies the tools needed to build
# the older N64 compiler.
#
# Sources:
#   https://ultra64.ca/resources/software/
#   https://github.com/tj90241/n64chain
#   https://github.com/n64dev/cen64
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
INSTALL_GOPHER64=1
for option in "$@"; do
  case "$option" in
  --without-n64rom) INSTALL_N64ROM=0 ;;
  --without-gopher64) INSTALL_GOPHER64=0 ;;
  *)
    echo "Unknown option: $option" >&2
    exit 1
    ;;
  esac
done

N64_TOOL_CHAIN="$(dirname "$TOOLS_DIR")/n64chain"

SDK_URL="https://ultra64.ca/files/software/other/sdks/n64sdk.7z"
PIF_URL="https://archive.org/download/mame-0.221-roms-merged/aleck64.zip/pifdata.bin"

#==============================================================================#
# Cross-compiler and SDK:

# Build the cross-compiler once and record its completion separately from
# the full setup so an SDK or emulator failure does not force a rebuild.
build_toolchain() {
  local build_script="$N64_TOOL_CHAIN/tools/build-posix64-toolchain.sh"

  # Older setups only have the marker for the full installation.
  if { [ -f "$N64_TOOL_CHAIN/.cross_compiler_built" ] || [ -f "$N64_TOOL_CHAIN/.toolchain_built" ]; } &&
    [ -x "$N64_TOOL_CHAIN/tools/bin/mips64-elf-gcc" ] && [ -x "$N64_TOOL_CHAIN/tools/bin/mips64-elf-ld" ]; then
    echo "${FMT_YELLOW}*** N64 cross-compiler already built${FMT_RESET}"
    return
  fi

  echo "${FMT_BOLD}${FMT_GREEN}*** Build N64 toolchain${FMT_RESET}"
  if [ ! -f "$build_script" ]; then
    git clone https://github.com/tj90241/n64chain.git "$N64_TOOL_CHAIN"
  fi

  # Build the O32 compiler runtime alongside GCC. The upstream script only builds GCC.
  local runtime_patch="$TOOLS_DIR/gcc-runtime.patch"
  local -a apply_patch=(git -C "$N64_TOOL_CHAIN" --git-dir=/dev/null --work-tree=. apply --no-index)
  if ! "${apply_patch[@]}" --reverse --check "$runtime_patch" 2>/dev/null; then
    "${apply_patch[@]}" "$runtime_patch"
  fi

  # Use HTTPS for GNU source downloads in older n64chain checkouts.
  sed -i -e 's/BINUTILS="ftp:/BINUTILS="https:/' \
    -e 's/GCC="ftp:/GCC="https:/' -e 's/MAKE="ftp:/MAKE="https:/' "$build_script"

  "$build_script" || {
    echo "${FMT_RED}*** Failed to build N64 toolchain${FMT_RESET}" >&2
    return 1
  }
  local runtime
  if ! runtime=$("$N64_TOOL_CHAIN/tools/bin/mips64-elf-gcc" -mabi=32 -march=vr4300 -print-libgcc-file-name) ||
    [[ "$runtime" != /* || ! -s "$runtime" ]]; then
    echo "${FMT_RED}*** The N64 cross-compiler did not install its O32 libgcc.a${FMT_RESET}" >&2
    return 1
  fi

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

#==============================================================================#
# Run setup:

build_toolchain
install_sdk
install_cen64
install_cen64_boot_data
if [ "$INSTALL_GOPHER64" -eq 1 ]; then
  "$TOOLS_DIR/install-gopher64.sh" "$N64_TOOL_CHAIN/tools/bin"
fi
if [ "$INSTALL_N64ROM" -eq 1 ]; then
  "$TOOLS_DIR/n64rom/install.sh" "$N64_TOOL_CHAIN/tools/bin"
fi
echo "${FMT_BOLD}${FMT_GREEN}*** N64 toolchain and SDK setup OK!${FMT_RESET}"
touch "$N64_TOOL_CHAIN/.toolchain_built"
