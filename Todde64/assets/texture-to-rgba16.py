#!/usr/bin/env python3
# Convert a prepared PNG texture into N64 RGBA5551 pixel data.
import argparse
import struct
from pathlib import Path

from PIL import Image


def main():
    parser = argparse.ArgumentParser(description='Convert PNG to N64 RGBA5551')
    parser.add_argument('input', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()

    with Image.open(args.input) as source:
        image = source.convert('RGBA')
    pixels = [((r >> 3) << 11) | ((g >> 3) << 6) | ((b >> 3) << 1) | (a >= 128)
              for r, g, b, a in struct.iter_unpack("4B", image.tobytes())]

    with args.output.open('w') as output:
        output.write(
            f'/* Generated from {args.input.name}, {image.width} x {image.height} RGBA5551. */\n')
        for start in range(0, len(pixels), 8):
            output.write(
                '  ' + ', '.join(f'0x{pixel:04x}' for pixel in pixels[start:start + 8]) + ',\n')


if __name__ == '__main__':
    main()
