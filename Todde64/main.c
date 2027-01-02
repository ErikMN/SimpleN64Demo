/* Start NuSystem, read the controller and render the Todde64 scene. */
#include <nusys.h>

#include "scene.h"
#include "hud.h"

/* One display list is enough while the previous graphics tasks are complete. */
static Gfx displayList[64];
static OSTime lastRetrace;
static u16 previousButtons;

static void onRetrace(u32 pendingTasks);

/******************************************************************************/

/* NuSystem starts the application thread after initializing libultra. */
void
mainproc(void *unused)
{
  (void)unused;

  nuGfxInit();
  nuGfxSwapCfbFuncSet(presentHud);
  nuContInit();
  initScene();
  lastRetrace = osGetTime();
  nuGfxFuncSet(onRetrace);
  nuGfxDisplayOn();
}

/* NuSystem calls this function at vertical retrace.
 * Wait for the previous frame to finish before reusing the display list.
 */
static void
onRetrace(u32 pendingTasks)
{
  /* Update movement even when the previous frame is still rendering.
   * Use elapsed time rather than assuming a fixed number of retraces per second.
   */
  const OSTime now = osGetTime();
  const u64 elapsed = OS_CYCLES_TO_USEC(now - lastRetrace);
  lastRetrace = now;

  OSContPad pad;
  nuContDataGet(&pad, 0);
  const u16 buttons = pad.errno == 0 ? pad.button : 0;
  const u16 pressed = buttons & ~previousButtons;
  previousButtons = buttons;

  if ((pressed & U_CBUTTONS) && getRoundState() != ROUND_READY) {
    cycleCamera();
  }

  /* Start only on a new button press, not while the button is held down. */
  if ((pressed & START_BUTTON) && getRoundState() != ROUND_PLAYING) {
    startRound();
  } else if (buttons & (U_JPAD | D_JPAD | L_JPAD | R_JPAD)) {
    /* Treat the D-pad as full analog stick input to share movement and collision handling. */
    const s8 x = (buttons & R_JPAD ? 64 : 0) - (buttons & L_JPAD ? 64 : 0);
    const s8 y = (buttons & U_JPAD ? 64 : 0) - (buttons & D_JPAD ? 64 : 0);
    updateScene(x, y, elapsed);
  } else if (pad.errno == 0) {
    updateScene(pad.stick_x, pad.stick_y, elapsed);
  } else {
    updateScene(0, 0, elapsed);
  }

  /* Only change graphics data once the previous graphics task has finished. */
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

  /* Keep the 3D scene out of the HUD text areas, even when the camera zooms in. */
  const RoundState state = getRoundState();
  const u32 sceneTop = state == ROUND_READY ? 52 : 44;
  const u32 sceneBottom = state == ROUND_PLAYING ? SCREEN_HEIGHT : SCREEN_HEIGHT - 32;
  gDPSetScissor(commands++, G_SC_NON_INTERLACE, 0, sceneTop, SCREEN_WIDTH, sceneBottom);
  commands = drawScene(commands);

  gDPFullSync(commands++);
  gSPEndDisplayList(commands++);

  /* The swap callback adds the HUD to the finished scene before presenting it. */
  prepareHud();
  nuGfxTaskStart(displayList, (u32)(commands - displayList) * sizeof(Gfx), NU_GFX_UCODE_F3DEX2, NU_SC_SWAPBUFFER);
}
