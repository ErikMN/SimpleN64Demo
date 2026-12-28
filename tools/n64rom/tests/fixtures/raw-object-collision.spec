// Uses raw.o as an input to check that it cannot collide with the generated RAW object.

beginseg name code flags BOOT OBJECT entry boot stack 0x80010000 include "./raw.o" endseg
beginseg name asset flags RAW include "asset.bin" endseg
beginwave name demo include code include asset endwave
