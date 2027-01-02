/* Update and render the 3D kitchen, and manage the timed game round. */
#ifndef TODDE64_SCENE_H
#define TODDE64_SCENE_H

#include <stdbool.h>
#include <ultra64.h>

#define SCREEN_WIDTH 320
#define SCREEN_HEIGHT 240

typedef enum {
  ROUND_READY,
  ROUND_PLAYING,
  ROUND_OVER,
  ROUND_PAUSED,
} RoundState;

void initScene(void);
void startRound(void);
void pauseRound(void);
void resumeRound(void);
void returnToTitle(void);
void cycleCamera(void);
void updateScene(s8 stickX, s8 stickY, u64 elapsed);
RoundState getRoundState(void);
unsigned getScore(void);
unsigned getBestScore(void);
bool isNewRecord(void);
unsigned getTimeLeft(void);

/* Append the scene commands and return the next free display list entry. */
Gfx *drawScene(Gfx *commands);

#endif
