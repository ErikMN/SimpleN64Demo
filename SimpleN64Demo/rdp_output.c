/* Memory for graphics commands transferred from the RSP to the RDP in FIFO mode. */
#include "static.h"

/* Keep the buffer aligned to a CPU cache line, since the RSP writes to it. */
u64 rdp_output[RDP_OUTPUT_LEN] __attribute__((aligned(16)));
