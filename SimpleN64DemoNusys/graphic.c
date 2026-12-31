/* Set up the graphics state and clear both buffers before drawing a model. */
#include <nusys.h>
#include "graphic.h"

/*
 * Map normalized device coordinates to the 320 x 240 framebuffer.
 * The viewport stores screen coordinates in quarter-pixel units.
 */
static Vp frameViewport = {
  .vp = {
    .vscale = { SCREEN_WD * 2, SCREEN_HT * 2, G_MAXZ / 2, 0 },
    .vtrans = { SCREEN_WD * 2, SCREEN_HT * 2, G_MAXZ / 2, 0 },
  },
};

static Gfx setup_rdpstate[] = {
  gsDPSetRenderMode(G_RM_OPA_SURF, G_RM_OPA_SURF2),
  gsDPSetCombineMode(G_CC_SHADE, G_CC_SHADE),
  gsDPSetScissor(G_SC_NON_INTERLACE, 0, 0, SCREEN_WD, SCREEN_HT),
  gsDPSetColorDither(G_CD_BAYER),
  gsSPEndDisplayList(),
};

static Gfx setup_rspstate[] = {
  gsSPViewport(&frameViewport),
  gsSPClearGeometryMode(0xFFFFFFFF),
  gsSPTexture(0, 0, 0, 0, G_OFF),
  gsSPEndDisplayList(),
};

/* Fill mode writes two 16-bit pixels per 32-bit word. */
#define FILL_PAIR(pixel) (((u32)(pixel) << 16) | (u32)(pixel))

/******************************************************************************/

Gfx *
prepareFrame(Gfx *commands)
{
  /* Segment zero maps display list addresses directly to physical memory. */
  gSPSegment(commands++, 0, 0);
  gSPDisplayList(commands++, OS_K0_TO_PHYSICAL(setup_rspstate));
  gSPDisplayList(commands++, OS_K0_TO_PHYSICAL(setup_rdpstate));

  /* NuSystem provides the depth buffer (nuGfxZBuffer) and the current color buffer (nuGfxCfb_ptr). */
  /* Treat the depth buffer as a color image while filling it with farthest depth. */
  gDPSetDepthImage(commands++, OS_K0_TO_PHYSICAL(nuGfxZBuffer));
  gDPSetCycleType(commands++, G_CYC_FILL);
  gDPSetColorImage(commands++, G_IM_FMT_RGBA, G_IM_SIZ_16b, SCREEN_WD, OS_K0_TO_PHYSICAL(nuGfxZBuffer));
  gDPSetFillColor(commands++, FILL_PAIR(GPACK_ZDZ(G_MAXFBZ, 0)));
  gDPFillRectangle(commands++, 0, 0, SCREEN_WD - 1, SCREEN_HT - 1);

  /* Finish all depth writes before changing the RDP destination. */
  gDPPipeSync(commands++);
  gDPSetColorImage(commands++, G_IM_FMT_RGBA, G_IM_SIZ_16b, SCREEN_WD, osVirtualToPhysical(nuGfxCfb_ptr));
  gDPSetFillColor(commands++, FILL_PAIR(GPACK_RGBA5551(64, 64, 64, 1)));
  gDPFillRectangle(commands++, 0, 0, SCREEN_WD - 1, SCREEN_HT - 1);
  gDPPipeSync(commands++);

  return commands;
}

#undef FILL_PAIR
