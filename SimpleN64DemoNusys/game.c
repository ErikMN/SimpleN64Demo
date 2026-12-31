/* Create DL/Display processing and game processing */
/* https://ultra64.ca/files/documentation/online-manuals/man-v5-2/allman52/n64man/n64man.htm */
#include <assert.h>
#include <stdbool.h>
#include <nusys.h>
#include "game.h"
#include "graphic.h"

static float theta;    /* The rotational angle of the model */
static float triPos_x; /* The display position-X */
static float triPos_y; /* The display position-Y */
static float triPos_z; /* The display position-Z */
static float roll;     /* Angle of rotation of roll (in degrees, x-axis) */
static float pitch;    /* Angle of rotation of pitch (in degrees, y-axis) */
static bool showSquare;
static NUContData controller;

/* Controller messages are drawn with the next completed model frame. */
static const char *notice;
static unsigned noticeTicks;
static const char *heldButton;

#define DISPLAY_LIST_CAPACITY 2048

/* Keep the matrices and commands for each in-flight model task together. */
typedef struct {
  Mtx projection;
  Mtx translate;
  Mtx rotate;
  Mtx position;
  Mtx roll;
  Mtx pitch;
  Gfx displayList[DISPLAY_LIST_CAPACITY];
} GraphicsFrame;

static GraphicsFrame frames[2];

static Gfx *drawSquare(Gfx *commands);
static Gfx *drawCube(Gfx *commands);

#ifndef ARRAY_SIZE
#define ARRAY_SIZE(x) (sizeof(x) / sizeof(0 [x]))
#endif

/* The initialization of the "game" */
void
initGame(void)
{
  triPos_x = 0.0;
  triPos_y = 0.0;
  triPos_z = -300.0;
  theta = 0.0;
  roll = 0.0;
  pitch = 0.0;
  showSquare = false;
}

/* Prepare the console text for the model that has just been submitted. */
static void
drawHud(bool controllerConnected)
{
  char conbuf[20] = { 0 };

  nuDebConClear(0);
  if (noticeTicks != 0) {
    nuDebConTextPos(0, 12, 1);
    nuDebConCPuts(0, notice);
  }
  if (heldButton) {
    nuDebConTextPos(0, 12, 2);
    nuDebConCPuts(0, heldButton);
  }

  if (controllerConnected) {
    /* Change character representation positions */
    nuDebConTextPos(0, 12, 23);
    sprintf(conbuf, "triPos_x=%5.1f", triPos_x);
    nuDebConCPuts(0, conbuf);

    nuDebConTextPos(0, 12, 24);
    sprintf(conbuf, "triPos_y=%5.1f", triPos_y);
    nuDebConCPuts(0, conbuf);

    nuDebConTextPos(0, 12, 25);
    sprintf(conbuf, "triPos_z=%5.1f", triPos_z);
    nuDebConCPuts(0, conbuf);

    nuDebConTextPos(0, 12, 26);
    sprintf(conbuf, "Roll=%5.1f", roll);
    nuDebConCPuts(0, conbuf);

    nuDebConTextPos(0, 12, 27);
    sprintf(conbuf, "Pitch=%5.1f", pitch);
    nuDebConCPuts(0, conbuf);

    nuDebConTextPos(0, 12, 28);
    sprintf(conbuf, "Angle=%5.1f", theta);
    nuDebConCPuts(0, conbuf);
  } else {
    nuDebConTextPos(0, 9, 24);
    nuDebConCPuts(0, "Controller1 not connected");
  }
}

/* Make the display list and activate the task */
void
makeDL(bool controllerConnected)
{
  static unsigned frameIndex;
  GraphicsFrame *frame = &frames[frameIndex];
  Gfx *commands = frame->displayList;

  /* Initialize RCP */
  commands = gfxRCPInit(commands);

  /* Clear the frame and Z-buffer */
  commands = gfxClearCfb(commands);

  /* Set the camera projection and normalize it before transforming any vertices. */
  u16 perspNorm;
  guPerspective(&frame->projection, &perspNorm, 60.0F, (f32)SCREEN_WD / (f32)SCREEN_HT, 10.0F, 999.0F, 1.0F);
  gSPPerspNormalize(commands++, perspNorm);

  /* https://ultra64.ca/files/documentation/online-manuals/man-v5-2/allman52/n64man/gu/guRotate.htm */
  guRotate(&frame->rotate, theta, 0.0F, 0.0F, 1.0F);

  /* https://ultra64.ca/files/documentation/online-manuals/man-v5-2/allman52/n64man/gu/guTranslate.htm */
  guTranslate(&frame->translate, triPos_x, triPos_y, 0.0F);

  /*
   * https://ultra64.ca/files/documentation/online-manuals/man-v5-2/allman52/n64man/gu/guPosition.htm
   * (m, roll, pitch, yaw, scale, x-trans, y-trans, z-trans)
   */
  guPosition(&frame->position, 0.0F, 0.0F, 0.0F, 1.0F, 0.0F, 0.0F, triPos_z);
  guPosition(&frame->roll, roll, 0.0F, 0.0F, 1.0F, 0.0F, 0.0F, 0.0F);
  guPosition(&frame->pitch, 0.0F, pitch, 0.0F, 1.0F, 0.0F, 0.0F, 0.0F);

  /* Both models use the same projection and model transformations. */
  gSPMatrix(commands++, OS_K0_TO_PHYSICAL(&frame->projection), G_MTX_PROJECTION | G_MTX_LOAD | G_MTX_NOPUSH);
  gSPMatrix(commands++, OS_K0_TO_PHYSICAL(&frame->translate), G_MTX_MODELVIEW | G_MTX_LOAD | G_MTX_NOPUSH);
  gSPMatrix(commands++, OS_K0_TO_PHYSICAL(&frame->rotate), G_MTX_MODELVIEW | G_MTX_MUL | G_MTX_NOPUSH);
  gSPMatrix(commands++, OS_K0_TO_PHYSICAL(&frame->position), G_MTX_MODELVIEW | G_MTX_MUL | G_MTX_NOPUSH);
  gSPMatrix(commands++, OS_K0_TO_PHYSICAL(&frame->roll), G_MTX_MODELVIEW | G_MTX_MUL | G_MTX_NOPUSH);
  gSPMatrix(commands++, OS_K0_TO_PHYSICAL(&frame->pitch), G_MTX_MODELVIEW | G_MTX_MUL | G_MTX_NOPUSH);

  if (showSquare) {
    commands = drawSquare(commands);
  } else {
    commands = drawCube(commands);
  }

  gDPFullSync(commands++);
  gSPEndDisplayList(commands++);

  assert((commands - frame->displayList) < DISPLAY_LIST_CAPACITY);

  /* Submit the model task without swapping the color buffer. */
  nuGfxTaskStart(
      frame->displayList, (u32)(commands - frame->displayList) * sizeof(Gfx), NU_GFX_UCODE_F3DEX, NU_SC_NOSWAPBUFFER);

  drawHud(controllerConnected);

  /* Draw the HUD and swap the color buffer once, after the model. */
  nuDebConDisp(NU_SC_SWAPBUFFER);

  /* Alternate the storage used for the next model task. */
  frameIndex ^= 1;
}

/* The game progressing process */
void
updateGame(void)
{
  static float step = 1.0F;
  const char *newNotice = NULL;

  heldButton = NULL;

  nuContDataGetEx(&controller, 0);
  const u16 buttons = controller.button;
  const u16 pressed = controller.trigger;

  /* Change the model position using the analog stick. */
  triPos_x = controller.stick_x;
  triPos_y = controller.stick_y;

  /* Start reverses the direction of rotation and zoom. */
  if (pressed & START_BUTTON) {
    step = -step;
    newNotice = "START button Push";
  }

  if (theta > 360.0) {
    theta -= 360.0;
  } else if (theta < 0.0) {
    theta += 360.0;
  }

  if (roll > 360.0) {
    roll -= 360.0;
  } else if (roll < 0.0) {
    roll += 360.0;
  }

  if (pitch > 360.0) {
    pitch -= 360.0;
  } else if (pitch < 0.0) {
    pitch += 360.0;
  }

  if (buttons & A_BUTTON) {
    heldButton = "A button hold";
    roll += step;
  }

  if (buttons & B_BUTTON) {
    heldButton = "B button hold";
    pitch += step;
  }

  if (buttons & L_TRIG) {
    heldButton = "L button hold";
    triPos_z += step;
  }

  if (buttons & R_TRIG) {
    heldButton = "R button hold";
    triPos_z -= step;
  }

  if (buttons & Z_TRIG) {
    heldButton = "Z button hold";
    theta -= step;
  }

  /* Reset the model and its position. */
  if (buttons & U_CBUTTONS) {
    newNotice = "GAME RESET!";
    initGame();
  }

  /* Switch models once per C-down press. */
  if (pressed & D_CBUTTONS) {
    showSquare = !showSquare;
    newNotice = showSquare ? "SQUARE" : "CUBE";
  }

  if (buttons & L_CBUTTONS) {
    newNotice = "FASTER";
    step = 5;
  }

  if (buttons & R_CBUTTONS) {
    newNotice = "SLOWER";
    step = 1;
  }

  /* Keep one-shot messages visible just as in the libultra demo. */
  if (newNotice) {
    notice = newNotice;
    noticeTicks = 30;
  } else if (noticeTicks != 0) {
    --noticeTicks;
  }
}

/* The vertex coordinate */
/* clang-format off */
static Vtx shade_vtx[] =  {
  { -64,  64, -5, 0, 0, 0, 0x00, 0xff, 0x00, 0xff },
  {  64,  64, -5, 0, 0, 0, 0xff, 0x00, 0x00, 0xff },
  {  64, -64, -5, 0, 0, 0, 0x00, 0x00, 0xff, 0xff },
  { -64, -64, -5, 0, 0, 0, 0xff, 0x00, 0x00, 0xff },
};
/* clang-format on */

/* Draw a square */
static Gfx *
drawSquare(Gfx *commands)
{
  gSPVertex(commands++, shade_vtx, ARRAY_SIZE(shade_vtx), 0);

  gDPPipeSync(commands++);
  gDPSetCycleType(commands++, G_CYC_1CYCLE);
  gDPSetRenderMode(commands++, G_RM_AA_OPA_SURF, G_RM_AA_OPA_SURF2);
  gSPClearGeometryMode(commands++, 0xFFFFFFFF);
  gSPSetGeometryMode(commands++, G_SHADE | G_SHADING_SMOOTH);

  /* The triangle surface flags */
  s32 f0 = 0;
  s32 f1 = 0;

  gSP2Triangles(commands++, 0, 1, 2, f0, 0, 2, 3, f1);

  return commands;
}

/* Cube dimensions */
const short x = 50;
const short y = 50;
const short z1 = 0;
const short z2 = 100;
const unsigned short f = 0;
const unsigned short tcx = 0;
const unsigned short tcy = 0;
const unsigned char alpha1 = 0xff;

/*
 *  A(-x,y)        B(x,y)
 *  |--------------|
 *  |              |
 *  |              |
 *  |              |
 *  |              |
 *  |--------------|
 *  D(-x,-y)       C(x,-y)
 */

/* The vertex coordinate */
/* x,y,z, flag, tc,tc, r,g,b, alpha */
/* clang-format off */
static Vtx shade_cube_vtx[] = {
  /* Front face: */
  { -x,  y, z1, f, tcx, tcy, 0x00, 0xff, 0x00, alpha1 }, /* 0 A1 (-x,  y,  z1) */
  {  x,  y, z1, f, tcx, tcy, 0xff, 0x00, 0x00, alpha1 }, /* 1 B1 ( x,  y,  z1) */
  {  x, -y, z1, f, tcx, tcy, 0x00, 0x00, 0xff, alpha1 }, /* 2 C1 ( x, -y,  z1) */
  { -x, -y, z1, f, tcx, tcy, 0xff, 0x00, 0x00, alpha1 }, /* 3 D1 (-x, -y,  z1) */
  /* Back face: */
  { -x,  y, z2, f, tcx, tcy, 0x00, 0xff, 0x00, alpha1 }, /* 4 A2 (-x,  y,  z2) */
  {  x,  y, z2, f, tcx, tcy, 0xff, 0x00, 0x00, alpha1 }, /* 5 B2 ( x,  y,  z2) */
  {  x, -y, z2, f, tcx, tcy, 0x00, 0x00, 0xff, alpha1 }, /* 6 C2 ( x, -y,  z2) */
  { -x, -y, z2, f, tcx, tcy, 0xff, 0x00, 0x00, alpha1 }, /* 7 D2 (-x, -y,  z2) */
};
/* clang-format on */

/* Draw a cube */
static Gfx *
drawCube(Gfx *commands)
{
  /*
   * Loads into the RSP vertex buffer the vertices that will be used by the gSPXTriangle commands that generates
   * polygons. https://ultra64.ca/files/documentation/online-manuals/man-v5-2/allman52/n64man/gsp/gSPVertex.htm
   */
  gSPVertex(commands++, shade_cube_vtx, ARRAY_SIZE(shade_cube_vtx), 0);

  gDPPipeSync(commands++);
  gDPSetCycleType(commands++, G_CYC_1CYCLE);

  /*
   * https://ultra64.ca/files/documentation/online-manuals/man-v5-2/allman52/n64man/gdp/gDPSetRenderMode.htm
   * (AA_: Antialiasing, RA_: Simple antialiasing (not as pretty as AA, but somewhat faster), ZB_: Z-buffering)
   */
  gDPSetRenderMode(commands++, G_RM_AA_ZB_OPA_SURF, G_RM_AA_ZB_OPA_SURF2);
  gSPClearGeometryMode(commands++, 0xFFFFFFFF);
  /* https://ultra64.ca/files/documentation/online-manuals/man-v5-2/allman52/n64man/gsp/gSPSetGeometryMode.htm */
  gSPSetGeometryMode(commands++, G_ZBUFFER | G_SHADE | G_SHADING_SMOOTH);

  /*
   * https://ultra64.ca/files/documentation/online-manuals/man-v5-2/allman52/n64man/gsp/gSP2Triangles.htm
   * gfx *gdl, v00, v01, v02, flag0, v10, v11, v12, flag1
   */

  /* The triangle surface flags */
  s32 f0 = 0;
  s32 f1 = 0;

  /* Front                A1, B1, C1 + A1, D1, C1 */
  gSP2Triangles(commands++, 0, 1, 2, f0, 0, 3, 2, f1);
  /* Back                 A2, B2, C2 + A2, D2, C2 */
  gSP2Triangles(commands++, 4, 5, 6, f0, 4, 7, 6, f1);

  /* Side1 (left)         A1, A2, D2 + A1, D1, D2 */
  gSP2Triangles(commands++, 0, 4, 7, f0, 0, 3, 7, f1);
  /* Side2 (right)        B1, B2, C2 + B1, C1, C2 */
  gSP2Triangles(commands++, 1, 5, 6, f0, 1, 2, 6, f1);

  /* Top                  A2, B2, B1 + A2, A1, B1 */
  gSP2Triangles(commands++, 4, 5, 1, f0, 4, 0, 1, f1);
  /* Bottom               D2, C2, C1 + D2, D1, C1 */
  gSP2Triangles(commands++, 7, 6, 2, f0, 7, 3, 2, f1);

  return commands;
}
