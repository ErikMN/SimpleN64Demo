/* Start NuSystem, prepare the framebuffers and render the Todde64 scene. */
#include <nusys.h>

#include "scene.h"

/* One display list is enough while the previous graphics tasks are complete. */
static Gfx displayList[64];

static void onRetrace(u32 pendingTasks);

/******************************************************************************/

/* NuSystem starts the application thread after initializing libultra. */
void
mainproc(void *unused)
{
  (void)unused;

  nuGfxInit();
  initScene();
  nuGfxFuncSet(onRetrace);
  nuGfxDisplayOn();
}

/* NuSystem calls this function at vertical retrace.
 * Wait for both tasks from the previous frame before reusing the display list.
 */
static void
onRetrace(u32 pendingTasks)
{
  if (pendingTasks != 0) {
    return;
  }

  Gfx *commands = displayList;
  const u32 color = GPACK_RGBA5551(32, 40, 56, 1);
  const u32 depth = GPACK_ZDZ(G_MAXFBZ, 0);

  /* Fill mode writes two 16-bit pixels per 32-bit word. */
  gSPSegment(commands++, 0, 0);
  gDPPipeSync(commands++);
  gDPSetCycleType(commands++, G_CYC_FILL);
  gDPSetScissor(commands++, G_SC_NON_INTERLACE, 0, 0, SCREEN_WIDTH, SCREEN_HEIGHT);

  /* Treat the depth buffer as a color image to clear it to the farthest depth. */
  gDPSetDepthImage(commands++, OS_K0_TO_PHYSICAL(nuGfxZBuffer));
  gDPSetColorImage(commands++, G_IM_FMT_RGBA, G_IM_SIZ_16b, SCREEN_WIDTH, OS_K0_TO_PHYSICAL(nuGfxZBuffer));
  gDPSetFillColor(commands++, (depth << 16) | depth);
  gDPFillRectangle(commands++, 0, 0, SCREEN_WIDTH - 1, SCREEN_HEIGHT - 1);
  gDPPipeSync(commands++);

  /* Clear the current back buffer before drawing the scene. */
  gDPSetColorImage(commands++, G_IM_FMT_RGBA, G_IM_SIZ_16b, SCREEN_WIDTH, osVirtualToPhysical(nuGfxCfb_ptr));
  gDPSetFillColor(commands++, (color << 16) | color);
  gDPFillRectangle(commands++, 0, 0, SCREEN_WIDTH - 1, SCREEN_HEIGHT - 1);
  gDPPipeSync(commands++);

  commands = drawScene(commands);
  gDPFullSync(commands++);
  gSPEndDisplayList(commands++);

  /* Submit the scene, then draw the console text and present the frame. */
  nuGfxTaskStart(displayList, (u32)(commands - displayList) * sizeof(Gfx), NU_GFX_UCODE_F3DEX2, NU_SC_NOSWAPBUFFER);
  nuDebConClear(0);
  nuDebConTextPos(0, 16, 2);
  nuDebConCPuts(0, "TODDE64");
  nuDebConTextPos(0, 14, 3);
  nuDebConCPuts(0, "LASER CHASE");
  nuDebConDisp(NU_SC_SWAPBUFFER);
}
