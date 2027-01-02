/* Prepare and present the game's bitmap HUD. */
#ifndef TODDE64_HUD_H
#define TODDE64_HUD_H

#include <ultra64.h>

typedef enum {
  PAUSE_RESUME,
  PAUSE_HELP,
  PAUSE_QUIT,
  PAUSE_HELP_SCREEN,
} PauseMenu;

Gfx *drawPausePanel(Gfx *commands, PauseMenu menu);
void prepareHud(PauseMenu menu);
void presentHud(void *gfxTask);

#endif
