/* Draw the game HUD with a small bitmap font on the completed color buffer. */
#include <nusys.h>
#include "hud.h"
#include "scene.h"

#define CELL_SIZE 8
#define GLYPH_WIDTH 5
#define GLYPH_HEIGHT 7
#define TEXT_WHITE GPACK_RGBA5551(255, 255, 255, 1)
#define TEXT_GOLD GPACK_RGBA5551(255, 216, 80, 1)
#define TEXT_CYAN GPACK_RGBA5551(100, 235, 255, 1)

/* Each byte describes one row of a glyph.
 * Unused characters are blank.
 */
/* clang-format off */
static const u8 glyphs[128][GLYPH_HEIGHT] = {
  ['!'] = { 0x04, 0x04, 0x04, 0x04, 0x04, 0x00, 0x04 },
  ['-'] = { 0x00, 0x00, 0x00, 0x0e, 0x00, 0x00, 0x00 },
  ['.'] = { 0x00, 0x00, 0x00, 0x00, 0x00, 0x06, 0x06 },
  ['0'] = { 0x0e, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0e },
  ['1'] = { 0x04, 0x0c, 0x04, 0x04, 0x04, 0x04, 0x0e },
  ['2'] = { 0x0e, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1f },
  ['3'] = { 0x1e, 0x01, 0x01, 0x0e, 0x01, 0x01, 0x1e },
  ['4'] = { 0x02, 0x06, 0x0a, 0x12, 0x1f, 0x02, 0x02 },
  ['5'] = { 0x1f, 0x10, 0x10, 0x1e, 0x01, 0x01, 0x1e },
  ['6'] = { 0x0e, 0x10, 0x10, 0x1e, 0x11, 0x11, 0x0e },
  ['7'] = { 0x1f, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08 },
  ['8'] = { 0x0e, 0x11, 0x11, 0x0e, 0x11, 0x11, 0x0e },
  ['9'] = { 0x0e, 0x11, 0x11, 0x0f, 0x01, 0x01, 0x0e },
  ['='] = { 0x00, 0x00, 0x1f, 0x00, 0x1f, 0x00, 0x00 },
  ['>'] = { 0x10, 0x08, 0x04, 0x02, 0x04, 0x08, 0x10 },
  ['A'] = { 0x0e, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11 },
  ['B'] = { 0x1e, 0x11, 0x11, 0x1e, 0x11, 0x11, 0x1e },
  ['C'] = { 0x0e, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0e },
  ['D'] = { 0x1e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1e },
  ['E'] = { 0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x1f },
  ['F'] = { 0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x10 },
  ['G'] = { 0x0e, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0f },
  ['H'] = { 0x11, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11 },
  ['I'] = { 0x0e, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0e },
  ['J'] = { 0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0c },
  ['K'] = { 0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11 },
  ['L'] = { 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1f },
  ['M'] = { 0x11, 0x1b, 0x15, 0x15, 0x11, 0x11, 0x11 },
  ['N'] = { 0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11 },
  ['O'] = { 0x0e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e },
  ['P'] = { 0x1e, 0x11, 0x11, 0x1e, 0x10, 0x10, 0x10 },
  ['Q'] = { 0x0e, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0d },
  ['R'] = { 0x1e, 0x11, 0x11, 0x1e, 0x14, 0x12, 0x11 },
  ['S'] = { 0x0f, 0x10, 0x10, 0x0e, 0x01, 0x01, 0x1e },
  ['T'] = { 0x1f, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04 },
  ['U'] = { 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e },
  ['V'] = { 0x11, 0x11, 0x11, 0x11, 0x11, 0x0a, 0x04 },
  ['W'] = { 0x11, 0x11, 0x11, 0x15, 0x15, 0x1b, 0x11 },
  ['X'] = { 0x11, 0x11, 0x0a, 0x04, 0x0a, 0x11, 0x11 },
  ['Y'] = { 0x11, 0x11, 0x0a, 0x04, 0x04, 0x04, 0x04 },
  ['Z'] = { 0x1f, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1f },
  ['_'] = { 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1f },
};
/* clang-format on */

static char scoreText[17];
static char bestText[16];
static char timeText[16];
static RoundState hudRoundState;
static bool hudNewRecord;
static bool hudTitlePrompt;
static PauseMenu hudPauseMenu;

/******************************************************************************/

/* The five low bits of each glyph row represent pixels from left to right. */
static void
drawGlyphRow(volatile u16 *pixels, u8 bits, int scale, u16 color)
{
  for (int dx = 0; dx < GLYPH_WIDTH; ++dx) {
    if (bits & (1 << (GLYPH_WIDTH - 1 - dx))) {
      for (int i = 0; i < scale; ++i) {
        pixels[dx * scale + i] = color;
      }
    }
  }
}

/* Draw text at pixel coordinates, enlarging each bitmap pixel into a square when needed. */
static void
drawText(volatile u16 *pixels, int x, int y, int scale, const char *text, u16 color)
{
  for (; *text && x + GLYPH_WIDTH * scale <= SCREEN_WIDTH; ++text, x += CELL_SIZE * scale) {
    const u8 *glyph = glyphs[(u8)*text & 0x7f];
    for (int dy = 0; dy < GLYPH_HEIGHT; ++dy) {
      for (int i = 0; i < scale; ++i) {
        drawGlyphRow(pixels + (y + dy * scale + i) * SCREEN_WIDTH + x, glyph[dy], scale, color);
      }
    }
  }
}

/* Draw the blinking start prompt over the title artwork. */
static void
drawTitle(volatile u16 *pixels)
{
  if (hudTitlePrompt) {
    drawText(pixels, 75, 214, 2, "PRESS START", TEXT_CYAN);
  }
}

/* Keep the scores and timer visible during gameplay and after the round ends. */
static void
drawGameHud(volatile u16 *pixels)
{
  drawText(pixels, 128, 16, 1, "TODDE64", TEXT_GOLD);
  drawText(pixels, 112, 24, 1, "LASER CHASE", TEXT_WHITE);
  drawText(pixels, 16, 32, 1, scoreText, TEXT_CYAN);
  drawText(pixels, 126, 32, 1, bestText, TEXT_WHITE);
  drawText(pixels, 232, 32, 1, timeText, TEXT_GOLD);

  if (hudRoundState == ROUND_OVER) {
    if (hudNewRecord) {
      drawText(pixels, 66, 208, 1, "ROUND OVER - NEW RECORD!", TEXT_GOLD);
    } else {
      drawText(pixels, 120, 208, 1, "ROUND OVER", TEXT_WHITE);
    }
    drawText(pixels, 104, 216, 1, "PRESS START", TEXT_GOLD);
  }
}

/* Draw the menu background with the RDP after rendering the room. */
Gfx *
drawPausePanel(Gfx *commands, PauseMenu menu)
{
  const u32 color = GPACK_RGBA5551(24, 32, 48, 1);
  gDPPipeSync(commands++);
  gDPSetCycleType(commands++, G_CYC_FILL);
  gDPSetRenderMode(commands++, G_RM_NOOP, G_RM_NOOP2);
  gDPSetFillColor(commands++, (color << 16) | color);
  if (menu == PAUSE_HELP_SCREEN) {
    gDPFillRectangle(commands++, 16, 52, 303, 223);
  } else {
    gDPFillRectangle(commands++, 52, 64, 267, 176);
  }
  return commands;
}

/* Draw menu text over the panel and indicate the selected option. */
static void
drawPauseMenu(volatile u16 *pixels)
{
  drawText(pixels, 115, 73, 2, "PAUSED", TEXT_CYAN);
  drawText(pixels, 92, 96, 2, "RESUME", hudPauseMenu == PAUSE_RESUME ? TEXT_GOLD : TEXT_WHITE);
  drawText(pixels, 92, 122, 2, "HOW TO PLAY", hudPauseMenu == PAUSE_HELP ? TEXT_GOLD : TEXT_WHITE);
  drawText(pixels, 92, 148, 2, "QUIT", hudPauseMenu == PAUSE_QUIT ? TEXT_GOLD : TEXT_WHITE);
  drawText(pixels, 68, 96 + hudPauseMenu * 26, 2, ">", TEXT_GOLD);
}

/* The round remains paused while the player reads the controls and objectives. */
static void
drawHelp(volatile u16 *pixels)
{
  drawText(pixels, 75, 60, 2, "HOW TO PLAY", TEXT_CYAN);
  drawText(pixels, 51, 84, 2, "STICK OR D-PAD", TEXT_WHITE);
  drawText(pixels, 67, 104, 2, "C-UP TO ZOOM", TEXT_WHITE);
  drawText(pixels, 43, 126, 2, "30 SECOND ROUND", TEXT_WHITE);
  drawText(pixels, 35, 146, 2, "LASER 100 POINTS", TEXT_GOLD);
  drawText(pixels, 43, 166, 2, "FISH 200 POINTS", TEXT_GOLD);
  drawText(pixels, 115, 196, 2, "B BACK", TEXT_CYAN);
}

/* Snapshot the HUD before submitting its scene so it always matches the rendered frame. */
void
prepareHud(PauseMenu menu)
{
  sprintf(scoreText, "SCORE %04u", getScore());
  sprintf(bestText, "BEST %04u", getBestScore());
  sprintf(timeText, "TIME %02u", getTimeLeft());
  hudRoundState = getRoundState();
  hudTitlePrompt = hudRoundState == ROUND_READY && (osGetTime() / OS_USEC_TO_CYCLES(500000)) % 2 == 0;
  hudNewRecord = isNewRecord();
  hudPauseMenu = menu;
}

/* NuSystem calls this after the RDP finishes the frame, just before presenting it.
 * Write through an uncached address to avoid overwriting the rendered scene with stale cache data.
 * The graphics task remains pending until this callback returns, protecting the HUD snapshot.
 */
void
presentHud(void *gfxTask)
{
  const NUScTask *task = gfxTask;
  volatile u16 *pixels = OS_PHYSICAL_TO_K1(OS_K0_TO_PHYSICAL(task->framebuffer));

  if (hudRoundState == ROUND_READY) {
    drawTitle(pixels);
  } else {
    drawGameHud(pixels);
    if (hudRoundState == ROUND_PAUSED) {
      if (hudPauseMenu == PAUSE_HELP_SCREEN) {
        drawHelp(pixels);
      } else {
        drawPauseMenu(pixels);
      }
    }
  }

  nuGfxSwapCfb(gfxTask);
}
