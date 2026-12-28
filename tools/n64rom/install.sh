#!/usr/bin/env bash
# Builds n64rom and installs it beside the MIPS tools.
# Fetches and verifies the boot data only when the installed copy is missing or does not match.

set -eu

if [ "$#" -ne 1 ]; then
  echo "Usage: $0 TOOLCHAIN_BIN_DIR" >&2
  exit 1
fi

crate="$(cd "$(dirname "$0")" && pwd)"
dest="$1"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# NOTE: makemask used to supply these boot bytes. Download and verify the data only.
url=https://raw.githubusercontent.com/trhodeos/makemask/v0.2.2/data/boot.6102
sha=61e88238552c356c23d19409fe5570ee6910419586bc6fc740f638f761adc46e
if [ ! -f "$dest/boot.6102" ] || ! printf '%s  %s\n' "$sha" "$dest/boot.6102" | sha256sum --check --status; then
  curl -fsSL "$url" -o "$work/boot.6102"
  printf '%s  %s\n' "$sha" "$work/boot.6102" | sha256sum --check --status
fi

"${CARGO:-cargo}" build --locked --offline --release --manifest-path "$crate/Cargo.toml" --target-dir "$crate/target"
mkdir -p "$dest"
if [ -f "$work/boot.6102" ]; then
  install -m 644 "$work/boot.6102" "$dest/boot.6102"
fi
install -m 755 "$crate/target/release/n64rom" "$dest/n64rom"
