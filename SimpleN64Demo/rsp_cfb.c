/* Placeholder for the RSP's segmented color buffer address. */
#include <ultra64.h>
#include "static.h"

/* Each frame, the display list maps this segment to the selected color buffer. */
u16 rsp_cfb[SCREEN_WD * SCREEN_HT];
