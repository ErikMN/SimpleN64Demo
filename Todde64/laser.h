/* Move the laser dot along the floor and draw it in the 3D scene. */
#ifndef TODDE64_LASER_H
#define TODDE64_LASER_H

#include <ultra64.h>

void initLaser(void);
void updateLaser(f32 seconds);
Gfx *drawLaser(Gfx *commands);

#endif
