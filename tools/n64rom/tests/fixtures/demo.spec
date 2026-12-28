// Exercises macro expansion, quoted object paths, and segment order within a wave.

#include <layout.h>

beginseg
  name "data"
  number DATA_SEGMENT
  include "$(ROOT)/data file.o"
endseg

beginseg
  name "main"
  flags BOOT OBJECT
  address MAIN_ADDRESS
  entry start
  stack mainStack + STACK_SIZE
  include "main.o"
endseg

beginwave
  name "demo"
  include "main"
  include "data"
endwave
