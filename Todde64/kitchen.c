/* Build the kitchen cabinets and worktops from simple 3D boxes. */
#include "kitchen.h"

/* The position is the lower rear corner of a box, in world centimeters.
 * Width, height and depth extend along +X, +Y and +Z respectively.
 */
typedef struct {
  s16 x, y, z;
  s16 width, height, depth;
  u8 shade;
} Box;

/* Leave the right end of the rear wall free for the fridge.
 * Recess the cabinet body behind the doors and worktop.
 */
static const Box furniture[] = {
  /* Rear cabinet plinth, body and dark worktop. */
  { -287, 0, -178, 420, 10, 51, 72 },
  { -292, 10, -178, 430, 76, 57, 185 },
  { -294, 86, -178, 434, 4, 65, 54 },

  /* Seven white base cabinet doors with small metal handles. */
  { -291, 12, -121, 59, 72, 4, 234 },
  { -230, 12, -121, 59, 72, 4, 234 },
  { -169, 12, -121, 59, 72, 4, 234 },
  { -108, 12, -121, 59, 72, 4, 234 },
  { -47, 12, -121, 59, 72, 4, 234 },
  { 14, 12, -121, 59, 72, 4, 234 },
  { 75, 12, -121, 59, 72, 4, 234 },
  { -275, 76, -117, 27, 3, 3, 110 },
  { -214, 76, -117, 27, 3, 3, 110 },
  { -153, 76, -117, 27, 3, 3, 110 },
  { -92, 76, -117, 27, 3, 3, 110 },
  { -31, 76, -117, 27, 3, 3, 110 },
  { 30, 76, -117, 27, 3, 3, 110 },
  { 91, 76, -117, 27, 3, 3, 110 },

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

Gfx *
drawKitchen(Gfx *commands)
{
  gSPDisplayList(commands++, OS_K0_TO_PHYSICAL(furnitureCommands));
  return commands;
}
