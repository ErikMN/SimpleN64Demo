/* Todde's sprite and its display list. */
#ifndef TODDE64_TODDE_H
#define TODDE64_TODDE_H

#include <ultra64.h>

void initTodde(void);
Gfx *drawTodde(Gfx *commands, const f32 camera[4][4], f32 x, f32 z);

#endif
