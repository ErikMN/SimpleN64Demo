/* Start NuSystem, read the controller and render the Todde64 scene. */
#include <stdbool.h>
#include <nusys.h>

#include "scene.h"
#include "hud.h"
#include "sound.h"
#include "title.h"

/* One display list is enough while the previous graphics tasks are complete. */
static Gfx displayList[64];
static OSTime lastRetrace;
static u16 previousButtons;
static PauseMenu pauseMenu;
static int previousMenuDirection;

static void onRetrace(u32 pendingTasks);

/******************************************************************************/

/* NuSystem starts the application thread after initializing libultra. */
void
mainproc(void *unused)
{
  (void)unused;

  nuGfxInit();

  /* NOTE: NuSystem defaults to NTSC even on a PAL console.
   * Select the PAL video mode and restore the filters reset by osViSetMode().
   */
  if (osTvType == OS_TV_PAL) {
    osViSetMode(&osViModeTable[OS_VI_PAL_LAN1]);
    osViSetSpecialFeatures(OS_VI_DITHER_FILTER_ON | OS_VI_GAMMA_OFF | OS_VI_GAMMA_DITHER_OFF | OS_VI_DIVOT_ON);
  }

  nuGfxSwapCfbFuncSet(presentHud);
  nuContInit();
  initSound();
  initScene();
  initTitleScreen();
  lastRetrace = osGetTime();
  nuGfxFuncSet(onRetrace);
  nuGfxDisplayOn();
}

/* Use either the D-pad or analog stick to move one step through the menu.
 * Require a new direction so holding a button or stick cannot skip an option.
 */
static void
updatePauseMenu(u16 pressed, s8 y)
{
  const int direction = y > 32 ? -1 : y < -32 ? 1 : 0;
  const bool moved = direction != previousMenuDirection;
  previousMenuDirection = direction;

  if (pressed & START_BUTTON) {
    resumeRound();
    return;
  }

  if (pauseMenu == PAUSE_HELP_SCREEN) {
    if (pressed & B_BUTTON) {
      pauseMenu = PAUSE_HELP;
    }
    return;
  }

  if (moved && direction < 0 && pauseMenu > PAUSE_RESUME) {
    --pauseMenu;
  } else if (moved && direction > 0 && pauseMenu < PAUSE_QUIT) {
    ++pauseMenu;
  }

  if (pressed & A_BUTTON) {
    if (pauseMenu == PAUSE_RESUME) {
      resumeRound();
    } else if (pauseMenu == PAUSE_HELP) {
      pauseMenu = PAUSE_HELP_SCREEN;
    } else {
      returnToTitle();
    }
  }
}

/* Read the controller and let the current round state determine what the controls do. */
static void
updateControls(u64 elapsed)
{
  OSContPad pad;
  nuContDataGet(&pad, 0);
  const u16 buttons = pad.errno == 0 ? pad.button : 0;
  const u16 pressed = buttons & ~previousButtons;
  previousButtons = buttons;

  s8 x = 0;
  s8 y = 0;
  if (buttons & (U_JPAD | D_JPAD | L_JPAD | R_JPAD)) {
    /* Treat the D-pad as full analog stick input. */
    x = (buttons & R_JPAD ? 64 : 0) - (buttons & L_JPAD ? 64 : 0);
    y = (buttons & U_JPAD ? 64 : 0) - (buttons & D_JPAD ? 64 : 0);
  } else if (pad.errno == 0) {
    x = pad.stick_x;
    y = pad.stick_y;
  }

  const RoundState state = getRoundState();
  if (state == ROUND_PAUSED) {
    updatePauseMenu(pressed, y);
    return;
  }

  /* Change the round state only on a new button press. */
  if (pressed & START_BUTTON) {
    if (state == ROUND_PLAYING) {
      /* Account for the final active retrace before deciding whether the round can be paused. */
      updateScene(x, y, elapsed);
      if (getRoundState() == ROUND_PLAYING) {
        pauseMenu = PAUSE_RESUME;
        previousMenuDirection = y > 32 ? -1 : y < -32 ? 1 : 0;
        pauseRound();
      }
    } else {
      startRound();
    }
    return;
  }

  if ((pressed & U_CBUTTONS) && state != ROUND_READY) {
    cycleCamera();
  }
  updateScene(x, y, elapsed);
}

/* NuSystem calls this function at vertical retrace.
 * Wait for the previous frame to finish before reusing the display list.
 */
static void
onRetrace(u32 pendingTasks)
{
  /* Keep tracking elapsed time while paused or while the previous frame is rendering.
   * Time spent in the pause menu must not count toward the round when it resumes.
   */
  const OSTime now = osGetTime();
  const u64 elapsed = OS_CYCLES_TO_USEC(now - lastRetrace);
  lastRetrace = now;
  updateControls(elapsed);
  updateSound(getRoundState() == ROUND_OVER);

  /* Only change graphics data once the previous graphics task has finished. */
  if (pendingTasks != 0) {
    return;
  }

  Gfx *commands = displayList;
  const RoundState state = getRoundState();
  gSPSegment(commands++, 0, 0);
  gDPPipeSync(commands++);
  gDPSetScissor(commands++, G_SC_NON_INTERLACE, 0, 0, SCREEN_WIDTH, SCREEN_HEIGHT);

  if (state == ROUND_READY) {
    /* The title covers the entire color buffer, so no room or depth buffer is needed. */
    gDPSetColorImage(commands++, G_IM_FMT_RGBA, G_IM_SIZ_16b, SCREEN_WIDTH, osVirtualToPhysical(nuGfxCfb_ptr));
    commands = drawTitleScreen(commands);
  } else {
    const u32 color = GPACK_RGBA5551(32, 40, 56, 1);
    const u32 depth = GPACK_ZDZ(G_MAXFBZ, 0);

    /* Fill mode writes two 16-bit pixels per 32-bit word. */
    gDPSetCycleType(commands++, G_CYC_FILL);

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
    const u32 sceneBottom = state == ROUND_OVER ? SCREEN_HEIGHT - 32 : SCREEN_HEIGHT;
    gDPSetScissor(commands++, G_SC_NON_INTERLACE, 0, 44, SCREEN_WIDTH, sceneBottom);
    commands = drawScene(commands);
    if (state == ROUND_PAUSED) {
      commands = drawPausePanel(commands, pauseMenu);
    }
  }

  gDPFullSync(commands++);
  gSPEndDisplayList(commands++);

  /* The swap callback adds the HUD to the finished scene before presenting it. */
  prepareHud(pauseMenu);
  nuGfxTaskStart(displayList, (u32)(commands - displayList) * sizeof(Gfx), NU_GFX_UCODE_F3DEX2, NU_SC_SWAPBUFFER);
}
