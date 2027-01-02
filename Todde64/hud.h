/* Prepare and present the game's bitmap HUD. */
#ifndef TODDE64_HUD_H
#define TODDE64_HUD_H

#include <stdbool.h>
#include <ultra64.h>

Gfx *drawPausePanel(Gfx *commands);
void prepareHud(bool quitSelected);
void presentHud(void *gfxTask);

#endif
