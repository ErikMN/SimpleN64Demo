// Start the N64 services, load graphics data, and run the libultra demo.
#include <ultra64.h>

#include "static.h"
#include "controller.h"
#include "hud.h"

// The ROM builder defines these addresses from the segment layout in spec.
extern char _codeSegmentEnd[];
extern char _staticSegmentRomStart[], _staticSegmentRomEnd[];

// The ROM entry code uses bootStack before the OS starts scheduling threads.
u64 bootStack[STACKSIZE / sizeof(u64)];

#define GAME_PRIORITY 10
#define PI_QUEUE_CAPACITY 8

static void startServices(void *cartridge);
static void mainproc(void *cartridge);

static OSThread servicesThread, gameThread;
static u64 servicesStack[STACKSIZE / sizeof(u64)];
static u64 gameStack[STACKSIZE / sizeof(u64)];

// The PI manager keeps this queue for cartridge requests.
static OSMesgQueue piRequests;
static OSMesg piRequestSlots[PI_QUEUE_CAPACITY];

// One pending message is sufficient for each frame event.
static OSMesgQueue frameComplete, videoRetrace;
static OSMesg frameCompleteSlot, videoRetraceSlot;

Dynamic dynamic; // Dynamic data

// Task descriptor:
OSTask tlist = {
  M_GFXTASK,                       // task type
  OS_TASK_DP_WAIT,                 // task flags
  NULL,                            // boot ucode pointer (fill in later)
  0,                               // boot ucode size (fill in later)
  NULL,                            // task ucode pointer (fill in later)
  SP_UCODE_SIZE,                   // task ucode size
  NULL,                            // task ucode data pointer (fill in later)
  SP_UCODE_DATA_SIZE,              // task ucode data size
  &dram_stack[0],                  // task dram stack pointer
  SP_DRAM_STACK_SIZE8,             // task dram stack size
  &rdp_output[0],                  // task fifo buffer start ptr
  &rdp_output[0] + RDP_OUTPUT_LEN, // task fifo buffer end ptr
  NULL,                            // task data pointer (fill in later)
  0,                               // task data size (fill in later)
  NULL,                            // task yield buffer ptr (not used here)
  0                                // task yield buffer size (not used here)
};

Gfx *glistp; // global for test case procs

static float x, y, theta, roll, pitch;
static float z = -300.0F;
static float step = 1.0F;
static int drawSquare;
static int rdp_flag = 0; // 0:xbus , 1:fifo
static int draw_buffer = 0;

// Entry point selected by spec. No thread is running yet.
void
boot(void)
{
  osInitialize();
  OSPiHandle *cartridge = osCartRomInit();
  osCreateThread(&servicesThread, 1, startServices, cartridge, servicesStack + STACKSIZE / sizeof(u64), GAME_PRIORITY);
  osStartThread(&servicesThread);

  // The ROM startup code jumps here rather than calling a C function.
  for (;;) { }
}

// Start the video and cartridge managers before releasing the game thread.
static void
startServices(void *cartridge)
{
  osCreateViManager(OS_PRIORITY_VIMGR);
  osViSetMode(&osViModeTable[OS_VI_NTSC_LAN1]);
  osCreatePiManager(OS_PRIORITY_PIMGR, &piRequests, piRequestSlots, PI_QUEUE_CAPACITY);

  osCreateThread(&gameThread, 3, mainproc, cartridge, gameStack + STACKSIZE / sizeof(u64), GAME_PRIORITY);
  osStartThread(&gameThread);

  // Remain runnable at the lowest priority when all other threads are blocked.
  osSetThreadPri(NULL, OS_PRIORITY_IDLE);
  for (;;) { }
}

// Copy the read-only display lists and vertices from ROM to RAM once.
// The request and its queue remain on the stack until the PI reports completion.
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

  // DMA bypasses the CPU cache, so discard any cached contents before the transfer.
  osInvalDCache(destination, size);
  if (osEPiStartDma(cartridge, &request, OS_READ) != 0) {
    osSyncPrintf("Could not load static graphics data.\n");
    return NULL;
  }
  (void)osRecvMesg(&completion, NULL, OS_MESG_BLOCK);
  return destination;
}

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
  // Start and C-down act once per press. The other actions repeat while held.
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
    drawSquare = 0;
    newNotice = "GAME RESET!";
  }
  if (pressed & D_CBUTTONS) {
    drawSquare ^= 1;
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
  // Keep one-shot messages visible long enough to read.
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

// This is the main routine of the app.
static void
mainproc(void *cartridge)
{
  OSTask *tlistp;
  Dynamic *dynamicp;
  u16 perspNorm;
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

  // Main game loop
  while (1) {
    OSContPad pad = readController();
    const char *notice = updateControls(&pad);

    // pointers to build the display list.
    tlistp = &tlist;
    dynamicp = &dynamic;

    // Creates a perspective projection matrix
    guPerspective(&dynamicp->projection,           // Pointer to the resulting 4x4 projection matrix
                  &perspNorm,                      // Pointer to the resulting numerical value
                  60.0F,                           // The angle of view in the vertical (y) direction
                  (f32)SCREEN_WD / (f32)SCREEN_HT, // The aspect ratio
                  10.0F,                           // Distance from viewpoint to near clipping plane
                  999.0F,                          // Distance from viewpoint to far clipping plane
                  1.0F);                           // Scale for matrix elements

    guTranslate(&dynamicp->translate, x, y, 0.0F);
    guRotate(&dynamicp->rotate, theta, 0.0F, 0.0F, 1.0F);
    guTranslate(&dynamicp->modeling, 0.0F, 0.0F, z);
    guRotate(&dynamicp->roll, roll, 1.0F, 0.0F, 0.0F);
    guRotate(&dynamicp->pitch, pitch, 0.0F, 1.0F, 0.0F);

    glistp = dynamicp->glist;

    // Tell RCP where each segment is
    gSPSegment(glistp++, 0, 0x0); // Physical address segment
    gSPSegment(glistp++, STATIC_SEGMENT, OS_K0_TO_PHYSICAL(staticSegment));
    gSPSegment(glistp++, CFB_SEGMENT, OS_K0_TO_PHYSICAL(cfb[draw_buffer]));

    gSPDisplayList(glistp++, prepare_frame_dl);

    gSPPerspNormalize(glistp++, perspNorm);
    gSPMatrix(glistp++, OS_K0_TO_PHYSICAL(&dynamicp->projection), G_MTX_PROJECTION | G_MTX_LOAD | G_MTX_NOPUSH);
    gSPMatrix(glistp++, OS_K0_TO_PHYSICAL(&dynamicp->translate), G_MTX_MODELVIEW | G_MTX_LOAD | G_MTX_NOPUSH);
    gSPMatrix(glistp++, OS_K0_TO_PHYSICAL(&dynamicp->rotate), G_MTX_MODELVIEW | G_MTX_MUL | G_MTX_NOPUSH);
    gSPMatrix(glistp++, OS_K0_TO_PHYSICAL(&dynamicp->modeling), G_MTX_MODELVIEW | G_MTX_MUL | G_MTX_NOPUSH);
    gSPMatrix(glistp++, OS_K0_TO_PHYSICAL(&dynamicp->roll), G_MTX_MODELVIEW | G_MTX_MUL | G_MTX_NOPUSH);
    gSPMatrix(glistp++, OS_K0_TO_PHYSICAL(&dynamicp->pitch), G_MTX_MODELVIEW | G_MTX_MUL | G_MTX_NOPUSH);
    gSPDisplayList(glistp++, drawSquare ? shadetri_simple_dl : shade_cube_dl);

    gDPFullSync(glistp++);
    gSPEndDisplayList(glistp++);

    // Build graphics task:
    tlistp->t.ucode_boot = (u64 *)rspbootTextStart;
    tlistp->t.ucode_boot_size = (u32)rspbootTextEnd - (u32)rspbootTextStart;

    // choose which ucode to run:
    if (rdp_flag) {
      // RSP output over FIFO to RDP
      tlistp->t.ucode = (u64 *)gspF3DEX2_fifoTextStart;
      tlistp->t.ucode_data = (u64 *)gspF3DEX2_fifoDataStart;
    } else {
      // RSP output over XBUS to RDP:
      tlistp->t.ucode = (u64 *)gspF3DEX2_xbusTextStart;
      tlistp->t.ucode_data = (u64 *)gspF3DEX2_xbusDataStart;
    }

    // initial display list:
    tlistp->t.data_ptr = (u64 *)dynamicp->glist;
    tlistp->t.data_size = (u32)((glistp - dynamicp->glist) * sizeof(Gfx));

    // Write back dirty cache lines that need to be read by the RCP.
    osWritebackDCache(&dynamic, sizeof(dynamic));
    osSpTaskStart(tlistp);                                 // start up the RSP task
    (void)osRecvMesg(&frameComplete, NULL, OS_MESG_BLOCK); // wait for RDP completion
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
    drawHud(cfb[draw_buffer], &hud);
    osViSwapBuffer(cfb[draw_buffer]); // setup to swap buffers

    // Discard a pending retrace and wait for the next buffer swap.
    (void)osRecvMesg(&videoRetrace, NULL, OS_MESG_NOBLOCK);
    (void)osRecvMesg(&videoRetrace, NULL, OS_MESG_BLOCK);
    draw_buffer ^= 1;
  }
}
