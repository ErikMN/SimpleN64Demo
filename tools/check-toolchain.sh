#!/usr/bin/env bash
# Check the compiler and SDK before using or refreshing an installation.
# Native setup can pass the temporary SDK directory before installing it.
set -eu

bin="$1/tools/bin"
sdk="${2:-$1/N64_SDK}"

for tool in gcc cpp as ld nm objcopy; do
  if [ ! -x "$bin/mips64-elf-$tool" ]; then
    echo "Missing or non-executable tool: $bin/mips64-elf-$tool" >&2
    exit 1
  fi
done

# Check for the key SDK headers, libraries, and boot object used by both demos.
# Report the first missing or empty file.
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
    exit 1
  fi
done
