#include "controller.h"

static OSMesgQueue controllerQueue;
static OSMesg controllerMessage;
static OSContPad portOne;
static int readPending;

void
initController(void)
{
  OSContStatus status[MAXCONTROLLERS];
  u8 pattern;

  osCreateMesgQueue(&controllerQueue, &controllerMessage, 1);
  osSetEventMesg(OS_EVENT_SI, &controllerQueue, (OSMesg)1);
  osContInit(&controllerQueue, &pattern, status);
}

OSContPad
readController(void)
{
  // Keep the last complete sample if the SI transfer hasn't finished yet.
  if (readPending && osRecvMesg(&controllerQueue, NULL, OS_MESG_NOBLOCK) == 0) {
    OSContPad pads[MAXCONTROLLERS];
    osContGetReadData(pads);
    portOne = pads[0].errno == 0 ? pads[0] : (OSContPad) { 0 };
    readPending = 0;
  }
  if (!readPending) {
    readPending = osContStartReadData(&controllerQueue) == 0;
  }
  return portOne;
}
