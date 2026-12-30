#!/usr/bin/env bash
#
# Build the MIPS tools used by the demos and n64rom: Binutils, GCC, and libgcc.
# Use the host's GNU Make. SDK files, ROM tools, and emulators are installed
# separately by setup_n64_toolchain.sh.
#
set -eu

if [ "$#" -ne 1 ]; then
  echo "Usage: $0 TOOLCHAIN_TOOLS_DIR" >&2
  exit 1
fi

mkdir -p -- "$1"
prefix=$(cd "$1" && pwd -P)
target=mips64-elf
jobs=$(nproc)

binutils="binutils-2.34"
gcc="gcc-10.1.0"

# Keep failed builds for retry. The directory name includes the versions and ABI
# so a different compiler configuration does not reuse this build's files.
work="$prefix/.build-$binutils-$gcc-o32"
mkdir -p "$work"

# Verify each archive before extracting it. Publish the source directory only
# after extraction succeeds, so a failed run cannot leave half a source tree.
unpack_source() (
  local name="$1" url="$2" sha="$3"
  local archive="$work/$name.tar.xz"
  local unpacked
  if [ -f "$work/$name/configure" ]; then
    return
  fi
  if [ ! -f "$archive" ]; then
    wget -O "$archive.part" "$url"
    printf '%s  %s\n' "$sha" "$archive.part" | sha256sum --check
    mv -- "$archive.part" "$archive"
  else
    printf '%s  %s\n' "$sha" "$archive" | sha256sum --check
  fi
  unpacked=$(mktemp -d "$work/.extract.XXXXXX")
  trap 'rm -rf -- "$unpacked"' EXIT
  tar -xJf "$archive" --strip-components=1 -C "$unpacked"
  mv -T -- "$unpacked" "$work/$name"
)

# Keep the previously tested VR4300 configuration. Binutils is needed before
# GCC can assemble and link code for the N64.
build_binutils() (
  local build="$work/binutils-build-gnu17"
  if [ -f "$work/binutils-installed" ] &&
    [ -x "$prefix/bin/$target-as" ] && [ -x "$prefix/bin/$target-ld" ]; then
    return
  fi
  unpack_source "$binutils" "https://ftp.gnu.org/gnu/binutils/$binutils.tar.xz" \
    f00b0e8803dc9bab1e2165bd568528135be734df3fabf8d0161828cd56028952
  mkdir -p "$build"
  cd "$build"
  if [ ! -f .configured ]; then
    # Binutils 2.34 uses static_assert as a name. GCC 15 defaults to C23,
    # where static_assert is a keyword.
    CFLAGS="${CFLAGS:--g -O2} -std=gnu17" \
      "$work/$binutils/configure" --prefix="$prefix" --target="$target" \
        --with-arch=vr4300 --with-lib-path="$prefix/lib" \
        --enable-64-bit-bfd --enable-plugins --enable-shared --disable-static \
        --disable-gold --disable-multilib --disable-nls --disable-rpath --disable-werror
    touch .configured
  fi
  make -j"$jobs"
  make install
  touch "$work/binutils-installed"
)

# Build only C and its runtime. The Nintendo SDK supplies its own libraries;
# this toolchain does not need a target C library or an exception runtime.
build_gcc() (
  local build="$work/gcc-build"
  unpack_source "$gcc" "https://ftp.gnu.org/gnu/gcc/$gcc/$gcc.tar.xz" \
    b6898a23844b656f1b68691c5c012036c2e694ac4b53a8918d4712ad876e7ea2
  mkdir -p "$build"
  cd "$build"
  if [ ! -f .configured ]; then
    CXXFLAGS="${CXXFLAGS:--g -O2} -std=gnu++11" \
      "$work/$gcc/configure" --prefix="$prefix" --target="$target" \
      --with-arch=vr4300 --with-abi=32 --enable-languages=c \
      --with-as="$prefix/bin/$target-as" --with-ld="$prefix/bin/$target-ld" \
      --without-headers --with-newlib --enable-checking=release --enable-static \
      --disable-shared --disable-decimal-float --disable-libatomic --disable-libgomp \
      --disable-libitm --disable-libquadmath --disable-libsanitizer --disable-libssp \
      --disable-libunwind-exceptions --disable-libvtv --disable-multilib --disable-nls \
      --disable-rpath --disable-threads --enable-lto --enable-plugin
    touch .configured
  fi
  make -j"$jobs" all-gcc all-target-libgcc
  make install-gcc install-target-libgcc
)

build_binutils
build_gcc

runtime=$("$prefix/bin/$target-gcc" -mabi=32 -march=vr4300 -print-libgcc-file-name)
if [[ "$runtime" != "$prefix/"* || ! -s "$runtime" ]]; then
  echo "The N64 cross-compiler did not install its O32 libgcc.a." >&2
  exit 1
fi

# Do not export source archives or temporary build files with the toolchain.
rm -rf -- "$work"
