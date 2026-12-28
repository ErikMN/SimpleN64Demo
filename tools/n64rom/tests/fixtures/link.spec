// Checks script generation for a fixed BOOT address and a numbered data segment.

beginseg
  name "data"
  flags OBJECT
  number 2
  include "assets/data file.o"
endseg

beginseg
  name "code"
  flags BOOT OBJECT
  address 0x80002500
  entry boot
  stack stack + 0x1000
  include "main.o"
endseg

beginwave
  name "demo"
  include "code"
  include "data"
endwave
