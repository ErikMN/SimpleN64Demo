/* Build and render the room, update its camera and manage the game round. */
#include <stdbool.h>
#include "scene.h"
#include "kitchen.h"
#include "laser.h"
#include "pickup.h"
#include "todde.h"
#include "sound.h"

/* World coordinates are in centimeters. X and Z span the floor, and Y points up. */
#define TILE_WIDTH 60
#define TILE_DEPTH 30
#define TILE_COLUMNS 10
#define TILE_ROWS 12
#define FLOOR_WIDTH (TILE_WIDTH * TILE_COLUMNS)
#define FLOOR_DEPTH (TILE_DEPTH * TILE_ROWS)
#define DINING_WIDTH 240

/* One repeat of the oak texture spans 240 x 120 centimeters. */
#define OAK_REPEAT_WIDTH 240
#define OAK_REPEAT_DEPTH 120
#define GROUT 2

#define FLOOR_TEXTURE_WIDTH 64
#define FLOOR_TEXTURE_HEIGHT 32

#define WALL_HEIGHT 220
#define DOOR_HEIGHT 200
#define DOOR_BACK 50
#define DOOR_FRONT 140
#define KITCHEN_LEFT (-FLOOR_WIDTH / 2)
#define ROOM_LEFT (KITCHEN_LEFT - DINING_WIDTH)
#define ROOM_RIGHT (FLOOR_WIDTH / 2)
#define ROOM_BACK (-FLOOR_DEPTH / 2)
#define ROOM_FRONT (FLOOR_DEPTH / 2)

/* Todde moves along the floor at up to 180 centimeters per second. */
#define TODDE_SPEED 180.0F
#define TODDE_START_X 0.0F
#define TODDE_START_Z 70.0F

/* Track the round in microseconds so its duration is independent of the video refresh rate. */
#define ROUND_DURATION (30U * 1000000U)

/* Keep the same viewing angle when switching between camera modes. */
#define OVERVIEW_X -120.0F
#define OVERVIEW_Z 0.0F
#define CAMERA_HEIGHT 70.0F
#define CAMERA_FOLLOW_SPEED 5.0F

/* Todde's physical body is smaller than the camera-facing sprite. */
#define TODDE_RADIUS 20.0F
#define TODDE_HEIGHT 50.0F
#define STICK_DEADZONE 8.0F
#define STICK_FULL_SPEED 64.0F

/* Allow one additional tile in each staggered row, plus the grout surface. */
#define MAX_QUADS (1 + TILE_ROWS * (TILE_COLUMNS + 1))

static Vtx floorVertices[MAX_QUADS][4];
static Vtx diningFloor[4];
/* Allow space for texture loading, pipeline state changes and the end command. */
static Gfx floorCommands[MAX_QUADS * 2 + 48];

/* A 64 x 32 RGBA16 texture occupies the entire 4 KiB of RDP texture memory. */
static const u16 floorTexture[] __attribute__((aligned(8))) = {
#include "assets/floor-tile.inc"
};

static const u16 oakTexture[] __attribute__((aligned(8))) = {
#include "assets/oak-floor.inc"
};

_Static_assert(sizeof(floorTexture) == FLOOR_TEXTURE_WIDTH * FLOOR_TEXTURE_HEIGHT * sizeof(u16),
               "Floor texture dimensions do not match its pixel data");
_Static_assert(sizeof(oakTexture) == sizeof(floorTexture), "Oak texture dimensions do not match its pixel data");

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
typedef enum {
  CAMERA_FAR,
  CAMERA_MEDIUM,
  CAMERA_CLOSE,
  CAMERA_MODE_COUNT,
} CameraMode;

static Mtx projection;
static Mtx view;
static u16 perspectiveNorm;
static f32 camera[4][4];
static f32 cameraX = OVERVIEW_X;
static f32 cameraZ = OVERVIEW_Z;
static f32 cameraZoom = 1.0F;
static CameraMode cameraMode = CAMERA_FAR;
static f32 toddeX = TODDE_START_X;
static f32 toddeZ = TODDE_START_Z;
static unsigned score;
/* Keep the best completed round until the game is restarted. */
static unsigned bestScore;
static bool newRecord;
static u32 remainingTime = ROUND_DURATION;
static RoundState roundState = ROUND_READY;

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

/* Texture coordinates are stored in units of 1/32 of a texel.
 * Preserve the scale of the texture on the cropped tiles at the room edges.
 */
static void
setTileTextureCoordinates(Vtx vertices[4], int tileStart)
{
  const int width = TILE_WIDTH - 2 * GROUT;
  const int textureWidth = (FLOOR_TEXTURE_WIDTH - 1) * 32;
  const s16 left = (vertices[0].v.ob[0] - tileStart - GROUT) * textureWidth / width;
  const s16 right = (vertices[1].v.ob[0] - tileStart - GROUT) * textureWidth / width;
  const s16 bottom = (FLOOR_TEXTURE_HEIGHT - 1) * 32;

  vertices[0].v.tc[0] = left;
  vertices[1].v.tc[0] = right;
  vertices[2].v.tc[0] = right;
  vertices[2].v.tc[1] = bottom;
  vertices[3].v.tc[0] = left;
  vertices[3].v.tc[1] = bottom;
}

/* Both floor textures are 64 x 32 RGBA16, so they share the same RDP tile settings.
 * Masks of six and five bits match the texture width and height.
 */
static Gfx *
loadFloorTexture(Gfx *commands, const u16 *texture, u8 mode)
{
  gDPLoadTextureBlock(commands++,
                      OS_K0_TO_PHYSICAL(texture),
                      G_IM_FMT_RGBA,
                      G_IM_SIZ_16b,
                      FLOOR_TEXTURE_WIDTH,
                      FLOOR_TEXTURE_HEIGHT,
                      0,
                      mode,
                      mode,
                      6,
                      5,
                      G_TX_NOLOD,
                      G_TX_NOLOD);
  return commands;
}

/* The dining area is a single rectangle covered by a repeating oak plank texture. */
static Gfx *
drawDiningFloor(Gfx *commands)
{
  setQuad(diningFloor, ROOM_LEFT, KITCHEN_LEFT, ROOM_BACK, ROOM_FRONT, 0, 255);
  const s16 right = DINING_WIDTH * FLOOR_TEXTURE_WIDTH * 32 / OAK_REPEAT_WIDTH;
  const s16 bottom = FLOOR_DEPTH * FLOOR_TEXTURE_HEIGHT * 32 / OAK_REPEAT_DEPTH;
  diningFloor[1].v.tc[0] = right;
  diningFloor[2].v.tc[0] = right;
  diningFloor[2].v.tc[1] = bottom;
  diningFloor[3].v.tc[1] = bottom;

  /* Finish drawing the stone before replacing the texture in TMEM. */
  gDPPipeSync(commands++);
  commands = loadFloorTexture(commands, oakTexture, G_TX_WRAP);
  return drawQuad(commands, diningFloor);
}

/* Build the static floor once, with half-tile offsets on alternating rows.
 * Trim the end tiles so that the floor has straight edges.
 */
static void
buildFloor(void)
{
  const int left = KITCHEN_LEFT;
  const int right = ROOM_RIGHT;
  const int back = ROOM_BACK;
  unsigned quad = 0;
  Gfx *commands = floorCommands;

  /* A slightly lower plane shows through the gaps between tiles as grout. */
  setQuad(floorVertices[quad], left, right, back, ROOM_FRONT, -2, 130);
  commands = drawQuad(commands, floorVertices[quad++]);

  /* Load one stone texture into TMEM and reuse it for every tile in the floor. */
  gDPPipeSync(commands++);
  gDPSetCombineMode(commands++, G_CC_MODULATERGB, G_CC_MODULATERGB);
  gDPSetTextureFilter(commands++, G_TF_BILERP);
  gDPSetTextureConvert(commands++, G_TC_FILT);
  gDPSetTexturePersp(commands++, G_TP_PERSP);
  gDPSetTextureLUT(commands++, G_TT_NONE);
  gDPSetTextureLOD(commands++, G_TL_TILE);
  gSPTexture(commands++, 0xFFFF, 0xFFFF, 0, G_TX_RENDERTILE, G_ON);
  commands = loadFloorTexture(commands, floorTexture, G_TX_CLAMP);

  for (int row = 0; row < TILE_ROWS; ++row) {
    const int z = back + row * TILE_DEPTH;
    const int offset = (row % 2) * (TILE_WIDTH / 2);
    int column = 0;

    for (int x = left - offset; x < right; x += TILE_WIDTH) {
      const int tileLeft = x < left ? left : x;
      const int tileRight = x + TILE_WIDTH > right ? right : x + TILE_WIDTH;
      const u8 shade = 215 + (row * 17 + column * 13) % 41;
      setQuad(floorVertices[quad], tileLeft + GROUT, tileRight - GROUT, z + GROUT, z + TILE_DEPTH - GROUT, 0, shade);
      setTileTextureCoordinates(floorVertices[quad], x);
      commands = drawQuad(commands, floorVertices[quad++]);
      ++column;
    }
  }

  commands = drawDiningFloor(commands);

  /* The walls and furniture use vertex colors rather than the floor textures. */
  gDPPipeSync(commands++);
  gSPTexture(commands++, 0, 0, 0, 0, G_OFF);
  gDPSetCombineMode(commands++, G_CC_SHADE, G_CC_SHADE);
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

/* Update the view matrix from the current camera position and zoom.
 * All three modes look down at the room from the same direction.
 */
static void
buildCamera(void)
{
  /* Frame Todde closely on the title screen without changing the gameplay camera. */
  const bool title = roundState == ROUND_READY;
  const f32 focusX = title ? toddeX : cameraX;
  const f32 focusZ = title ? toddeZ : cameraZ;
  const f32 zoom = title ? 0.32F : cameraZoom;

  guLookAtF(camera,
            focusX + 350.0F * zoom,
            CAMERA_HEIGHT + 530.0F * zoom,
            focusZ + 800.0F * zoom,
            focusX,
            CAMERA_HEIGHT,
            focusZ,
            0.0F,
            1.0F,
            0.0F);
  guMtxF2L(camera, &view);
}

void
cycleCamera(void)
{
  cameraMode = (cameraMode + 1) % CAMERA_MODE_COUNT;
}

/* Move a fraction of the remaining distance toward the desired camera position each update.
 * This makes the camera follow Todde smoothly rather than jump whenever he moves.
 */
static void
updateCamera(f32 seconds)
{
  static const f32 zoomLevels[] = {
    [CAMERA_FAR] = 1.0F,
    [CAMERA_MEDIUM] = 0.55F,
    [CAMERA_CLOSE] = 0.32F,
  };
  const bool followCamera = cameraMode != CAMERA_FAR;
  const f32 targetX = followCamera ? toddeX : OVERVIEW_X;
  const f32 targetZ = followCamera ? toddeZ : OVERVIEW_Z;
  const f32 targetZoom = zoomLevels[cameraMode];
  const f32 blend = seconds * CAMERA_FOLLOW_SPEED;

  cameraX += (targetX - cameraX) * blend;
  cameraZ += (targetZ - cameraZ) * blend;
  cameraZoom += (targetZoom - cameraZoom) * blend;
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
  buildCamera();
  initTodde();
  initLaser();
}

/* Keep a coordinate within the walkable floor. */
static f32
clamp(f32 value, f32 minimum, f32 maximum)
{
  if (value < minimum) {
    return minimum;
  }
  if (value > maximum) {
    return maximum;
  }
  return value;
}

/* Move Todde relative to the camera so pushing the stick right moves him right on screen. */
static void
moveTodde(s8 stickX, s8 stickY, f32 seconds)
{
  const f32 x = stickX;
  const f32 y = stickY;
  const f32 length = sqrtf(x * x + y * y);

  if (length <= STICK_DEADZONE) {
    updateToddeAnimation(0.0F, 0.0F, seconds);
    return;
  }

  /* Scale the speed smoothly outside the dead zone.
   * Limit the stick magnitude so diagonal movement is no faster than straight movement.
   */
  const f32 strength = clamp((length - STICK_DEADZONE) / (STICK_FULL_SPEED - STICK_DEADZONE), 0.0F, 1.0F);
  const f32 distance = TODDE_SPEED * strength * seconds;
  const f32 right = distance * x / length;
  const f32 forward = distance * y / length;

  /* The camera's horizontal right vector is perpendicular to its forward direction on the floor. */
  const f32 deltaX = right * camera[0][0] + forward * camera[2][0];
  const f32 deltaZ = right * camera[2][0] - forward * camera[0][0];

  /* Resolve each axis separately so Todde can slide along furniture instead of getting stuck.
   * Each movement step is smaller than his body width, even after a stalled frame.
   */
  const f32 previousX = toddeX;
  const f32 previousZ = toddeZ;
  const f32 nextX = clamp(toddeX + deltaX, ROOM_LEFT + TODDE_RADIUS, ROOM_RIGHT - TODDE_RADIUS);
  if (!kitchenBlocks(nextX, toddeZ, TODDE_RADIUS, TODDE_HEIGHT)) {
    toddeX = nextX;
  }

  const f32 nextZ = clamp(toddeZ + deltaZ, ROOM_BACK + TODDE_RADIUS, ROOM_FRONT - TODDE_RADIUS);
  if (!kitchenBlocks(toddeX, nextZ, TODDE_RADIUS, TODDE_HEIGHT)) {
    toddeZ = nextZ;
  }

  /* Animate the movement that actually happened after resolving collisions. */
  const f32 movedX = toddeX - previousX;
  const f32 movedZ = toddeZ - previousZ;
  updateToddeAnimation(
      movedX * camera[0][0] + movedZ * camera[2][0], movedX * camera[2][0] - movedZ * camera[0][0], seconds);
}

/******************************************************************************/

/* Reset the game without rebuilding the room or its display lists. */
static void
resetRound(void)
{
  toddeX = TODDE_START_X;
  toddeZ = TODDE_START_Z;
  score = 0;
  newRecord = false;
  remainingTime = ROUND_DURATION;
  resetToddeAnimation();
  initLaser();
  initPickup();
}

void
startRound(void)
{
  resetRound();
  roundState = ROUND_PLAYING;
}

void
pauseRound(void)
{
  roundState = ROUND_PAUSED;
}

void
resumeRound(void)
{
  roundState = ROUND_PLAYING;
}

/* Restore the initial game and camera when leaving a round. */
void
returnToTitle(void)
{
  resetRound();
  cameraMode = CAMERA_FAR;
  cameraX = OVERVIEW_X;
  cameraZ = OVERVIEW_Z;
  cameraZoom = 1.0F;
  roundState = ROUND_READY;
}

/* Advance the round timer before updating movement and checking for a catch. */
static void
updateRound(s8 stickX, s8 stickY, u64 elapsed, f32 seconds)
{
  if (roundState != ROUND_PLAYING) {
    return;
  }

  if (elapsed >= remainingTime) {
    remainingTime = 0;
    roundState = ROUND_OVER;
    newRecord = score > bestScore;
    if (newRecord) {
      bestScore = score;
    }
    playRoundOverSound();
    resetToddeAnimation();
    return;
  }

  remainingTime -= (u32)elapsed;

  updateLaser(seconds);
  moveTodde(stickX, stickY, seconds);
  updatePickup(seconds, (u32)elapsed, toddeX, toddeZ);

  if (catchLaser(toddeX, toddeZ)) {
    score += 100;
    playLaserSound();
    pounceTodde();
  }

  if (collectPickup(toddeX, toddeZ)) {
    score += 200;
    playFishSound();
    pounceTodde();
  }
}

void
updateScene(s8 stickX, s8 stickY, u64 elapsed)
{
  /* Limit movement after a stall without extending the duration of the round. */
  const u32 microseconds = elapsed > 100000 ? 100000 : (u32)elapsed;
  const f32 seconds = microseconds / 1000000.0F;

  updateRound(stickX, stickY, elapsed, seconds);
  updateCamera(seconds);
}

RoundState
getRoundState(void)
{
  return roundState;
}

unsigned
getScore(void)
{
  return score;
}

unsigned
getBestScore(void)
{
  return bestScore;
}

bool
isNewRecord(void)
{
  return newRecord;
}

/* Round up so the display does not show zero while a fraction of a second remains. */
unsigned
getTimeLeft(void)
{
  return (remainingTime + 999999) / 1000000;
}

/******************************************************************************/

Gfx *
drawScene(Gfx *commands)
{
  /* The previous graphics tasks are complete, so it is safe to replace the view matrix. */
  buildCamera();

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
  commands = drawKitchen(commands);
  commands = drawToddeShadow(commands, toddeX, toddeZ);
  commands = drawLaser(commands);
  commands = drawPickup(commands);
  return drawTodde(commands, camera, toddeX, toddeZ);
}
