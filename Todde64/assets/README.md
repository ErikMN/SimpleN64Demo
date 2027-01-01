# Textures

`floor-tile.png` is a 64 x 32 stone texture generated with a photo of the kitchen floor as a visual reference.
The corresponding `.inc` file contains N64 RGBA5551 pixels and is included in the ROM build.

To regenerate the pixel data from this directory (requires Python and Pillow):

```bash
python3 texture-to-rgba16.py floor-tile.png floor-tile.inc
```
