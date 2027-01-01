/* Start NuSystem and clear the screen for the Todde64 game. */
#include <nusys.h>

#define SCREEN_WIDTH 320
#define SCREEN_HEIGHT 240

/* One display list is enough while the previous graphics tasks are complete. */
static Gfx displayList[16];

static void onRetrace(u32 pendingTasks);

/******************************************************************************/

/* NuSystem starts the application thread after initializing libultra. */
void
mainproc(void *unused)
{
  (void)unused;

  nuGfxInit();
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

  /* Fill the current back buffer with a dark blue-gray color.
   * Fill mode writes two 16-bit pixels per 32-bit word.
   */
  gSPSegment(commands++, 0, 0);
  gDPPipeSync(commands++);
  gDPSetCycleType(commands++, G_CYC_FILL);
  gDPSetScissor(commands++, G_SC_NON_INTERLACE, 0, 0, SCREEN_WIDTH, SCREEN_HEIGHT);
  gDPSetColorImage(commands++, G_IM_FMT_RGBA, G_IM_SIZ_16b, SCREEN_WIDTH, osVirtualToPhysical(nuGfxCfb_ptr));
  gDPSetFillColor(commands++, (color << 16) | color);
  gDPFillRectangle(commands++, 0, 0, SCREEN_WIDTH - 1, SCREEN_HEIGHT - 1);
  gDPFullSync(commands++);
  gSPEndDisplayList(commands++);

  /* Submit the clear task, then draw the console text and present the frame. */
  nuGfxTaskStart(displayList, (u32)(commands - displayList) * sizeof(Gfx), NU_GFX_UCODE_F3DEX, NU_SC_NOSWAPBUFFER);
  nuDebConClear(0);
  nuDebConTextPos(0, 16, 13);
  nuDebConCPuts(0, "TODDE64");
  nuDebConTextPos(0, 14, 15);
  nuDebConCPuts(0, "LASER CHASE");
  nuDebConDisp(NU_SC_SWAPBUFFER);
}
