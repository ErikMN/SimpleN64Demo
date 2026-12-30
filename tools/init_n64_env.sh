#!/usr/bin/env bash
# Source me!

# Print colors:
FMT_GREEN=$(printf '\033[32m')
FMT_BLUE=$(printf '\033[34m')
FMT_YELLOW=$(printf '\033[33m')
FMT_RED=$(printf '\033[31m')
FMT_BOLD=$(printf '\033[1m')
FMT_RESET=$(printf '\033[0m')

# A sourced script must use its own path, not the calling shell's path.
if [ -n "${ZSH_VERSION:-}" ]; then
  # shellcheck disable=SC2296
  init_script="${(%):-%x}"
else
  init_script="${BASH_SOURCE[0]}"
fi

# Zsh can set $0 to the sourced file; its evaluation context distinguishes that case.
if [ "$init_script" = "$0" ] && [[ "${ZSH_EVAL_CONTEXT:-}" != *:file ]]; then
  echo "${FMT_RED}Error: This script must be sourced. Run 'source $0'.${FMT_RESET}" >&2
  exit 1
fi

init_dir="$(dirname "$(readlink -f "$init_script")")"
if [ -d "/opt/n64chain" ]; then
  echo "${FMT_GREEN}*** Init N64 toolchain in a container${FMT_RESET}"
  N64_TOOL_CHAIN="/opt/n64chain"
else
  echo "${FMT_BLUE}*** Init N64 toolchain on host${FMT_RESET}"
  N64_TOOL_CHAIN="$(dirname "$init_dir")/n64chain"
fi

if [ ! -d "$N64_TOOL_CHAIN" ]; then
  echo "${FMT_YELLOW}*** N64 toolchain not found at '$N64_TOOL_CHAIN'.${FMT_RESET}" >&2
  echo "${FMT_BLUE}*** Run 'make export-toolchain' from the repository root first.${FMT_RESET}" >&2
  return 1
fi

"$init_dir/check-toolchain.sh" "$N64_TOOL_CHAIN" || return 1

export N64_TOOLCHAIN=$N64_TOOL_CHAIN

# Export variables used to build:
export N64_ROOT=$N64_TOOL_CHAIN
export PATH="$N64_ROOT/tools/bin:$PATH"
export N64KITDIR=$N64_ROOT/N64_SDK/nintendo/n64kit
export ROOT=$N64_ROOT/N64_SDK/ultra
export GCCDIR=$ROOT/GCC
export N64_DEMOS="$N64_ROOT/N64_SDK/ultra/usr/src/pr/demos"

# NOTE: To set path to libopcodes:
# ../mips64-elf/bin/as: error while loading shared libraries: libopcodes-2.34.so: cannot open shared object file: No such file or directory
export LD_LIBRARY_PATH="$N64_ROOT/tools/x86_64-pc-linux-gnu/mips64-elf/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"

echo "${FMT_GREEN}${FMT_BOLD}*** N64 TOOLCHAIN INITIALIZED ***${FMT_RESET}"
echo "${FMT_BLUE}N64_ROOT:           $N64_ROOT${FMT_RESET}"
echo "${FMT_BLUE}ROOT:               $ROOT${FMT_RESET}"
echo "${FMT_BLUE}GCCDIR:             $GCCDIR${FMT_RESET}"
echo "${FMT_BLUE}N64KITDIR:          $N64KITDIR${FMT_RESET}"
echo "${FMT_BLUE}N64_DEMOS:          $N64_DEMOS${FMT_RESET}"
