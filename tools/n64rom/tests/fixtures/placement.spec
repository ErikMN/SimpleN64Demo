beginseg
  name "code"
  flags BOOT OBJECT
  entry boot
  stack 0x80010000
  include "boot.o"
endseg

beginseg
  name "data"
  flags OBJECT
  after "code"
  align 64
  maxsize 0x200
  include "data.o"
endseg

beginwave
  name "placement"
  include "code"
  include "data"
endwave
