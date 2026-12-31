/* Graphics data for the rotating cube and square. */
#include <ultra64.h>
#include "static.h"

/*
 * Map normalized device coordinates to the 320 x 240 framebuffer.
 * The viewport stores screen coordinates in quarter-pixel units.
 */
static Vp frame_viewport = {
  .vp = {
    .vscale = { SCREEN_WD * 2, SCREEN_HT * 2, G_MAXZ / 2, 0 },
    .vtrans = { SCREEN_WD * 2, SCREEN_HT * 2, G_MAXZ / 2, 0 },
  },
};

/* Fill mode writes two 16-bit pixels per 32-bit word. */
#define FILL_PAIR(pixel) (((u32)(pixel) << 16) | (u32)(pixel))

/*
 * Prepare one frame before drawing the model.
 * The caller maps CFB_SEGMENT to the back buffer, so the same display list works for either buffer.
 */
Gfx prepare_frame_dl[] = {
  gsSPViewport(&frame_viewport),
  gsSPLoadGeometryMode(G_SHADE | G_SHADING_SMOOTH),
  gsSPTexture(0, 0, 0, 0, G_OFF),

  gsDPPipeSync(),
  gsDPPipelineMode(G_PM_1PRIMITIVE),
  gsDPSetScissor(G_SC_NON_INTERLACE, 0, 0, SCREEN_WD, SCREEN_HT),
  gsDPSetCycleType(G_CYC_FILL),
  gsDPSetRenderMode(G_RM_OPA_SURF, G_RM_OPA_SURF2),

  /* Treat the depth buffer as a color image while filling it with farthest depth. */
  gsDPSetDepthImage(OS_K0_TO_PHYSICAL(zbuffer)),
  gsDPSetColorImage(G_IM_FMT_RGBA, G_IM_SIZ_16b, SCREEN_WD, OS_K0_TO_PHYSICAL(zbuffer)),
  gsDPSetFillColor(FILL_PAIR(GPACK_ZDZ(G_MAXFBZ, 0))),
  gsDPFillRectangle(0, 0, SCREEN_WD - 1, SCREEN_HT - 1),

  /* Finish all depth writes before changing the RDP's destination. */
  gsDPPipeSync(),
  gsDPSetColorImage(G_IM_FMT_RGBA, G_IM_SIZ_16b, SCREEN_WD, rsp_cfb),
  gsDPSetFillColor(FILL_PAIR(GPACK_RGBA5551(64, 64, 64, 1))),
  gsDPFillRectangle(0, 0, SCREEN_WD - 1, SCREEN_HT - 1),

  /* Return to polygon rendering after the color buffer is cleared. */
  gsDPPipeSync(),
  gsDPSetCycleType(G_CYC_1CYCLE),
  gsDPSetCombineMode(G_CC_SHADE, G_CC_SHADE),
  gsDPSetAlphaCompare(G_AC_NONE),
  gsDPSetCombineKey(G_CK_NONE),
  gsDPSetColorDither(G_CD_DISABLE),
  gsDPSetTexturePersp(G_TP_PERSP),
  gsDPSetTextureLOD(G_TL_TILE),
  gsDPSetTextureDetail(G_TD_CLAMP),
  gsDPSetTextureLUT(G_TT_NONE),
  gsDPSetTextureFilter(G_TF_BILERP),
  gsDPSetTextureConvert(G_TC_FILT),
  gsSPEndDisplayList(),
};

#undef FILL_PAIR

/******************************************************************************/

/*
 * Vertex layout: position (x, y, z), flag, texture coordinates (s, t), RGBA.
 * Positions are signed 16-bit integers and texture coordinates are s10.5 fixed point.
 * These untextured models use zero texture coordinates and an unused vertex flag.
 * Each color component and alpha is an unsigned byte (0-255).
 * Gouraud shading interpolates vertex colors across each triangle.
 */
/* clang-format off */
static const Vtx square_vertices[] = {
  { .v = { { -64,  64,  -5 }, 0, { 0, 0 }, { 0x00, 0xff, 0x00, 0xff } } }, /* 0 */
  { .v = { {  64,  64,  -5 }, 0, { 0, 0 }, { 0x00, 0x00, 0x00, 0xff } } }, /* 1 */
  { .v = { {  64, -64,  -5 }, 0, { 0, 0 }, { 0x00, 0x00, 0xff, 0xff } } }, /* 2 */
  { .v = { { -64, -64,  -5 }, 0, { 0, 0 }, { 0xff, 0x00, 0x00, 0xff } } }, /* 3 */
};
/* clang-format on */

Gfx square_dl[] = {
  /* Draw a smooth-shaded, antialiased square using one RDP cycle per pixel. */
  gsDPPipeSync(),
  gsDPSetCycleType(G_CYC_1CYCLE),
  gsDPSetRenderMode(G_RM_AA_OPA_SURF, G_RM_AA_OPA_SURF2),
  gsSPSetGeometryMode(G_SHADE | G_SHADING_SMOOTH),
  gsSPVertex(square_vertices, 4, 0),
  /* Two triangles form the square.
   * A zero flag preserves their vertex order.
   */
  gsSP1Triangle(0, 1, 2, 0),
  gsSP1Triangle(0, 2, 3, 0),
  gsSPEndDisplayList(),
};

/******************************************************************************/

/*
 * The cube is 100 units wide, high and deep.
 * The diagram shows the (x, y) coordinates and vertex indices of both faces.
 * Connecting corresponding corners on the two faces forms the remaining four faces.
 *
 *           Front (z = 0)                    Back (z = 100)
 *
 *   A1 (0)             B1 (1)        A2 (4)             B2 (5)
 *   (-50, 50)          (50, 50)      (-50, 50)          (50, 50)
 *       +------------------+             +------------------+
 *       |                  |             |                  |
 *       |                  |             |                  |
 *       +------------------+             +------------------+
 *   (-50, -50)         (50, -50)     (-50, -50)         (50, -50)
 *   D1 (3)             C1 (2)        D2 (7)             C2 (6)
 */
/* clang-format off */
static const Vtx cube_vertices[] = {
  /* Front face: */
  { .v = { { -50,  50,   0 }, 0, { 0, 0 }, { 0x00, 0xff, 0x00, 0xff } } }, /* 0 A1 */
  { .v = { {  50,  50,   0 }, 0, { 0, 0 }, { 0xff, 0x00, 0x00, 0xff } } }, /* 1 B1 */
  { .v = { {  50, -50,   0 }, 0, { 0, 0 }, { 0x00, 0x00, 0xff, 0xff } } }, /* 2 C1 */
  { .v = { { -50, -50,   0 }, 0, { 0, 0 }, { 0xff, 0x00, 0x00, 0xff } } }, /* 3 D1 */
  /* Back face: */
  { .v = { { -50,  50, 100 }, 0, { 0, 0 }, { 0x00, 0xff, 0x00, 0xff } } }, /* 4 A2 */
  { .v = { {  50,  50, 100 }, 0, { 0, 0 }, { 0xff, 0x00, 0x00, 0xff } } }, /* 5 B2 */
  { .v = { {  50, -50, 100 }, 0, { 0, 0 }, { 0x00, 0x00, 0xff, 0xff } } }, /* 6 C2 */
  { .v = { { -50, -50, 100 }, 0, { 0, 0 }, { 0xff, 0x00, 0x00, 0xff } } }, /* 7 D2 */
};
/* clang-format on */

/* Draw the cube with smooth shading, antialiasing and depth testing. */
Gfx cube_dl[] = {
  gsDPPipeSync(),
  gsDPSetCycleType(G_CYC_1CYCLE),
  gsDPSetRenderMode(G_RM_AA_ZB_OPA_SURF, G_RM_AA_ZB_OPA_SURF2),
  gsSPSetGeometryMode(G_ZBUFFER | G_SHADE | G_SHADING_SMOOTH),

  gsSPVertex(cube_vertices, 8, 0),

  /* Each face consists of two triangles, with zero flags preserving vertex order. */
  /* Front */
  gsSP2Triangles(0, 1, 2, 0, 0, 3, 2, 0), /* A1, B1, C1 + A1, D1, C1 */
  /* Back */
  gsSP2Triangles(4, 5, 6, 0, 4, 7, 6, 0), /* A2, B2, C2 + A2, D2, C2 */

  /* Left */
  gsSP2Triangles(0, 4, 7, 0, 0, 3, 7, 0), /* A1, A2, D2 + A1, D1, D2 */
  /* Right */
  gsSP2Triangles(1, 5, 6, 0, 1, 2, 6, 0), /* B1, B2, C2 + B1, C1, C2 */

  /* Top */
  gsSP2Triangles(4, 5, 1, 0, 4, 0, 1, 0), /* A2, B2, B1 + A2, A1, B1 */
  /* Bottom */
  gsSP2Triangles(7, 6, 2, 0, 7, 3, 2, 0), /* D2, C2, C1 + D2, D1, C1 */

  gsSPEndDisplayList(),
};
