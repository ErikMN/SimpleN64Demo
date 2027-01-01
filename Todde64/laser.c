/* Move a laser dot through the room and render it as a small illuminated spot on the floor. */
#include "laser.h"

#define LASER_RADIUS 16
#define LASER_DIAGONAL 11
#define CATCH_RADIUS 32.0F
#define RESPAWN_DISTANCE 160.0F

typedef struct {
  f32 x, z;
} LaserPoint;

/* The dot follows a route through open floor space, including the aisle behind the island.
 * Keep enough clearance from furniture so Todde can reach every point on the route.
 */
static const LaserPoint route[] = {
  { 120.0F, 75.0F },   { 220.0F, 105.0F },  { 220.0F, -40.0F },  { -420.0F, -65.0F }, { -455.0F, 100.0F },
  { -405.0F, 125.0F }, { -410.0F, -65.0F }, { -180.0F, -65.0F }, { -130.0F, 110.0F },
};

#define WAYPOINT_COUNT (sizeof(route) / sizeof(route[0]))

static LaserPoint position;
static unsigned nextWaypoint;
static bool clockwise;
static f32 speed;
static u32 randomState;
static Vtx laserVertices[9];

/******************************************************************************/

/* A small xorshift generator is sufficient for gameplay randomness.
 * Its state must be nonzero, and the round start time supplies a different seed each round.
 */
static u32
nextRandom(void)
{
  randomState ^= randomState << 13;
  randomState ^= randomState >> 17;
  randomState ^= randomState << 5;
  return randomState;
}

/* Follow either neighboring waypoint so the dot cannot cut through furniture.
 * Occasionally reverse course and pick a new speed when reaching a waypoint.
 */
static void
chooseNextWaypoint(unsigned waypoint)
{
  static const f32 speeds[] = { 90.0F, 120.0F, 150.0F };
  const u32 random = nextRandom();

  if ((random & 3U) == 0) {
    clockwise = !clockwise;
  }

  nextWaypoint = (waypoint + (clockwise ? 1 : WAYPOINT_COUNT - 1)) % WAYPOINT_COUNT;
  speed = speeds[(random >> 8) % (sizeof(speeds) / sizeof(speeds[0]))];
}

void
initLaser(void)
{
  randomState = (u32)osGetTime() | 1U;
  clockwise = (nextRandom() & 1U) != 0;
  position = route[0];
  chooseNextWaypoint(0);
}

/* Move toward the next waypoint at the selected speed.
 * Carry any remaining time into the next segment so the dot does not pause at corners.
 */
void
updateLaser(f32 seconds)
{
  while (seconds > 0.0F) {
    const f32 dx = route[nextWaypoint].x - position.x;
    const f32 dz = route[nextWaypoint].z - position.z;
    const f32 distance = sqrtf(dx * dx + dz * dz);
    const f32 travel = speed * seconds;

    if (travel < distance) {
      position.x += dx * travel / distance;
      position.z += dz * travel / distance;
      break;
    }

    seconds -= distance / speed;
    position = route[nextWaypoint];
    chooseNextWaypoint(nextWaypoint);
  }
}

/* The dot is caught when Todde's position is close enough to its center.
 * Start it again at a randomly selected waypoint far enough away from Todde.
 */
bool
catchLaser(f32 x, f32 z)
{
  const f32 dx = position.x - x;
  const f32 dz = position.z - z;

  if (dx * dx + dz * dz > CATCH_RADIUS * CATCH_RADIUS) {
    return false;
  }

  const unsigned start = nextRandom() % WAYPOINT_COUNT;
  for (unsigned i = 0; i < WAYPOINT_COUNT; ++i) {
    const unsigned waypoint = (start + i) % WAYPOINT_COUNT;
    const f32 spawnX = route[waypoint].x - x;
    const f32 spawnZ = route[waypoint].z - z;

    if (spawnX * spawnX + spawnZ * spawnZ >= RESPAWN_DISTANCE * RESPAWN_DISTANCE) {
      position = route[waypoint];
      chooseNextWaypoint(waypoint);
      return true;
    }
  }

  return false;
}

/******************************************************************************/

/* An octagon made of eight triangles approximates a circular spot.
 * The center is brighter than the edges, using the RDP's interpolated vertex colors.
 * Raise it slightly above the floor to avoid depth conflicts with the tiles.
 */
Gfx *
drawLaser(Gfx *commands)
{
  static const s16 offsets[8][2] = {
    { -LASER_DIAGONAL, -LASER_DIAGONAL }, { 0, -LASER_RADIUS },
    { LASER_DIAGONAL, -LASER_DIAGONAL },  { LASER_RADIUS, 0 },
    { LASER_DIAGONAL, LASER_DIAGONAL },   { 0, LASER_RADIUS },
    { -LASER_DIAGONAL, LASER_DIAGONAL },  { -LASER_RADIUS, 0 },
  };

  laserVertices[0] = (Vtx) { .v = { .ob = { position.x, 3, position.z }, .cn = { 255, 220, 180, 255 } } };
  for (unsigned i = 0; i < 8; ++i) {
    laserVertices[i + 1] = (Vtx) { .v = {
                                       .ob = { position.x + offsets[i][0], 3, position.z + offsets[i][1] },
                                       .cn = { 255, 0, 0, 255 },
                                   } };
  }

  gSPVertex(commands++, OS_K0_TO_PHYSICAL(laserVertices), 9, 0);
  gSP2Triangles(commands++, 0, 2, 1, 0, 0, 3, 2, 0);
  gSP2Triangles(commands++, 0, 4, 3, 0, 0, 5, 4, 0);
  gSP2Triangles(commands++, 0, 6, 5, 0, 0, 7, 6, 0);
  gSP2Triangles(commands++, 0, 8, 7, 0, 0, 1, 8, 0);
  return commands;
}
