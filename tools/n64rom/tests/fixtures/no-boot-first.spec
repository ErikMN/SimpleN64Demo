// Contains a wave with no BOOT segment, which the linker script generator must reject.

beginseg
  name "data"
  flags OBJECT
  number 2
  include "data.o"
endseg

beginwave
  name "demo"
  include "data"
endwave
