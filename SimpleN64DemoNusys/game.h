/* Model initialization, rendering and controller updates. */
#ifndef SIMPLE_N64_DEMO_NUSYS_GAME_H
#define SIMPLE_N64_DEMO_NUSYS_GAME_H

#include <stdbool.h>

void initGame(void);
void makeDL(bool controllerConnected);
void updateGame(void);

#endif /* SIMPLE_N64_DEMO_NUSYS_GAME_H */
