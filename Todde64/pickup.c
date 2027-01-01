/* Animate, render and collect a 3D fish treat floating above the kitchen floor. */
#include "pickup.h"

#define PICKUP_HEIGHT 26.0F
#define PICKUP_RADIUS 35.0F
#define SPAWN_DISTANCE 100.0F
#define ROTATION_SPEED 4.0F
#define SPAWN_MIN_SECONDS 5U
#define SPAWN_MAX_SECONDS 15U
#define FULL_TURN 6.28318530718F

typedef struct {
  f32 x, z;
} PickupPosition;

/* Open spots on both the stone floor and the oak floor, clear of furniture. */
static const PickupPosition locations[] = {
  { 130.0F, 130.0F }, { 220.0F, 40.0F }, { 60.0F, -35.0F }, { -140.0F, 95.0F }, { -420.0F, 90.0F }, { -450.0F, -70.0F },
};

#define LOCATION_COUNT (sizeof(locations) / sizeof(locations[0]))

typedef struct {
  s16 x, y, z;
  u8 r, g, b;
} FishVertex;

/* The fish consists of a diamond-shaped body, a triangular tail and an eye on each side.
 * Vertex colors give the golden treat depth without requiring a texture or lights.
 *
 *        2
 *       / \
 *  7   /   \
 *  |\ /     \
 *  | 1------0  Nose
 *  |/ \     /
 *  8   \   /
 *       \ /
 *        3
 */
static const FishVertex fish[] = {
  /* Body: nose, tail base, top, bottom and the two outward-facing sides. */
  { 24, 0, 0, 255, 215, 72 },
  { -16, 0, 0, 222, 125, 22 },
  { 0, 12, 0, 255, 240, 136 },
  { 0, -12, 0, 168, 77, 12 },
  { 0, 0, 7, 255, 184, 36 },
  { 0, 0, -7, 255, 184, 36 },

  /* Tail, with a little thickness so it remains visible from the edge. */
  { -15, 0, 2, 230, 150, 25 },
  { -29, 11, 2, 255, 205, 48 },
  { -29, -11, 2, 184, 88, 14 },
  { -15, 0, -2, 230, 150, 25 },
  { -29, 11, -2, 255, 205, 48 },
  { -29, -11, -2, 184, 88, 14 },

  /* Dark eyes sit just outside the sloping body faces. */
  { 10, 2, 4, 45, 28, 12 },
  { 16, 2, 3, 45, 28, 12 },
  { 12, 6, 2, 45, 28, 12 },
  { 10, 2, -4, 45, 28, 12 },
  { 16, 2, -3, 45, 28, 12 },
  { 12, 6, -2, 45, 28, 12 },
};

#define VERTEX_COUNT (sizeof(fish) / sizeof(fish[0]))

_Static_assert(VERTEX_COUNT <= 32, "Fish must fit in one RSP vertex load");

static Vtx vertices[VERTEX_COUNT];

/* Two triangles are submitted together by gSP2Triangles. */
static const u8 triangles[][3] = {
  { 0, 2, 4 },   { 1, 4, 2 },  { 0, 4, 3 },  { 1, 3, 4 },   { 0, 5, 2 },    { 1, 2, 5 },
  { 0, 3, 5 },   { 1, 5, 3 },  { 6, 7, 8 },  { 9, 11, 10 }, { 6, 9, 10 },   { 6, 10, 7 },
  { 7, 10, 11 }, { 7, 11, 8 }, { 8, 11, 9 }, { 8, 9, 6 },   { 12, 13, 14 }, { 15, 17, 16 },
};

#define TRIANGLE_COUNT (sizeof(triangles) / sizeof(triangles[0]))

_Static_assert(TRIANGLE_COUNT % 2 == 0, "Fish triangles must be submitted in pairs");

static PickupPosition pickupPosition;
static bool available;
static u32 spawnDelay;
static f32 angle;

/******************************************************************************/

void
initPickup(void)
{
  available = false;
  angle = 0.0F;

  /* The round start time selects a delay between five and fifteen seconds. */
  const u32 range = SPAWN_MAX_SECONDS - SPAWN_MIN_SECONDS + 1;
  spawnDelay = (SPAWN_MIN_SECONDS + (u32)osGetTime() % range) * 1000000U;
}

/* Start at a random location in the list and skip spots too close to Todde.
 * This prevents the treat from appearing directly underneath the player.
 */
static void
spawnPickup(f32 x, f32 z)
{
  /* Mix the timer bits so regularly spaced retraces do not favor a particular spot. */
  const u32 ticks = (u32)osGetTime();
  const unsigned start = (ticks ^ (ticks >> 16)) % LOCATION_COUNT;
  for (unsigned i = 0; i < LOCATION_COUNT; ++i) {
    const PickupPosition candidate = locations[(start + i) % LOCATION_COUNT];
    const f32 dx = candidate.x - x;
    const f32 dz = candidate.z - z;

    if (dx * dx + dz * dz >= SPAWN_DISTANCE * SPAWN_DISTANCE) {
      pickupPosition = candidate;
      available = true;
      return;
    }
  }
}

void
updatePickup(f32 seconds, u32 elapsed, f32 x, f32 z)
{
  /* Use actual elapsed microseconds for spawning, even if a frame was delayed. */
  if (spawnDelay > 0) {
    if (elapsed < spawnDelay) {
      spawnDelay -= elapsed;
      return;
    }

    spawnDelay = 0;
    spawnPickup(x, z);
  }

  if (available) {
    angle += ROTATION_SPEED * seconds;
    if (angle >= FULL_TURN) {
      angle -= FULL_TURN;
    }
  }
}

/* Collect the treat when Todde is within reach of its position on the floor. */
bool
collectPickup(f32 x, f32 z)
{
  const f32 dx = x - pickupPosition.x;
  const f32 dz = z - pickupPosition.z;

  if (available && dx * dx + dz * dz <= PICKUP_RADIUS * PICKUP_RADIUS) {
    available = false;
    return true;
  }

  return false;
}

/******************************************************************************/

/* Rotate the model around the vertical Y axis and bob it gently above the floor.
 * Transform the vertices here rather than during game updates so the RSP never reads changing data.
 */
Gfx *
drawPickup(Gfx *commands)
{
  if (!available) {
    return commands;
  }

  const f32 sine = sinf(angle);
  const f32 cosine = cosf(angle);
  const f32 height = PICKUP_HEIGHT + 4.0F * sine;

  for (unsigned i = 0; i < VERTEX_COUNT; ++i) {
    const FishVertex *v = &fish[i];
    vertices[i] = (Vtx) { .v = {
                              .ob = { pickupPosition.x + v->x * cosine - v->z * sine,
                                      height + v->y,
                                      pickupPosition.z + v->x * sine + v->z * cosine },
                              .cn = { v->r, v->g, v->b, 255 },
                          } };
  }

  gSPVertex(commands++, OS_K0_TO_PHYSICAL(vertices), VERTEX_COUNT, 0);
  for (unsigned i = 0; i < TRIANGLE_COUNT; i += 2) {
    const u8 *a = triangles[i];
    const u8 *b = triangles[i + 1];
    gSP2Triangles(commands++, a[0], a[1], a[2], 0, b[0], b[1], b[2], 0);
  }

  return commands;
}
