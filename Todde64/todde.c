/* Animate Todde and render him as a transparent, camera-facing sprite inside the 3D scene. */
#include <stdbool.h>
#include "todde.h"

#define SPRITE_WIDTH 64
#define SPRITE_HEIGHT 64
#define STRIP_HEIGHT 32
#define STRIP_COUNT (SPRITE_HEIGHT / STRIP_HEIGHT)
#define RUN_FRAME_COUNT 3
#define SIT_FRAME_COUNT 2
#define SIT_FIRST_FRAME (1 + RUN_FRAME_COUNT)
#define FRONT_FIRST_FRAME (SIT_FIRST_FRAME + SIT_FRAME_COUNT)
#define BACK_FIRST_FRAME (FRONT_FIRST_FRAME + RUN_FRAME_COUNT)
#define POUNCE_FRAME_COUNT 2
#define POUNCE_FIRST_FRAME (BACK_FIRST_FRAME + RUN_FRAME_COUNT)
#define FRAME_COUNT (POUNCE_FIRST_FRAME + 3 * POUNCE_FRAME_COUNT)
#define RUN_FRAME_DISTANCE 18.0F
#define STAND_FRAME 1
#define SIT_DELAY 1.0F
#define SIT_FRAME_TIME 0.1F
#define POUNCE_FRAME_TIME 0.12F

/* The size of Todde in world centimeters. */
#define TODDE_SIZE 75.0F

/* The entire sprite needs 8 KiB, so load it into the RDP in two 4 KiB strips. */
static const u16 idleTexture[] __attribute__((aligned(8))) = {
#include "assets/todde-idle.inc"
};

_Static_assert(sizeof(idleTexture) == SPRITE_WIDTH * SPRITE_HEIGHT * sizeof(u16),
               "Todde texture dimensions do not match its pixel data");

/* Three consecutive 64 x 64 running poses are stored vertically in the sprite sheet. */
static const u16 runTexture[] __attribute__((aligned(8))) = {
#include "assets/todde-run.inc"
};

_Static_assert(sizeof(runTexture) == RUN_FRAME_COUNT * sizeof(idleTexture),
               "Todde running texture does not match the number of frames");

/* Two intermediate poses bridge the standing and sitting sprites. */
static const u16 sitTexture[] __attribute__((aligned(8))) = {
#include "assets/todde-sit.inc"
};

_Static_assert(sizeof(sitTexture) == SIT_FRAME_COUNT * sizeof(idleTexture),
               "Todde sitting texture does not match the number of frames");

/* The first three poses face the camera and the next three face away from it. */
static const u16 directionTexture[] __attribute__((aligned(8))) = {
#include "assets/todde-directions.inc"
};

_Static_assert(sizeof(directionTexture) == 2 * RUN_FRAME_COUNT * sizeof(idleTexture),
               "Todde directional texture does not match the number of frames");

/* Each direction has an airborne pose followed by a landing pose, ordered side, front, rear. */
static const u16 pounceTexture[] __attribute__((aligned(8))) = {
#include "assets/todde-pounce.inc"
};

_Static_assert(sizeof(pounceTexture) == 3 * POUNCE_FRAME_COUNT * sizeof(idleTexture),
               "Todde pounce texture does not match the number of frames");

typedef enum { FACE_RIGHT, FACE_LEFT, FACE_FRONT, FACE_BACK } FacingDirection;

static Vtx shadowVertices[9];
static Vtx spriteVertices[STRIP_COUNT][4];
static Gfx spriteCommands[FRAME_COUNT][48];

/* Animation progress uses the original sitting and running poses, regardless of facing direction. */
static unsigned animationFrame;
static f32 runDistance;
static f32 idleSeconds;
static f32 sitProgress = SIT_FRAME_COUNT + 1;
static FacingDirection facing = FACE_RIGHT;
static f32 pounceTime;

/******************************************************************************/

/* A billboard is a rectangle that faces the camera.
 * Offset each corner along the camera's right and up vectors so Todde stays upright on screen.
 * The bottom center remains anchored to the floor in world space.
 */
static Vtx
spriteVertex(const f32 camera[4][4], f32 worldX, f32 worldZ, f32 horizontal, f32 vertical, s16 s, s16 t)
{
  const s16 x = worldX + camera[0][0] * horizontal + camera[0][1] * vertical;
  const s16 y = 1.0F + camera[1][0] * horizontal + camera[1][1] * vertical;
  const s16 z = worldZ + camera[2][0] * horizontal + camera[2][1] * vertical;

  return (Vtx) { .v = { .ob = { x, y, z }, .tc = { s, t }, .cn = { 255, 255, 255, 255 } } };
}

/* Divide the billboard into two rectangles sharing a center edge.
 *
 * A -------- B   Top half of the image
 * |          |
 * C -------- D   Shared edge
 * |          |
 * E -------- F   Bottom at floor level
 */
static void
buildBillboard(const f32 camera[4][4], f32 x, f32 z, bool mirror)
{
  const f32 halfWidth = TODDE_SIZE / 2.0F;
  /* Flip the horizontal texture coordinates to face left without storing another sprite. */
  const s16 left = mirror ? (SPRITE_WIDTH - 1) * 32 : 0;
  const s16 right = mirror ? 0 : (SPRITE_WIDTH - 1) * 32;
  const s16 bottom = (STRIP_HEIGHT - 1) * 32;

  for (unsigned strip = 0; strip < STRIP_COUNT; ++strip) {
    const f32 top = TODDE_SIZE * (STRIP_COUNT - strip) / STRIP_COUNT;
    const f32 low = TODDE_SIZE * (STRIP_COUNT - strip - 1) / STRIP_COUNT;
    Vtx *vertices = spriteVertices[strip];

    vertices[0] = spriteVertex(camera, x, z, -halfWidth, top, left, 0);
    vertices[1] = spriteVertex(camera, x, z, halfWidth, top, right, 0);
    vertices[2] = spriteVertex(camera, x, z, halfWidth, low, right, bottom);
    vertices[3] = spriteVertex(camera, x, z, -halfWidth, low, left, bottom);
  }
}

/******************************************************************************/

/* Build one display list for each pose, sharing the same four vertices per strip. */
static void
buildSpriteCommands(Gfx *commands, const u16 *texture)
{
  /* Draw only opaque sprite pixels and use the depth buffer to hide Todde behind furniture. */
  gDPPipeSync(commands++);
  gDPSetRenderMode(commands++, G_RM_AA_ZB_TEX_EDGE, G_RM_AA_ZB_TEX_EDGE2);
  gDPSetCombineMode(commands++, G_CC_DECALRGBA, G_CC_DECALRGBA);
  gDPSetBlendColor(commands++, 0, 0, 0, 128);
  gDPSetAlphaCompare(commands++, G_AC_THRESHOLD);
  gDPSetTextureFilter(commands++, G_TF_BILERP);
  gDPSetTextureConvert(commands++, G_TC_FILT);
  gDPSetTexturePersp(commands++, G_TP_PERSP);
  gDPSetTextureLUT(commands++, G_TT_NONE);
  gDPSetTextureLOD(commands++, G_TL_TILE);
  gSPTexture(commands++, 0xFFFF, 0xFFFF, 0, G_TX_RENDERTILE, G_ON);

  for (unsigned strip = 0; strip < STRIP_COUNT; ++strip) {
    const u16 *pixels = texture + strip * SPRITE_WIDTH * STRIP_HEIGHT;
    gDPPipeSync(commands++);
    gDPLoadTextureBlock(commands++,
                        OS_K0_TO_PHYSICAL(pixels),
                        G_IM_FMT_RGBA,
                        G_IM_SIZ_16b,
                        SPRITE_WIDTH,
                        STRIP_HEIGHT,
                        0,
                        G_TX_CLAMP,
                        G_TX_CLAMP,
                        6,
                        5,
                        G_TX_NOLOD,
                        G_TX_NOLOD);
    gSPVertex(commands++, OS_K0_TO_PHYSICAL(spriteVertices[strip]), 4, 0);
    gSP2Triangles(commands++, 0, 3, 1, 0, 1, 3, 2, 0);
  }

  /* Restore the opaque scene state after drawing the sprite. */
  gDPPipeSync(commands++);
  gDPSetAlphaCompare(commands++, G_AC_NONE);
  gDPSetRenderMode(commands++, G_RM_AA_ZB_OPA_SURF, G_RM_AA_ZB_OPA_SURF2);
  gDPSetCombineMode(commands++, G_CC_SHADE, G_CC_SHADE);
  gSPTexture(commands++, 0, 0, 0, 0, G_OFF);
  gSPEndDisplayList(commands++);
}

void
initTodde(void)
{
  buildSpriteCommands(spriteCommands[0], idleTexture);
  for (unsigned frame = 0; frame < RUN_FRAME_COUNT; ++frame) {
    buildSpriteCommands(spriteCommands[frame + 1], runTexture + frame * SPRITE_WIDTH * SPRITE_HEIGHT);
  }
  for (unsigned frame = 0; frame < SIT_FRAME_COUNT; ++frame) {
    buildSpriteCommands(spriteCommands[SIT_FIRST_FRAME + frame], sitTexture + frame * SPRITE_WIDTH * SPRITE_HEIGHT);
  }
  for (unsigned frame = 0; frame < 2 * RUN_FRAME_COUNT; ++frame) {
    buildSpriteCommands(spriteCommands[FRONT_FIRST_FRAME + frame],
                        directionTexture + frame * SPRITE_WIDTH * SPRITE_HEIGHT);
  }
  for (unsigned frame = 0; frame < 3 * POUNCE_FRAME_COUNT; ++frame) {
    buildSpriteCommands(spriteCommands[POUNCE_FIRST_FRAME + frame],
                        pounceTexture + frame * SPRITE_WIDTH * SPRITE_HEIGHT);
  }
}

/* Return to the original sitting pose at the beginning or end of a round. */
void
resetToddeAnimation(void)
{
  animationFrame = 0;
  runDistance = 0.0F;
  idleSeconds = 0.0F;
  sitProgress = SIT_FRAME_COUNT + 1;
  facing = FACE_RIGHT;
  pounceTime = 0.0F;
}

/* Start a short visual reaction to catching the laser, without interrupting movement. */
void
pounceTodde(void)
{
  pounceTime = POUNCE_FRAME_COUNT * POUNCE_FRAME_TIME;
}

/* Move through the sitting poses in either direction, one pose per SIT_FRAME_TIME seconds.
 * Zero means fully standing and SIT_FRAME_COUNT + 1 means fully seated.
 * Keeping fractional progress allows a change of direction without restarting the transition.
 */
static void
updateSitPose(bool sitting, f32 seconds)
{
  const f32 seated = SIT_FRAME_COUNT + 1;
  const f32 step = seconds / SIT_FRAME_TIME;
  sitProgress += sitting ? step : -step;

  if (sitProgress <= 0.0F) {
    sitProgress = 0.0F;
    animationFrame = STAND_FRAME;
  } else if (sitProgress >= seated) {
    sitProgress = seated;
    animationFrame = 0;
  } else {
    const unsigned pose = (unsigned)sitProgress;
    animationFrame = pose == 0 ? STAND_FRAME : SIT_FIRST_FRAME + pose - 1;
  }
}

/* Face the dominant direction of movement relative to the camera.
 * Keep the previous axis near a diagonal so small changes do not flicker between directions.
 */
static void
updateFacing(f32 right, f32 forward)
{
  const f32 horizontal = right < 0.0F ? -right : right;
  const f32 vertical = forward < 0.0F ? -forward : forward;
  const bool sideways = facing == FACE_LEFT || facing == FACE_RIGHT;
  const f32 bias = sideways ? 0.9F : 1.1F;

  if (horizontal >= vertical * bias) {
    facing = right < 0.0F ? FACE_LEFT : FACE_RIGHT;
  } else {
    facing = forward > 0.0F ? FACE_BACK : FACE_FRONT;
  }
}

/* Advance running poses by distance and sitting poses by elapsed time.
 * Let Todde stand for a moment after stopping, then lower him into the sitting pose.
 */
void
updateToddeAnimation(f32 right, f32 forward, f32 seconds)
{
  pounceTime = pounceTime > seconds ? pounceTime - seconds : 0.0F;

  const f32 distance = sqrtf(right * right + forward * forward);
  if (distance == 0.0F) {
    runDistance = 0.0F;
    if (animationFrame != 0) {
      idleSeconds += seconds;
      updateSitPose(idleSeconds >= SIT_DELAY, seconds);
    }
    return;
  }

  idleSeconds = 0.0F;

  updateFacing(right, forward);

  /* Play the sitting sequence backwards before continuing the running animation. */
  if (sitProgress > 0.0F) {
    updateSitPose(false, seconds);
    return;
  }

  runDistance += distance;
  while (runDistance >= RUN_FRAME_DISTANCE) {
    runDistance -= RUN_FRAME_DISTANCE;
    animationFrame = animationFrame == RUN_FRAME_COUNT ? STAND_FRAME : animationFrame + 1;
  }
}

/* All directions share the same running cycle.
 * The sitting transition still uses the original poses as Todde turns toward the camera.
 */
static unsigned
getSpriteFrame(void)
{
  /* The pounce temporarily takes priority over the normal running or sitting pose. */
  if (pounceTime > 0.0F) {
    unsigned first = POUNCE_FIRST_FRAME;
    if (facing == FACE_FRONT) {
      first += POUNCE_FRAME_COUNT;
    } else if (facing == FACE_BACK) {
      first += 2 * POUNCE_FRAME_COUNT;
    }
    return first + (pounceTime > POUNCE_FRAME_TIME ? 0 : 1);
  }

  if (animationFrame >= STAND_FRAME && animationFrame <= RUN_FRAME_COUNT) {
    if (facing == FACE_FRONT) {
      return FRONT_FIRST_FRAME + animationFrame - STAND_FRAME;
    }
    if (facing == FACE_BACK) {
      return BACK_FIRST_FRAME + animationFrame - STAND_FRAME;
    }
  }

  return animationFrame;
}

/* Draw a soft contact shadow using an octagon of translucent triangles.
 * The center darkens the floor, and the alpha fades to zero at the edges.
 * Depth testing hides the shadow behind furniture without changing the depth buffer.
 */
Gfx *
drawToddeShadow(Gfx *commands, f32 x, f32 z)
{
  static const s16 offsets[8][2] = {
    { -14, -14 }, { 0, -20 }, { 14, -14 }, { 20, 0 }, { 14, 14 }, { 0, 20 }, { -14, 14 }, { -20, 0 },
  };

  shadowVertices[0] = (Vtx) { .v = { .ob = { x, 2, z }, .cn = { 0, 0, 0, 180 } } };
  for (unsigned i = 0; i < 8; ++i) {
    shadowVertices[i + 1] = (Vtx) { .v = {
                                        .ob = { x + offsets[i][0], 2, z + offsets[i][1] },
                                        .cn = { 0, 0, 0, 0 },
                                    } };
  }

  gDPPipeSync(commands++);
  gDPSetRenderMode(commands++, G_RM_AA_ZB_XLU_SURF, G_RM_AA_ZB_XLU_SURF2);
  gSPVertex(commands++, OS_K0_TO_PHYSICAL(shadowVertices), 9, 0);
  gSP2Triangles(commands++, 0, 2, 1, 0, 0, 3, 2, 0);
  gSP2Triangles(commands++, 0, 4, 3, 0, 0, 5, 4, 0);
  gSP2Triangles(commands++, 0, 6, 5, 0, 0, 7, 6, 0);
  gSP2Triangles(commands++, 0, 8, 7, 0, 0, 1, 8, 0);
  gDPPipeSync(commands++);
  gDPSetRenderMode(commands++, G_RM_AA_ZB_OPA_SURF, G_RM_AA_ZB_OPA_SURF2);
  return commands;
}

Gfx *
drawTodde(Gfx *commands, const f32 camera[4][4], f32 x, f32 z)
{
  /* Update the vertices for Todde's current position and reuse the sprite display list. */
  const unsigned frame = getSpriteFrame();
  buildBillboard(camera, x, z, frame != 0 && facing == FACE_LEFT);
  gSPDisplayList(commands++, OS_K0_TO_PHYSICAL(spriteCommands[frame]));
  return commands;
}
