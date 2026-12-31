#ifndef SIMPLE_N64_DEMO_HUD_H
#define SIMPLE_N64_DEMO_HUD_H

#include <PR/ultratypes.h>

typedef struct {
  float x, y, z;
  float roll, pitch, angle;
  const char *notice;
  u16 buttons;
  int connected;
} HudState;

void drawHud(u16 *framebuffer, const HudState *state);

#endif
