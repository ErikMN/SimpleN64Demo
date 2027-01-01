#!/usr/bin/env bash
# Install or refresh the pinned Gopher64 emulator without building the SDK.
# Linux installs the executable in the toolchain. macOS installs a native app.
set -eu

GOPHER64_VER="1.2.8"

# macOS installs the signed application separately from the Linux toolchain.
install_macos() (
  applications="$1"
  dest="$applications/Gopher64.app"
  # SHA-256 published with the macOS asset on the GitHub release.
  sha256="af2b57baf957b0fdd50c3f6ad4719f09e62f218060a35ddeb54af51852431668"
  url="https://github.com/gopher64/gopher64/releases/download/v${GOPHER64_VER}/gopher64-macos-aarch64.zip"

  if [ -L "$dest" ] || { [ -e "$dest" ] && [ ! -d "$dest" ]; }; then
    echo "Cannot install Gopher64 at '$dest'. Move the existing file aside first." >&2
    exit 1
  fi
  if [ -d "$dest" ]; then
    identifier=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$dest/Contents/Info.plist" 2>/dev/null || true)
    if [ "$identifier" != io.github.gopher64.gopher64 ]; then
      echo "Cannot replace '$dest': it is not the Gopher64 app." >&2
      exit 1
    fi
    if [ "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$dest/Contents/Info.plist")" = "$GOPHER64_VER" ] &&
      codesign --verify --deep --strict "$dest"; then
      echo "Gopher64 $GOPHER64_VER is already installed."
      return
    fi
  fi

  mkdir -p "$applications"
  work=$(mktemp -d "$applications/.gopher64.XXXXXX")
  # Restore the previous app if moving the verified replacement fails.
  trap 'if [ -d "$work/previous.app" ] && [ ! -e "$dest" ]; then
    mv "$work/previous.app" "$dest" || { echo "Previous app preserved at $work/previous.app" >&2; exit 1; }
  fi
  rm -rf "$work"' EXIT

  curl -fsSL -o "$work/gopher64.zip" "$url"
  printf '%s  %s\n' "$sha256" "$work/gopher64.zip" | shasum -a 256 --check --status || {
    echo "Gopher64 $GOPHER64_VER failed the checksum check." >&2
    exit 1
  }
  ditto -x -k "$work/gopher64.zip" "$work"
  codesign --verify --deep --strict "$work/Gopher64.app"

  if [ -d "$dest" ]; then
    mv "$dest" "$work/previous.app"
  fi
  mv "$work/Gopher64.app" "$dest"
  echo "Installed Gopher64 $GOPHER64_VER at '$dest'."
)

if [ "$(uname -s)" = Darwin ]; then
  if [ "$(uname -m)" != arm64 ]; then
    echo "Gopher64 for macOS requires Apple Silicon." >&2
    exit 1
  fi
  if [ "$#" -gt 1 ]; then
    echo "Usage: $0 [APPLICATIONS_DIR]" >&2
    exit 1
  fi
  install_macos "${1:-$HOME/Applications}"
  exit 0
fi

if [ "$#" -ne 1 ]; then
  echo "Usage: $0 TOOLCHAIN_BIN_DIR" >&2
  exit 1
fi

if [ "$(uname -s)" != Linux ] || [ "$(uname -m)" != x86_64 ]; then
  echo "Skipping Gopher64: the bundled binary requires x86-64 Linux."
  exit 0
fi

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
