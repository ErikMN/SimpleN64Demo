/* Start NuSystem and coordinate model rendering and controller updates. */
#include <nusys.h>
#include "game.h"

static bool controllerConnected;

static void onRetrace(u32 pendingTasks);

/* NuSystem starts the application thread here after initializing libultra. */
void
mainproc(void *unused)
{
  (void)unused;

  nuGfxInit();
  controllerConnected = (nuContInit() & 1) != 0;

  osViSetSpecialFeatures(OS_VI_GAMMA_OFF | OS_VI_GAMMA_DITHER_OFF | OS_VI_DIVOT_OFF | OS_VI_DITHER_FILTER_OFF);

  initGame();
  /* NuSystem invokes onRetrace from its graphics thread. */
  nuGfxFuncSet(onRetrace);
  nuGfxDisplayOn();
}

static void
onRetrace(u32 pendingTasks)
{
  /* A rendered frame queues one model task and one console task. With fewer
   * than three pending tasks, the next pair of buffers is safe to reuse.
   */
  if (pendingTasks < 3) {
    makeDL(controllerConnected);
  }

  updateGame();
}
