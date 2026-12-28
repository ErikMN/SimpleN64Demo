// Includes a bad placement rule from a header to test where the error is reported.

beginseg
name "code"
flags BOOT OBJECT
entry start
stack 0x80020000
include "code.o"
endseg
#include "headers/bad placement.h"
beginwave name "demo" include "code" include "stage01" endwave
