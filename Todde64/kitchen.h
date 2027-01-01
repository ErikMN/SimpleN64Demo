/* Static 3D kitchen furniture and its display list. */
#ifndef TODDE64_KITCHEN_H
#define TODDE64_KITCHEN_H

#include <stdbool.h>
#include <ultra64.h>

void initKitchen(void);
bool kitchenBlocks(f32 x, f32 z, f32 radius, f32 height);
Gfx *drawKitchen(Gfx *commands);

#endif
