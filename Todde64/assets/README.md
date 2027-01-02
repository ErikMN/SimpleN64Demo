# Textures and sprites

`floor-tile.png` and `oak-floor.png` are 64 x 32 textures based on photos of the stone and oak flooring.
`todde-idle.png` is a 64 x 64 transparent sprite generated from photos of Todde.
`todde-run.png` contains three 64 x 64 running poses stacked vertically.
`todde-sit.png` contains two 64 x 64 intermediate sitting poses stacked vertically.
`todde-directions.png` contains three front and three rear running poses, stacked vertically.
`todde-pounce.png` contains an airborne and landing pose for each of the side, front and rear directions.
`title-screen.png` is a 320 x 240 illustration of Todde based on his photos.
The corresponding `.inc` files contain N64 RGBA5551 pixels and are included in the ROM build.

To regenerate the pixel data from this directory (requires Python and Pillow):

```bash
python3 texture-to-rgba16.py floor-tile.png floor-tile.inc
python3 texture-to-rgba16.py oak-floor.png oak-floor.inc
python3 texture-to-rgba16.py todde-idle.png todde-idle.inc
python3 texture-to-rgba16.py todde-run.png todde-run.inc
python3 texture-to-rgba16.py todde-sit.png todde-sit.inc
python3 texture-to-rgba16.py todde-directions.png todde-directions.inc
python3 texture-to-rgba16.py todde-pounce.png todde-pounce.inc
python3 texture-to-rgba16.py title-screen.png title-screen.inc
```
