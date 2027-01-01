/* Build the kitchen floor and walls and render them through a fixed perspective camera. */
#include "scene.h"
#include "kitchen.h"

/* World coordinates are in centimeters. X and Z span the floor, and Y points up. */
#define TILE_WIDTH 60
#define TILE_DEPTH 30
#define TILE_COLUMNS 10
#define TILE_ROWS 12
#define FLOOR_WIDTH (TILE_WIDTH * TILE_COLUMNS)
#define FLOOR_DEPTH (TILE_DEPTH * TILE_ROWS)
#define GROUT 2

#define WALL_HEIGHT 220
#define DOOR_HEIGHT 200
#define DOOR_BACK 50
#define DOOR_FRONT 140
#define ROOM_LEFT (-FLOOR_WIDTH / 2)
#define ROOM_RIGHT (FLOOR_WIDTH / 2)
#define ROOM_BACK (-FLOOR_DEPTH / 2)
#define ROOM_FRONT (FLOOR_DEPTH / 2)

/* Allow one additional tile in each staggered row, plus the grout surface. */
#define MAX_QUADS (1 + TILE_ROWS * (TILE_COLUMNS + 1))

static Vtx floorVertices[MAX_QUADS][4];
static Gfx floorCommands[MAX_QUADS * 2 + 1];
/* Two walls enclose the rear of the kitchen, leaving the camera side open.
 * The left wall has a doorway made by leaving a gap between three rectangles.
 * Give each wall a slightly different color to make the corner visible.
 */
static Vtx wallVertices[][4] = {
  /* Rear wall at -Z, facing the interior of the room. */
  {
      { .v = { .ob = { ROOM_LEFT, 0, ROOM_BACK }, .cn = { 216, 213, 204, 255 } } },
      { .v = { .ob = { ROOM_LEFT, WALL_HEIGHT, ROOM_BACK }, .cn = { 216, 213, 204, 255 } } },
      { .v = { .ob = { ROOM_RIGHT, WALL_HEIGHT, ROOM_BACK }, .cn = { 216, 213, 204, 255 } } },
      { .v = { .ob = { ROOM_RIGHT, 0, ROOM_BACK }, .cn = { 216, 213, 204, 255 } } },
  },
  /* Left wall before the doorway. */
  {
      { .v = { .ob = { ROOM_LEFT, 0, ROOM_BACK }, .cn = { 182, 183, 178, 255 } } },
      { .v = { .ob = { ROOM_LEFT, 0, DOOR_BACK }, .cn = { 182, 183, 178, 255 } } },
      { .v = { .ob = { ROOM_LEFT, WALL_HEIGHT, DOOR_BACK }, .cn = { 182, 183, 178, 255 } } },
      { .v = { .ob = { ROOM_LEFT, WALL_HEIGHT, ROOM_BACK }, .cn = { 182, 183, 178, 255 } } },
  },
  /* Left wall after the doorway. */
  {
      { .v = { .ob = { ROOM_LEFT, 0, DOOR_FRONT }, .cn = { 182, 183, 178, 255 } } },
      { .v = { .ob = { ROOM_LEFT, 0, ROOM_FRONT }, .cn = { 182, 183, 178, 255 } } },
      { .v = { .ob = { ROOM_LEFT, WALL_HEIGHT, ROOM_FRONT }, .cn = { 182, 183, 178, 255 } } },
      { .v = { .ob = { ROOM_LEFT, WALL_HEIGHT, DOOR_FRONT }, .cn = { 182, 183, 178, 255 } } },
  },
  /* Lintel above the doorway. */
  {
      { .v = { .ob = { ROOM_LEFT, DOOR_HEIGHT, DOOR_BACK }, .cn = { 182, 183, 178, 255 } } },
      { .v = { .ob = { ROOM_LEFT, DOOR_HEIGHT, DOOR_FRONT }, .cn = { 182, 183, 178, 255 } } },
      { .v = { .ob = { ROOM_LEFT, WALL_HEIGHT, DOOR_FRONT }, .cn = { 182, 183, 178, 255 } } },
      { .v = { .ob = { ROOM_LEFT, WALL_HEIGHT, DOOR_BACK }, .cn = { 182, 183, 178, 255 } } },
  },
};

static Gfx wallCommands[2 * (sizeof(wallVertices) / sizeof(wallVertices[0])) + 1];
static Mtx projection;
static Mtx view;
static u16 perspectiveNorm;

/* The N64 viewport represents screen coordinates in quarter-pixel units. */
static Vp viewport = {
  .vp = {
    .vscale = { SCREEN_WIDTH * 2, SCREEN_HEIGHT * 2, G_MAXZ / 2, 0 },
    .vtrans = { SCREEN_WIDTH * 2, SCREEN_HEIGHT * 2, G_MAXZ / 2, 0 },
  },
};

/******************************************************************************/

/* A rectangle on the XZ plane is made from four vertices and two triangles.
 *
 * A -------- B   -Z
 * |        / |
 * |      /   |
 * |    /     |
 * D -------- C   +Z
 * -X        +X
 */
static void
setQuad(Vtx vertices[4], s16 left, s16 right, s16 back, s16 front, s16 height, u8 shade)
{
  vertices[0] = (Vtx) { .v = { .ob = { left, height, back }, .cn = { shade, shade, shade, 255 } } };
  vertices[1] = (Vtx) { .v = { .ob = { right, height, back }, .cn = { shade, shade, shade, 255 } } };
  vertices[2] = (Vtx) { .v = { .ob = { right, height, front }, .cn = { shade, shade, shade, 255 } } };
  vertices[3] = (Vtx) { .v = { .ob = { left, height, front }, .cn = { shade, shade, shade, 255 } } };
}

/* Load the four vertices into the RSP and draw the two triangles. */
static Gfx *
drawQuad(Gfx *commands, Vtx vertices[4])
{
  gSPVertex(commands++, OS_K0_TO_PHYSICAL(vertices), 4, 0);
  gSP2Triangles(commands++, 0, 3, 1, 0, 1, 3, 2, 0);
  return commands;
}

/* Build the static floor once, with half-tile offsets on alternating rows.
 * Trim the end tiles so that the floor has straight edges.
 */
static void
buildFloor(void)
{
  const int left = ROOM_LEFT;
  const int right = ROOM_RIGHT;
  const int back = ROOM_BACK;
  unsigned quad = 0;
  Gfx *commands = floorCommands;

  /* A slightly lower plane shows through the gaps between tiles as grout. */
  setQuad(floorVertices[quad], left, right, back, ROOM_FRONT, -2, 77);
  commands = drawQuad(commands, floorVertices[quad++]);

  for (int row = 0; row < TILE_ROWS; ++row) {
    const int z = back + row * TILE_DEPTH;
    const int offset = (row % 2) * (TILE_WIDTH / 2);
    int column = 0;

    for (int x = left - offset; x < right; x += TILE_WIDTH) {
      const int tileLeft = x < left ? left : x;
      const int tileRight = x + TILE_WIDTH > right ? right : x + TILE_WIDTH;
      const u8 shade = 118 + (row * 17 + column * 13) % 35;
      setQuad(floorVertices[quad], tileLeft + GROUT, tileRight - GROUT, z + GROUT, z + TILE_DEPTH - GROUT, 0, shade);
      commands = drawQuad(commands, floorVertices[quad++]);
      ++column;
    }
  }
  gSPEndDisplayList(commands++);
}

/* The wall geometry never changes, so build its display list at startup too. */
static void
buildWalls(void)
{
  Gfx *commands = wallCommands;
  for (unsigned i = 0; i < sizeof(wallVertices) / sizeof(wallVertices[0]); ++i) {
    commands = drawQuad(commands, wallVertices[i]);
  }
  gSPEndDisplayList(commands++);
}

/******************************************************************************/

void
initScene(void)
{
  buildFloor();
  buildWalls();
  initKitchen();

  /* Perspective makes distant objects appear smaller.
   * Look into the room from above its open corner.
   */
  guPerspective(&projection, &perspectiveNorm, 48.0F, (float)SCREEN_WIDTH / SCREEN_HEIGHT, 30.0F, 2000.0F, 1.0F);
  guLookAt(&view, 400.0F, 490.0F, 580.0F, 0.0F, 75.0F, 0.0F, 0.0F, 1.0F, 0.0F);
}

Gfx *
drawScene(Gfx *commands)
{
  /* Set the pipeline for opaque, untextured triangles with depth testing. */
  gDPSetCycleType(commands++, G_CYC_1CYCLE);
  gDPSetRenderMode(commands++, G_RM_AA_ZB_OPA_SURF, G_RM_AA_ZB_OPA_SURF2);
  gDPSetCombineMode(commands++, G_CC_SHADE, G_CC_SHADE);
  gDPSetDepthSource(commands++, G_ZS_PIXEL);
  gDPSetAlphaCompare(commands++, G_AC_NONE);
  gDPSetColorDither(commands++, G_CD_BAYER);
  gSPClearGeometryMode(commands++, 0xFFFFFFFF);
  gSPSetGeometryMode(commands++, G_ZBUFFER | G_SHADE | G_SHADING_SMOOTH);
  gSPTexture(commands++, 0, 0, 0, 0, G_OFF);
  gSPViewport(commands++, OS_K0_TO_PHYSICAL(&viewport));
  gSPPerspNormalize(commands++, perspectiveNorm);
  gSPMatrix(commands++, OS_K0_TO_PHYSICAL(&projection), G_MTX_PROJECTION | G_MTX_LOAD | G_MTX_NOPUSH);
  gSPMatrix(commands++, OS_K0_TO_PHYSICAL(&view), G_MTX_MODELVIEW | G_MTX_LOAD | G_MTX_NOPUSH);
  gSPDisplayList(commands++, OS_K0_TO_PHYSICAL(floorCommands));
  gSPDisplayList(commands++, OS_K0_TO_PHYSICAL(wallCommands));
  return drawKitchen(commands);
}
