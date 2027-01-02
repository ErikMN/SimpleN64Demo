/* Initialize the audio interface and play the game's short sound effects. */
#ifndef TODDE64_SOUND_H
#define TODDE64_SOUND_H

#include <stdbool.h>

void initSound(void);
void playLaserSound(void);
void playFishSound(void);
void playRoundOverSound(void);
void updateSound(bool roundOver);

#endif
