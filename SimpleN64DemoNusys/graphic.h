/* Framebuffer dimensions and graphics preparation for the NuSystem demo. */
#ifndef SIMPLE_N64_DEMO_NUSYS_GRAPHIC_H
#define SIMPLE_N64_DEMO_NUSYS_GRAPHIC_H

#include <ultra64.h>

#define SCREEN_HT 240
#define SCREEN_WD 320

/* Append graphics setup and buffer clear commands, then return the next free entry. */
Gfx *prepareFrame(Gfx *commands);

#endif /* SIMPLE_N64_DEMO_NUSYS_GRAPHIC_H */
