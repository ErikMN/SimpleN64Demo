/* Generate and play a short arcade sound through the N64 audio interface. */
#include <stdbool.h>
#include <ultra64.h>
#include <PR/rcp.h>
#include "sound.h"

#define SAMPLE_RATE 24000
#define LASER_SOUND_FRAMES (SAMPLE_RATE / 10)
#define TWO_PI 6.283185307F

/* The audio interface reads interleaved signed 16-bit left and right samples from RAM.
 * DMA requires an 8-byte aligned address and a length divisible by 8.
 */
static s16 laserSound[LASER_SOUND_FRAMES][2] __attribute__((aligned(8)));
static bool soundReady;

/******************************************************************************/

/* Generate a rising chirp once at startup, rather than calculating samples during gameplay. */
void
initSound(void)
{
  const s32 rate = osAiSetFrequency(SAMPLE_RATE);
  if (rate <= 0) {
    return;
  }

  f32 phase = 0.0F;
  for (int i = 0; i < LASER_SOUND_FRAMES; ++i) {
    const f32 progress = (f32)i / (LASER_SOUND_FRAMES - 1);
    const f32 frequency = 650.0F + 950.0F * progress;
    phase += TWO_PI * frequency / rate;

    /* Fade in quickly and decay to zero to avoid clicks at the buffer boundaries. */
    const f32 attack = i < 64 ? i / 64.0F : 1.0F;
    const f32 decay = 1.0F - progress;
    const f32 wave = sinf(phase) + 0.2F * sinf(2.0F * phase);
    const s16 sample = (s16)(9000.0F * wave * attack * decay * decay);
    laserSound[i][0] = sample;
    laserSound[i][1] = sample;
  }

  /* Write the generated samples to RAM before the audio DMA reads them. */
  osWritebackDCache(laserSound, sizeof(laserSound));
  soundReady = true;
}

/* Submit an existing PCM buffer directly to the audio interface.
 * Skip the sound if audio is already playing so effects never block the game.
 */
void
playLaserSound(void)
{
  if (soundReady && !(osAiGetStatus() & AI_STATUS_DMA_BUSY)) {
    osAiSetNextBuffer(laserSound, sizeof(laserSound));
  }
}
