# Textures

`floor-tile.png` and `oak-floor.png` are 64 x 32 textures based on photos of the stone and oak flooring.
The corresponding `.inc` files contain N64 RGBA5551 pixels and are included in the ROM build.

To regenerate the pixel data from this directory (requires Python and Pillow):

```bash
python3 texture-to-rgba16.py floor-tile.png floor-tile.inc
python3 texture-to-rgba16.py oak-floor.png oak-floor.inc
```
