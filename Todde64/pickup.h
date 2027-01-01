/* A rotating fish treat that can be collected once per round. */
#ifndef TODDE64_PICKUP_H
#define TODDE64_PICKUP_H

#include <stdbool.h>
#include <ultra64.h>

void initPickup(void);
void updatePickup(f32 seconds, u32 elapsed, f32 x, f32 z);
bool collectPickup(f32 x, f32 z);
Gfx *drawPickup(Gfx *commands);

#endif
