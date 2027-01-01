/* The camera and 3D kitchen geometry rendered by Todde64. */
#ifndef TODDE64_SCENE_H
#define TODDE64_SCENE_H

#include <ultra64.h>

#define SCREEN_WIDTH 320
#define SCREEN_HEIGHT 240

void initScene(void);
void updateScene(s8 stickX, s8 stickY, f32 seconds);

/* Append the scene commands and return the next free display list entry. */
Gfx *drawScene(Gfx *commands);

#endif
