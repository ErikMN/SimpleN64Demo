/* Render Todde as a transparent, camera-facing sprite inside the 3D scene. */
#include "todde.h"

#define SPRITE_WIDTH 64
#define SPRITE_HEIGHT 64
#define STRIP_HEIGHT 32
#define STRIP_COUNT (SPRITE_HEIGHT / STRIP_HEIGHT)

/* The size of Todde in world centimeters. */
#define TODDE_SIZE 75.0F

/* The entire sprite needs 8 KiB, so load it into the RDP in two 4 KiB strips. */
static const u16 idleTexture[] __attribute__((aligned(8))) = {
#include "assets/todde-idle.inc"
};

_Static_assert(sizeof(idleTexture) == SPRITE_WIDTH * SPRITE_HEIGHT * sizeof(u16),
               "Todde texture dimensions do not match its pixel data");

static Vtx spriteVertices[STRIP_COUNT][4];
static Gfx spriteCommands[48];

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
buildBillboard(const f32 camera[4][4], f32 x, f32 z)
{
  const f32 halfWidth = TODDE_SIZE / 2.0F;
  const s16 right = (SPRITE_WIDTH - 1) * 32;
  const s16 bottom = (STRIP_HEIGHT - 1) * 32;

  for (unsigned strip = 0; strip < STRIP_COUNT; ++strip) {
    const f32 top = TODDE_SIZE * (STRIP_COUNT - strip) / STRIP_COUNT;
    const f32 low = TODDE_SIZE * (STRIP_COUNT - strip - 1) / STRIP_COUNT;
    Vtx *vertices = spriteVertices[strip];

    vertices[0] = spriteVertex(camera, x, z, -halfWidth, top, 0, 0);
    vertices[1] = spriteVertex(camera, x, z, halfWidth, top, right, 0);
    vertices[2] = spriteVertex(camera, x, z, halfWidth, low, right, bottom);
    vertices[3] = spriteVertex(camera, x, z, -halfWidth, low, 0, bottom);
  }
}

/******************************************************************************/

void
initTodde(void)
{
  Gfx *commands = spriteCommands;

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
    const u16 *pixels = idleTexture + strip * SPRITE_WIDTH * STRIP_HEIGHT;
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

Gfx *
drawTodde(Gfx *commands, const f32 camera[4][4], f32 x, f32 z)
{
  /* Update the vertices for Todde's current position and reuse the sprite display list. */
  buildBillboard(camera, x, z);
  gSPDisplayList(commands++, OS_K0_TO_PHYSICAL(spriteCommands));
  return commands;
}
