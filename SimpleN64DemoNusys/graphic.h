/* A definition of outside reference for graphics etc. */
#ifndef _GRAPHIC_H_
#define _GRAPHIC_H_

/* The screen size  */
#define SCREEN_HT 240
#define SCREEN_WD 320

/* Append graphics initialization commands and return the next free entry. */
Gfx *gfxRCPInit(Gfx *commands);
Gfx *gfxClearCfb(Gfx *commands);

#endif /* _GRAPHIC_H_ */
