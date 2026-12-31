/* Matrix stack used by the RSP while processing a graphics task. */
#include <ultra64.h>

u64 dram_stack[SP_DRAM_STACK_SIZE64] __attribute__((aligned(16)));
