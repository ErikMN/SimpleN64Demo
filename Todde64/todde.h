/* Todde's sprite animation and display lists. */
#ifndef TODDE64_TODDE_H
#define TODDE64_TODDE_H

#include <ultra64.h>

void initTodde(void);
void resetToddeAnimation(void);
void pounceTodde(void);
void updateToddeAnimation(f32 right, f32 forward, f32 seconds);
Gfx *drawToddeShadow(Gfx *commands, f32 x, f32 z);
Gfx *drawTodde(Gfx *commands, const f32 camera[4][4], f32 x, f32 z);

#endif
