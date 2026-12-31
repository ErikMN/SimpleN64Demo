#include "controller.h"

static OSMesgQueue controllerQueue;
static OSMesg controllerMessage;
static OSContPad portOne = { .errno = CONT_NO_RESPONSE_ERROR };
static int readPending;

void
initController(void)
{
  OSContStatus status[MAXCONTROLLERS];
  u8 pattern = 0;

  osCreateMesgQueue(&controllerQueue, &controllerMessage, 1);
  osSetEventMesg(OS_EVENT_SI, &controllerQueue, (OSMesg)1);
  osContInit(&controllerQueue, &pattern, status);
  if (pattern & 1) {
    portOne.errno = status[0].errno;
  }
}

OSContPad
readController(void)
{
  /* Keep the last complete sample if the SI transfer hasn't finished yet. */
  if (readPending && osRecvMesg(&controllerQueue, NULL, OS_MESG_NOBLOCK) == 0) {
    OSContPad pads[MAXCONTROLLERS];
    osContGetReadData(pads);
    portOne = pads[0].errno == 0 ? pads[0] : (OSContPad) { .errno = pads[0].errno };
    readPending = 0;
  }
  if (!readPending) {
    readPending = osContStartReadData(&controllerQueue) == 0;
  }
  return portOne;
}
