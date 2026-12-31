/* Two 16-bit color buffers. The VI displays one while the RDP draws into the other. */
#include <ultra64.h>
#include "static.h"

u16 cfb[2][SCREEN_WD * SCREEN_HT];
