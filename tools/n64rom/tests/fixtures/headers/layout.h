// Supplies layout constants and checks that the preprocessor uses makerom mode.

#if !defined(_LANGUAGE_MAKEROM) || defined(_LANGUAGE_C)
#error Expected makerom mode
#endif

#define DATA_SEGMENT 2
#define MAIN_ADDRESS 0x80000400
#define STACK_SIZE 0x1000
