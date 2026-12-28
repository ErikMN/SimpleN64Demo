// Tests unquoted object paths and wave names passed in through macros.

beginseg
  name "main"
  flags BOOT OBJECT
  include OBJECT
endseg

beginwave
  name NAME
  include "main"
endwave
