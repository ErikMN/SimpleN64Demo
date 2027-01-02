/* Generate and play short arcade sound effects through the N64 audio interface. */
#include <stdbool.h>
#include <ultra64.h>
#include <PR/rcp.h>
#include "sound.h"

#define SAMPLE_RATE 24000
#define LASER_SOUND_FRAMES (SAMPLE_RATE / 10)
#define FISH_SOUND_FRAMES (2 * LASER_SOUND_FRAMES)
#define ROUND_OVER_SOUND_FRAMES (SAMPLE_RATE / 5)
#define TWO_PI 6.283185307F

/* The audio interface reads interleaved signed 16-bit left and right samples from RAM.
 * DMA requires an 8-byte aligned address and a length divisible by 8.
 */
static s16 laserSound[LASER_SOUND_FRAMES][2] __attribute__((aligned(8)));
static s16 fishSound[FISH_SOUND_FRAMES][2] __attribute__((aligned(8)));
static s16 roundOverSound[ROUND_OVER_SOUND_FRAMES][2] __attribute__((aligned(8)));
static bool soundReady;
static bool roundOverPending;

/******************************************************************************/

/* Fill a stereo buffer with a sweep between two frequencies and a short volume envelope. */
static void
generateChirp(s16 samples[][2], int frames, s32 rate, f32 startFrequency, f32 endFrequency)
{
  f32 phase = 0.0F;
  for (int i = 0; i < frames; ++i) {
    const f32 progress = (f32)i / (frames - 1);
    const f32 frequency = startFrequency + (endFrequency - startFrequency) * progress;
    phase += TWO_PI * frequency / rate;

    /* Fade in quickly and decay to zero to avoid clicks at the buffer boundaries. */
    const f32 attack = i < 64 ? i / 64.0F : 1.0F;
    const f32 decay = 1.0F - progress;
    const f32 wave = sinf(phase) + 0.2F * sinf(2.0F * phase);
    const s16 sample = (s16)(9000.0F * wave * attack * decay * decay);
    samples[i][0] = sample;
    samples[i][1] = sample;
  }
}

/* Generate the sounds once at startup, rather than calculating samples during gameplay. */
void
initSound(void)
{
  const s32 rate = osAiSetFrequency(SAMPLE_RATE);
  if (rate <= 0) {
    return;
  }

  generateChirp(laserSound, LASER_SOUND_FRAMES, rate, 650.0F, 1600.0F);

  /* Two successive chirps at higher pitches distinguish the fish from the laser. */
  generateChirp(fishSound, FISH_SOUND_FRAMES / 2, rate, 1000.0F, 1700.0F);
  generateChirp(fishSound + FISH_SOUND_FRAMES / 2, FISH_SOUND_FRAMES / 2, rate, 1400.0F, 2100.0F);

  generateChirp(roundOverSound, ROUND_OVER_SOUND_FRAMES, rate, 850.0F, 280.0F);

  /* Write the generated samples to RAM before the audio DMA reads them. */
  osWritebackDCache(laserSound, sizeof(laserSound));
  osWritebackDCache(fishSound, sizeof(fishSound));
  osWritebackDCache(roundOverSound, sizeof(roundOverSound));
  soundReady = true;
}

/* The audio interface can queue a second buffer while the first is playing.
 * This allows both effects to play if Todde catches the laser and fish together.
 */
static bool
playSound(void *samples, u32 size)
{
  if (soundReady && !(osAiGetStatus() & AI_STATUS_FIFO_FULL)) {
    return osAiSetNextBuffer(samples, size) == 0;
  }
  return false;
}

void
playLaserSound(void)
{
  playSound(laserSound, sizeof(laserSound));
}

void
playFishSound(void)
{
  playSound(fishSound, sizeof(fishSound));
}

/* If both audio buffers are occupied, retry the round-over sound on the next retrace. */
void
playRoundOverSound(void)
{
  roundOverPending = soundReady && !playSound(roundOverSound, sizeof(roundOverSound));
}

/* Do not submit a delayed round-over sound after a new round has started. */
void
updateSound(bool roundOver)
{
  if (roundOverPending && (!roundOver || playSound(roundOverSound, sizeof(roundOverSound)))) {
    roundOverPending = false;
  }
}
