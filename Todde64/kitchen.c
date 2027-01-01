/* Build the kitchen furniture from 3D boxes and check collisions against the same geometry. */
#include "kitchen.h"

/* The position is the lower rear corner of a box, in world centimeters.
 * Width, height and depth extend along +X, +Y and +Z respectively.
 */
typedef struct {
  s16 x, y, z;
  s16 width, height, depth;
  u8 shade;
} Box;

/* Place furniture within the kitchen.
 * Each row contains X, Y, Z, width, height, depth and shade.
 */
static const Box furniture[] = {
  /* Rear cabinet plinth, body and dark worktop. */
  { -287, 0, -178, 420, 10, 51, 72 },
  { -292, 10, -178, 430, 76, 57, 185 },
  { -294, 86, -178, 434, 4, 65, 54 },

  /* Six white base cabinet doors, leaving the center space for the oven. */
  { -291, 12, -121, 59, 72, 4, 234 },
  { -230, 12, -121, 59, 72, 4, 234 },
  { -169, 12, -121, 59, 72, 4, 234 },
  { -47, 12, -121, 59, 72, 4, 234 },
  { 14, 12, -121, 59, 72, 4, 234 },
  { 75, 12, -121, 59, 72, 4, 234 },

  /* Base cabinet handles. */
  { -275, 76, -117, 27, 3, 3, 110 },
  { -214, 76, -117, 27, 3, 3, 110 },
  { -153, 76, -117, 27, 3, 3, 110 },
  { -31, 76, -117, 27, 3, 3, 110 },
  { 30, 76, -117, 27, 3, 3, 110 },
  { 91, 76, -117, 27, 3, 3, 110 },

  /* Black built-in oven: surround, glass door, control panel and handle. */
  { -108, 12, -121, 59, 72, 5, 28 },
  { -103, 18, -116, 49, 48, 1, 44 },
  { -108, 73, -116, 59, 10, 2, 112 },
  { -101, 76, -114, 7, 5, 2, 34 },
  { -63, 76, -114, 7, 5, 2, 34 },
  { -102, 67, -116, 47, 3, 4, 182 },

  /* Induction hob and four cooking zones above the oven. */
  { -110, 90, -169, 63, 2, 48, 22 },
  { -101, 92, -163, 18, 1, 14, 43 },
  { -72, 92, -163, 18, 1, 14, 43 },
  { -101, 92, -141, 18, 1, 14, 43 },
  { -72, 92, -141, 18, 1, 14, 43 },

  /* Upper cupboards, with space to their right for a window. */
  { -292, 142, -178, 244, 65, 32, 185 },
  { -291, 143, -146, 59, 63, 4, 234 },
  { -230, 143, -146, 59, 63, 4, 234 },
  { -169, 143, -146, 59, 63, 4, 234 },
  { -108, 143, -146, 59, 63, 4, 234 },
  { -275, 148, -142, 27, 3, 3, 110 },
  { -214, 148, -142, 27, 3, 3, 110 },
  { -153, 148, -142, 27, 3, 3, 110 },
  { -92, 148, -142, 27, 3, 3, 110 },

  /* Double stainless steel sink with two recessed bowls and a raised rim. */
  { -20, 90, -165, 138, 1, 47, 105 },
  { -20, 91, -165, 138, 3, 5, 194 },
  { -20, 91, -123, 138, 3, 5, 194 },
  { -20, 91, -160, 5, 3, 37, 194 },
  { 113, 91, -160, 5, 3, 37, 194 },
  { 46, 91, -160, 6, 3, 37, 194 },

  /* Faucet and spout between the bowls. */
  { 46, 90, -172, 7, 24, 6, 183 },
  { 46, 110, -166, 7, 4, 17, 183 },
  { 46, 106, -153, 7, 4, 4, 183 },

  /* Window frame, glass and horizontal blinds above the sink. */
  { -35, 115, -178, 170, 94, 3, 108 },
  { -35, 115, -175, 170, 6, 7, 238 },
  { -35, 203, -175, 170, 6, 7, 238 },
  { -35, 121, -175, 6, 82, 7, 238 },
  { 129, 121, -175, 6, 82, 7, 238 },
  { 47, 121, -175, 6, 82, 7, 238 },
  { -29, 194, -168, 158, 8, 2, 231 },
  { -29, 183, -168, 158, 8, 2, 231 },
  { -29, 172, -168, 158, 8, 2, 231 },
  { -29, 161, -168, 158, 8, 2, 231 },
  { -29, 150, -168, 158, 8, 2, 231 },

  /* Stainless steel fridge and freezer with separate doors and tall handles. */
  { 155, 0, -178, 130, 200, 74, 164 },
  { 156, 5, -104, 63, 191, 6, 202 },
  { 221, 5, -104, 63, 191, 6, 192 },
  { 211, 72, -98, 4, 72, 4, 100 },
  { 224, 72, -98, 4, 72, 4, 100 },

  /* The island stands over the transition between stone and oak flooring.
   * Leave an aisle between the island and the rear kitchen cabinets.
   */
  { -337, 0, -1, 62, 10, 136, 72 },
  { -342, 10, -6, 72, 76, 146, 218 },
  { -348, 86, -10, 82, 4, 154, 54 },

  /* Island cabinet doors and handles face into the kitchen aisle (+X). */
  { -270, 12, -4, 4, 72, 46, 234 },
  { -270, 12, 44, 4, 72, 46, 234 },
  { -270, 12, 92, 4, 72, 46, 234 },
  { -266, 76, 7, 3, 3, 24, 110 },
  { -266, 76, 55, 3, 3, 24, 110 },
  { -266, 76, 103, 3, 3, 24, 110 },
};

#define BOX_COUNT (sizeof(furniture) / sizeof(furniture[0]))
#define BOX_FACES 6

static Vtx furnitureVertices[BOX_COUNT][BOX_FACES][4];
static Gfx furnitureCommands[BOX_COUNT * BOX_FACES * 2 + 1];

/******************************************************************************/

/* A box has eight corners and six rectangular faces.
 *
 *      4--------5
 *     /|       /|
 *    7--------6 |  +Y
 *    | 0------|-1
 *    |/       |/
 *    3--------2    +X
 *   +Z
 *
 * Vertices are duplicated per face so each face can use its own color.
 * Darken the sides to suggest lighting without calculating it every frame.
 */
static void
buildBox(const Box *box, Vtx vertices[BOX_FACES][4])
{
  const s16 x0 = box->x, x1 = x0 + box->width;
  const s16 y0 = box->y, y1 = y0 + box->height;
  const s16 z0 = box->z, z1 = z0 + box->depth;
  const s16 corners[8][3] = {
    { x0, y0, z0 }, { x1, y0, z0 }, { x1, y0, z1 }, { x0, y0, z1 },
    { x0, y1, z0 }, { x1, y1, z0 }, { x1, y1, z1 }, { x0, y1, z1 },
  };

  /* All faces point outward. The order matches the two triangles drawn below. */
  static const u8 faces[BOX_FACES][4] = {
    { 4, 5, 6, 7 }, /* Top */
    { 0, 3, 2, 1 }, /* Bottom */
    { 3, 7, 6, 2 }, /* Front */
    { 0, 1, 5, 4 }, /* Rear */
    { 1, 2, 6, 5 }, /* Right */
    { 0, 4, 7, 3 }, /* Left */
  };
  static const u8 light[BOX_FACES] = { 100, 60, 94, 70, 77, 85 };

  for (unsigned face = 0; face < BOX_FACES; ++face) {
    const u8 shade = box->shade * light[face] / 100;
    for (unsigned vertex = 0; vertex < 4; ++vertex) {
      const s16 *position = corners[faces[face][vertex]];
      vertices[face][vertex] = (Vtx) { .v = {
                                           .ob = { position[0], position[1], position[2] },
                                           .cn = { shade, shade, shade, 255 },
                                       } };
    }
  }
}

/******************************************************************************/

/* Generate the furniture geometry once and keep its display list in RAM. */
void
initKitchen(void)
{
  Gfx *commands = furnitureCommands;
  for (unsigned box = 0; box < BOX_COUNT; ++box) {
    buildBox(&furniture[box], furnitureVertices[box]);
    for (unsigned face = 0; face < BOX_FACES; ++face) {
      gSPVertex(commands++, OS_K0_TO_PHYSICAL(furnitureVertices[box][face]), 4, 0);
      gSP2Triangles(commands++, 0, 3, 1, 0, 1, 3, 2, 0);
    }
  }
  gSPEndDisplayList(commands++);
}

/* Test a floor-level body against the furniture boxes.
 * Ignore anything above the body's height, such as the upper cupboards.
 * Approximate the body as a square on the floor, with radius as its half-width.
 */
bool
kitchenBlocks(f32 x, f32 z, f32 radius, f32 height)
{
  for (unsigned i = 0; i < BOX_COUNT; ++i) {
    const Box *box = &furniture[i];
    if (box->y >= height) {
      continue;
    }

    if (x + radius > box->x && x - radius < box->x + box->width && z + radius > box->z &&
        z - radius < box->z + box->depth) {
      return true;
    }
  }

  return false;
}

Gfx *
drawKitchen(Gfx *commands)
{
  gSPDisplayList(commands++, OS_K0_TO_PHYSICAL(furnitureCommands));
  return commands;
}
