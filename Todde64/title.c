/* Draw the title artwork as horizontal strips using the RDP's texture copy mode. */
#include "title.h"
#include "scene.h"

#define STRIP_HEIGHT 6
#define STRIP_COUNT (SCREEN_HEIGHT / STRIP_HEIGHT)

static const u16 titleTexture[] __attribute__((aligned(8))) = {
#include "assets/title-screen.inc"
};

/* Each strip uses one pipe sync, seven texture-load commands and three rectangle commands. */
static Gfx titleCommands[16 + STRIP_COUNT * 11];

_Static_assert(sizeof(titleTexture) == SCREEN_WIDTH * SCREEN_HEIGHT * sizeof(u16), "Title image must fit the screen");
_Static_assert(SCREEN_HEIGHT % STRIP_HEIGHT == 0, "Title strips must cover the screen");
_Static_assert(SCREEN_WIDTH *STRIP_HEIGHT * sizeof(u16) <= 4096, "Title strip must fit in TMEM");

/******************************************************************************/

/* NOTE: A 320 x 240 RGBA5551 image cannot fit in the RDP's 4 KiB texture memory (TMEM).
 * Load six rows (3840 bytes) at a time and draw each strip at its screen position.
 * Copy mode transfers the texture pixels directly to the color buffer without filtering.
 *
 *   Title image (RDRAM)       TMEM (4 KiB)        Color buffer (RDRAM)
 *   +------------------+      +------------+      +------------------+
 *   | Strip 0 (6 rows) | ---> | One strip  | ---> | Rows   0 -   5   |
 *   | Strip 1          |      +------------+      | Rows   6 -  11   |
 *   | Strip 2          |                          | Rows  12 -  17   |
 *   |       ...        |                          |       ...        |
 *   | Strip 39         |                          | Rows 234 - 239   |
 *   +------------------+                          +------------------+
 *       320 x 240                                     320 x 240
 *
 * Repeat the load and copy for all 40 strips, reusing the same texture memory each time.
 */
void
initTitleScreen(void)
{
  Gfx *commands = titleCommands;
  gDPPipeSync(commands++);
  gDPSetCycleType(commands++, G_CYC_COPY);
  gDPSetRenderMode(commands++, G_RM_NOOP, G_RM_NOOP2);
  gDPSetAlphaCompare(commands++, G_AC_NONE);
  gDPSetTexturePersp(commands++, G_TP_NONE);
  gDPSetTextureFilter(commands++, G_TF_POINT);
  gDPSetTextureLUT(commands++, G_TT_NONE);
  gDPSetTextureLOD(commands++, G_TL_TILE);
  gDPSetTextureConvert(commands++, G_TC_FILT);

  for (int y = 0; y < SCREEN_HEIGHT; y += STRIP_HEIGHT) {
    const u16 *pixels = titleTexture + y * SCREEN_WIDTH;
    gDPPipeSync(commands++);
    gDPLoadTextureTile(commands++,
                       OS_K0_TO_PHYSICAL(pixels),
                       G_IM_FMT_RGBA,
                       G_IM_SIZ_16b,
                       SCREEN_WIDTH,
                       STRIP_HEIGHT,
                       0,
                       0,
                       SCREEN_WIDTH - 1,
                       STRIP_HEIGHT - 1,
                       0,
                       G_TX_CLAMP,
                       G_TX_CLAMP,
                       G_TX_NOMASK,
                       G_TX_NOMASK,
                       G_TX_NOLOD,
                       G_TX_NOLOD);

    /* In copy mode the rectangle's lower-right corner is inclusive.
     * Copy mode processes four pixels at a time horizontally, so dsdx is 4 << 10.
     */
    gSPTextureRectangle(commands++,
                        0,
                        y << 2,
                        (SCREEN_WIDTH - 1) << 2,
                        (y + STRIP_HEIGHT - 1) << 2,
                        G_TX_RENDERTILE,
                        0,
                        0,
                        4 << 10,
                        1 << 10);
  }
  gSPEndDisplayList(commands++);
}

Gfx *
drawTitleScreen(Gfx *commands)
{
  gSPDisplayList(commands++, OS_K0_TO_PHYSICAL(titleCommands));
  return commands;
}
