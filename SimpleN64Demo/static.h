// Constants shared by the demo and its ROM spec, plus graphics data declarations.
#ifndef SIMPLE_N64_DEMO_STATIC_H
#define SIMPLE_N64_DEMO_STATIC_H

#define STATIC_SEGMENT 1
#define CFB_SEGMENT 2

#define SCREEN_HT 240
#define SCREEN_WD 320

// Size of each CPU thread stack, in bytes.
#define STACKSIZE 0x2000

#define GLIST_LEN 2048
// The spec preprocessor needs the constants above, not the C declarations below.
#ifdef _LANGUAGE_C

// Per-frame matrices and graphics commands, flushed together before starting the RSP.
typedef struct {
  Mtx projection;
  Mtx translate;
  Mtx modeling;
  Mtx rotate;
  Mtx roll;
  Mtx pitch;
  Gfx glist[GLIST_LEN];
} Dynamic;

extern Dynamic dynamic;

// Display lists stored in the static ROM segment.
extern Gfx rspinit_dl[];
extern Gfx rdpinit_dl[];
extern Gfx clearcfb_dl[];
extern Gfx clearzbuffer_dl[];
extern Gfx shade_cube_dl[];
extern Gfx shadetri_simple_dl[];

// RSP scratch buffers. RDP_OUTPUT_LEN is a count of 64-bit words.
#define RDP_OUTPUT_LEN (4096 * 16)
extern u64 dram_stack[];
extern u64 rdp_output[];

// Depth buffer, two physical color buffers, and the RSP color buffer segment.
extern u16 zbuffer[];
extern u16 cfb[][SCREEN_WD * SCREEN_HT];
extern u16 rsp_cfb[];

#endif /* _LANGUAGE_C */

#endif // SIMPLE_N64_DEMO_STATIC_H
