#!/usr/bin/env bash
# Upload a big-endian N64 ROM to 64drive cartridge RAM and verify the bytes over USB.
# This does not change saves, firmware, or the input ROM.

set -euo pipefail

usage() {
    cat <<'HELP'
Usage: tools/64drive-upload.sh --console-off ROM

Switch the N64 off and leave the 64drive connected to USB before running.
The script checks the USB transfer, not whether the ROM boots.

Requires g64drive on PATH, or set G64DRIVE to the path of the executable.
HELP
}

die() {
    printf '64drive-upload: %s\n' "$*" >&2
    exit 1
}

if [[ $# -eq 1 && ($1 == --help || $1 == -h) ]]; then
    usage
    exit 0
fi
if [[ $# -ne 2 || $1 != --console-off ]]; then
    usage >&2
    exit 2
fi

rom=$2
[[ -f $rom && -r $rom ]] || die "cannot read ROM: $rom"
size=$(stat -Lc %s -- "$rom")
# Leave room for transfer padding in a 64 MiB 64drive.
((size >= 4096 && size <= 64 * 1024 * 1024 - 512)) ||
    die 'ROM must have a full N64 boot area and fit in 64 MiB with transfer padding.'
magic=$(od -An -N4 -tx1 -- "$rom" | tr -d '[:space:]')
[[ $magic == 80371240 ]] || die 'expected a big-endian N64 ROM (z64 format).'

uploader=${G64DRIVE:-g64drive}
command -v -- "$uploader" >/dev/null ||
    die 'g64drive not found. Set G64DRIVE to its executable or put it on PATH.'

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cp -- "$rom" "$work/upload.z64"

# The 64drive can corrupt the final 512-byte block. Round up to a block
# boundary and add one spare block so that none of the ROM bytes is in it.
padded_size=$(((size + 511) / 512 * 512 + 512))
truncate -s "$padded_size" "$work/upload.z64"

printf 'Uploading %s (%s bytes) to cartridge RAM.\n' "$rom" "$size"
"$uploader" -q upload "$work/upload.z64" --bank rom --byteswap 0 --autocic=false --autosave=false ||
    die 'upload failed; leave the N64 off and check the USB connection.'

printf 'Reading back the original ROM bytes.\n'
"$uploader" -q download "$work/readback.z64" --bank rom --byteswap 0 --size "$size" ||
    die 'could not read back the ROM; the transfer is unverified.'
cmp -- "$rom" "$work/readback.z64" ||
    die 'readback differs from the ROM; leave the N64 off.'

printf 'Readback matches byte for byte. Leave USB connected and switch on the N64 to boot the ROM.\n'
