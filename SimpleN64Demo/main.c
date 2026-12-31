/* Start the N64 services, load graphics data, and run the libultra demo. */
#include <stdbool.h>
#include <ultra64.h>

#include "static.h"
#include "controller.h"
#include "hud.h"

/* The ROM builder defines these addresses from the segment layout in spec. */
extern char _codeSegmentEnd[];
extern char _staticSegmentRomStart[], _staticSegmentRomEnd[];

/* The ROM entry code uses bootStack before the OS starts scheduling threads. */
u64 bootStack[STACKSIZE / sizeof(u64)];

#define GAME_PRIORITY 10
#define PI_QUEUE_CAPACITY 8

static void startServices(void *cartridge);
static void mainproc(void *cartridge);

static OSThread servicesThread, gameThread;
static u64 servicesStack[STACKSIZE / sizeof(u64)];
static u64 gameStack[STACKSIZE / sizeof(u64)];

/* The PI manager keeps this queue for cartridge requests. */
static OSMesgQueue piRequests;
static OSMesg piRequestSlots[PI_QUEUE_CAPACITY];

/* One pending message is sufficient for each frame event. */
static OSMesgQueue frameComplete, videoRetrace;
static OSMesg frameCompleteSlot, videoRetraceSlot;

/* The RSP reads these matrices and commands from RAM during a graphics task. */
#define DISPLAY_LIST_CAPACITY 2048
static struct {
  Mtx projection;
  Mtx translate;
  Mtx modeling;
  Mtx rotate;
  Mtx roll;
  Mtx pitch;
  Gfx displayList[DISPLAY_LIST_CAPACITY];
} frame;

static float x, y, theta, roll, pitch;
static float z = -300.0F;
static float step = 1.0F;
static bool drawSquare;

/* Select FIFO microcode instead of direct RSP-to-RDP (XBUS) output. */
static const bool useFifo = false;

/******************************************************************************/

/* Entry point selected by spec.
 * No thread is running yet.
 */
void
boot(void)
{
  osInitialize();
  OSPiHandle *cartridge = osCartRomInit();
  osCreateThread(&servicesThread, 1, startServices, cartridge, servicesStack + STACKSIZE / sizeof(u64), GAME_PRIORITY);
  osStartThread(&servicesThread);

  /* The ROM startup code jumps here rather than calling a C function. */
  for (;;) { }
}

/* Start the video and cartridge managers before releasing the game thread. */
static void
startServices(void *cartridge)
{
  osCreateViManager(OS_PRIORITY_VIMGR);
  osViSetMode(&osViModeTable[OS_VI_NTSC_LAN1]);
  osCreatePiManager(OS_PRIORITY_PIMGR, &piRequests, piRequestSlots, PI_QUEUE_CAPACITY);

  osCreateThread(&gameThread, 3, mainproc, cartridge, gameStack + STACKSIZE / sizeof(u64), GAME_PRIORITY);
  osStartThread(&gameThread);

  /* Remain runnable at the lowest priority when all other threads are blocked. */
  osSetThreadPri(NULL, OS_PRIORITY_IDLE);
  for (;;) { }
}

/*
 * Copy the read-only display lists and vertices from ROM to RAM once.
 * The request and its queue remain on the stack until the PI reports completion.
 */
static char *
loadGraphicsData(OSPiHandle *cartridge)
{
  char *destination = _codeSegmentEnd;
  u32 size = (u32)_staticSegmentRomEnd - (u32)_staticSegmentRomStart;
  OSMesgQueue completion;
  OSMesg completed;

  osCreateMesgQueue(&completion, &completed, 1);
  OSIoMesg request = {
    .hdr = { .pri = OS_MESG_PRI_NORMAL, .retQueue = &completion },
    .dramAddr = destination,
    .devAddr = (u32)_staticSegmentRomStart,
    .size = size,
  };

  /* DMA bypasses the CPU cache, so discard any cached contents before the transfer. */
  osInvalDCache(destination, size);
  if (osEPiStartDma(cartridge, &request, OS_READ) != 0) {
    osSyncPrintf("Could not load static graphics data.\n");
    return NULL;
  }
  (void)osRecvMesg(&completion, NULL, OS_MESG_BLOCK);
  return destination;
}

/******************************************************************************/

static float
wrapAngle(float angle)
{
  if (angle > 360.0F) {
    return angle - 360.0F;
  }
  if (angle < 0.0F) {
    return angle + 360.0F;
  }
  return angle;
}

static const char *
updateControls(const OSContPad *pad)
{
  static u16 lastButtons;
  static const char *notice = "";
  static int noticeFrames;
  const char *newNotice = NULL;
  u16 buttons = pad->button;
  /* Start and C-down act once per press.
   * The other actions repeat while held.
   */
  u16 pressed = buttons & ~lastButtons;
  lastButtons = buttons;

  x = pad->stick_x;
  y = pad->stick_y;
  if (pressed & START_BUTTON) {
    step = -step;
    newNotice = "START button Push";
  }
  if (buttons & A_BUTTON) {
    roll = wrapAngle(roll + step);
  }
  if (buttons & B_BUTTON) {
    pitch = wrapAngle(pitch + step);
  }
  if (buttons & L_TRIG) {
    z += step;
  }
  if (buttons & R_TRIG) {
    z -= step;
  }
  if (buttons & Z_TRIG) {
    theta = wrapAngle(theta - step);
  }
  if (buttons & U_CBUTTONS) {
    x = y = theta = roll = pitch = 0.0F;
    z = -300.0F;
    drawSquare = false;
    newNotice = "GAME RESET!";
  }
  if (pressed & D_CBUTTONS) {
    drawSquare = !drawSquare;
    newNotice = drawSquare ? "SQUARE" : "CUBE";
  }
  if (buttons & L_CBUTTONS) {
    step = 5.0F;
    newNotice = "FASTER";
  }
  if (buttons & R_CBUTTONS) {
    step = 1.0F;
    newNotice = "SLOWER";
  }
  /* Keep one-shot messages visible long enough to read. */
  if (newNotice) {
    notice = newNotice;
    noticeFrames = 30;
  }
  if (noticeFrames == 0) {
    return "";
  }
  --noticeFrames;
  return notice;
}

/******************************************************************************/

/* Build a display list and return its size in bytes for the RSP task. */
static u32
buildDisplayList(const char *staticSegment, u16 *framebuffer)
{
  u16 perspNorm;
  /* A fixed field of view and clipping range define the camera projection. */
  guPerspective(&frame.projection, &perspNorm, 60.0F, (f32)SCREEN_WD / (f32)SCREEN_HT, 10.0F, 999.0F, 1.0F);

  guTranslate(&frame.translate, x, y, 0.0F);
  guRotate(&frame.rotate, theta, 0.0F, 0.0F, 1.0F);
  guTranslate(&frame.modeling, 0.0F, 0.0F, z);
  guRotate(&frame.roll, roll, 1.0F, 0.0F, 0.0F);
  guRotate(&frame.pitch, pitch, 0.0F, 1.0F, 0.0F);

  Gfx *commands = frame.displayList;

  /* Map the static graphics and back buffer for this frame. */
  gSPSegment(commands++, 0, 0); /* Segment zero uses physical addresses. */
  gSPSegment(commands++, STATIC_SEGMENT, OS_K0_TO_PHYSICAL(staticSegment));
  gSPSegment(commands++, CFB_SEGMENT, OS_K0_TO_PHYSICAL(framebuffer));

  gSPDisplayList(commands++, prepare_frame_dl);

  gSPPerspNormalize(commands++, perspNorm);
  gSPMatrix(commands++, OS_K0_TO_PHYSICAL(&frame.projection), G_MTX_PROJECTION | G_MTX_LOAD | G_MTX_NOPUSH);
  gSPMatrix(commands++, OS_K0_TO_PHYSICAL(&frame.translate), G_MTX_MODELVIEW | G_MTX_LOAD | G_MTX_NOPUSH);
  gSPMatrix(commands++, OS_K0_TO_PHYSICAL(&frame.rotate), G_MTX_MODELVIEW | G_MTX_MUL | G_MTX_NOPUSH);
  gSPMatrix(commands++, OS_K0_TO_PHYSICAL(&frame.modeling), G_MTX_MODELVIEW | G_MTX_MUL | G_MTX_NOPUSH);
  gSPMatrix(commands++, OS_K0_TO_PHYSICAL(&frame.roll), G_MTX_MODELVIEW | G_MTX_MUL | G_MTX_NOPUSH);
  gSPMatrix(commands++, OS_K0_TO_PHYSICAL(&frame.pitch), G_MTX_MODELVIEW | G_MTX_MUL | G_MTX_NOPUSH);
  gSPDisplayList(commands++, drawSquare ? square_dl : cube_dl);

  gDPFullSync(commands++);
  gSPEndDisplayList(commands++);

  return (u32)((commands - frame.displayList) * sizeof(Gfx));
}

/******************************************************************************/

/* Poll the controller, render one frame, and present it at vertical retrace. */
static void
mainproc(void *cartridge)
{
  osSyncPrintf("Hello World!\n");

  osCreateMesgQueue(&frameComplete, &frameCompleteSlot, 1);
  osSetEventMesg(OS_EVENT_DP, &frameComplete, NULL);
  osCreateMesgQueue(&videoRetrace, &videoRetraceSlot, 1);
  osViSetEvent(&videoRetrace, NULL, 1);

  char *staticSegment = loadGraphicsData(cartridge);
  if (staticSegment == NULL) {
    return;
  }

  initController();

  /* The microcode and scratch buffers are the same for every frame. */
  OSTask task = {
    .t = {
      .type = M_GFXTASK,
      .flags = OS_TASK_DP_WAIT,
      .ucode_boot = (u64 *)rspbootTextStart,
      .ucode_boot_size = (u32)rspbootTextEnd - (u32)rspbootTextStart,
      .ucode = (u64 *)(useFifo ? gspF3DEX2_fifoTextStart : gspF3DEX2_xbusTextStart),
      .ucode_size = SP_UCODE_SIZE,
      .ucode_data = (u64 *)(useFifo ? gspF3DEX2_fifoDataStart : gspF3DEX2_xbusDataStart),
      .ucode_data_size = SP_UCODE_DATA_SIZE,
      .dram_stack = dram_stack,
      .dram_stack_size = SP_DRAM_STACK_SIZE8,
      .output_buff = rdp_output,
      /* FIFO microcode expects the end address of the output buffer. */
      .output_buff_size = rdp_output + RDP_OUTPUT_LEN,
      .data_ptr = (u64 *)frame.displayList,
    },
  };
  unsigned drawBuffer = 0;

  while (1) {
    OSContPad pad = readController();
    const char *notice = updateControls(&pad);

    task.t.data_size = buildDisplayList(staticSegment, cfb[drawBuffer]);

    /* Make the CPU's matrix and display-list writes visible to the RSP. */
    osWritebackDCache(&frame, sizeof(frame));
    osSpTaskStart(&task);
    (void)osRecvMesg(&frameComplete, NULL, OS_MESG_BLOCK);

    /* The RDP has finished before the CPU writes the HUD to the same buffer. */
    const HudState hud = {
      .x = x,
      .y = y,
      .z = z,
      .roll = roll,
      .pitch = pitch,
      .angle = theta,
      .notice = notice,
      .buttons = pad.button,
      .connected = pad.errno == 0,
    };
    drawHud(cfb[drawBuffer], &hud);
    osViSwapBuffer(cfb[drawBuffer]);

    /* Discard a pending retrace and wait for the next buffer swap. */
    (void)osRecvMesg(&videoRetrace, NULL, OS_MESG_NOBLOCK);
    (void)osRecvMesg(&videoRetrace, NULL, OS_MESG_BLOCK);
    drawBuffer ^= 1;
  }
}
