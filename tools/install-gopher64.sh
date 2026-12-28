#!/usr/bin/env bash
# Install or refresh the pinned Gopher64 Linux binary without building the SDK.
set -eu

if [ "$#" -ne 1 ]; then
  echo "Usage: $0 TOOLCHAIN_BIN_DIR" >&2
  exit 1
fi

if [ "$(uname -s)" != Linux ] || [ "$(uname -m)" != x86_64 ]; then
  echo "Skipping Gopher64: the bundled binary requires x86-64 Linux."
  exit 0
fi

GOPHER64_VER="1.2.8"
# SHA-256 published with the Linux asset on the GitHub release.
GOPHER64_SHA256="a9cc640edad804a361df519b2a95fdfd4ac47d0486ab4a49759d6c93b91f8551"
url="https://github.com/gopher64/gopher64/releases/download/v${GOPHER64_VER}/gopher64-linux-x86_64"

dest="$1/gopher64"
if [ -x "$dest" ] && printf '%s  %s\n' "$GOPHER64_SHA256" "$dest" | sha256sum --check --status; then
  echo "Gopher64 $GOPHER64_VER is already installed."
  exit 0
fi

mkdir -p -- "$1"
# Keep the old binary unless the new download passes verification.
download=$(mktemp -- "$1/.gopher64.XXXXXX")
trap 'rm -f -- "$download"' EXIT

wget -q -O "$download" "$url" || {
  echo "Could not download Gopher64 $GOPHER64_VER." >&2
  exit 1
}
printf '%s  %s\n' "$GOPHER64_SHA256" "$download" | sha256sum --check --status || {
  echo "Gopher64 $GOPHER64_VER failed the checksum check." >&2
  exit 1
}
chmod +x -- "$download"
mv -fT -- "$download" "$dest"
echo "Installed Gopher64 $GOPHER64_VER."
