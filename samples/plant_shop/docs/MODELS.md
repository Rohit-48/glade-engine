# Models for the plant shop

Every model exists as a placeholder in `assets/models`. Export yours over the same file name and it shows up while the
game runs. The scripts in `blender/` never overwrite an existing file.

## Rules for all models
- 1 unit is 1 metre. In Blender, Z is up and the front faces -Y. Export as glTF binary (`.glb`) with "+Y up" on.
- Apply scale and rotation. The origin is where the object touches what it stands on, unless the table says otherwise.
- Flat colours in the material's base colour, no textures needed. The ink lines and shading steps come from the engine.
- A line is drawn between two materials, at the edge of an object, and at bends sharper than about 40 degrees. Use smooth
  shading for round things, or every face gets its own line.
- Material names with a meaning: `foliage` (thin leaves, seen from both sides, move in the wind), `glow` (shines),
  `window` (see-through pane). Add anything after a dot: `foliage.fern_a`.
- Sizes are width x height x depth. A few centimetres more or less do no harm.

## Ship and room

| File | Size | Notes |
|---|---|---|
| `ship` | 11.6 x 4.7 x 5.9 | Outer hull with landing feet. Its origin is on the shop's floor, the ground is at -1.35. The window opening must fit `ship_window` |
| `ship_window` | 8.5 x 2.2 x 4.1 | Only the pane, one layer, material `window` |
| `room` | 11.2 x 3.2 x 5.4 | Floor, walls and ribs, seen from inside. Same origin as `ship` |
| `door` | 1.54 x 2.25 x 0.64 | Frame and two panels. Stage 2 needs the panels as files of their own, so they can slide |
| `ground` | 120 x 0.3 x 120 | Slabs and landing pad |
| `roof_unit` | 2.5 x 0.7 x 1.3 | On the roof |
| `antenna` | 0.7 x 1.2 x 0.7 | On the roof |
| `planter` | 2.6 x 0.45 x 0.9 | Outside |
| `shrub` | 1.1 x 0.8 x 1.1 | Outside, 30 copies: keep it light |

## Furniture and tools

| File | Size | Notes |
|---|---|---|
| `workbench` | 2.4 x 1.0 x 0.95 | Potting table, top at 0.87 |
| `counter` | 1.85 x 0.96 x 0.92 | Customers stand in front (-Y) |
| `register` | 0.36 x 0.31 x 0.31 | On the counter |
| `shelf` | 1.5 x 1.5 x 0.42 | Three boards. Another one can be bought in stage 3 |
| `wall_shelf` | 1.3 x 0.21 x 0.29 | Origin under the board, at the wall. Pots stand 0.035 higher |
| `window_bench` | 3.6 x 0.49 x 0.63 | Flat top for pots |
| `seed_cabinet` | 1.25 x 1.52 x 0.58 | Drawers with coloured labels |
| `water_tank` | 0.66 x 1.16 x 0.81 | |
| `watering_can` | 0.47 x 0.25 x 0.23 | Carried: origin at the bottom, spout towards -X |
| `soil_bin`, `compost_bin` | 0.73 x 0.81 x 0.58, 0.52 x 0.65 x 0.52 | |
| `crate` | 0.56 x 0.32 x 0.40 | Can be stacked |
| `console`, `wall_parts`, `pipes` | 1.15 x 0.86, 1.2 x 0.78, 1.33 x 1.19 | Wall decoration, about 0.1 to 0.4 deep, back at the wall |
| `strip_light` | 0.98 x 0.10 x 0.07 | Material `glow` |
| `mat`, `rug` | 1.5 x 0.8, 2.1 x 1.7 | Flat, under 0.05 high |
| `grow_lamp` | 0.4 x 0.65 x 0.4 | Origin at the top, it hangs. Stage 3 |
| `sprinkler` | 0.26 x 0.38 x 0.25 | Stage 3 |

## Pots

| File | Size | Soil at |
|---|---|---|
| `pot_small` | 0.23 x 0.17 x 0.23 | 0.145 |
| `pot_medium` | 0.33 x 0.25 x 0.33 | 0.215 |
| `pot_large` | 0.52 x 0.40 x 0.52 | 0.35 |
| `pot_hanging` | 0.35 x 0.80 x 0.35 | Origin at the hook above it, the soil is 0.62 below it |

Material `soil` stays separate, because dry and wet soil will differ in colour. Stage 2 also needs each pot without soil.

## Plants

Four files each, `<name>_1` (sprout) to `<name>_4` (ready to sell). The origin is where the stem leaves the soil. Sizes are
those of stage 4 without the pot.

| Name | Size | Looks like |
|---|---|---|
| `moon_fern` | 0.85 x 0.32 x 0.80 | Pale green fern, low and wide |
| `star_cactus` | 0.35 x 0.29 x 0.27 | Round cactus with a pink flower |
| `cloud_leaf` | 1.24 x 0.73 x 1.31 | Few very large round leaves |
| `ribbon_palm` | 1.05 x 0.84 x 1.04 | Long striped blades |
| `comet_lily` | 0.69 x 0.57 x 0.68 | Orange star flowers from stage 3 on |
| `star_ivy` | 0.52 x 0.69 x 0.53 | Hangs down from the pot |

## People

The shopkeeper and all customers share **one skeleton**. Animate it once, then change bodies, clothes and colours.
Only `keeper` exists now, 1.65 m tall without the hair. Three customers join in stages 2 and 3: `customer_a` (1.7 m),
`customer_b` (1.55 m, wide coat) and `customer_c` (1.8 m, hat).

Style: head about a fifth of the height, simple hands without fingers, plain clothes. Hair must not cover the face when seen
from above, because that is where the camera is.

Bones, all pointing up in the rest pose, arms hanging down:

```
hips
  spine
    chest
      head
      carry                          holds the pot, 0.36 in front of the chest
      upper_arm_left  > lower_arm_left  > hand_left       and the same with _right
  upper_leg_left > lower_leg_left > foot_left             and the same with _right
```

Clips, 24 frames a second. All stay on the spot, the game moves the person:

| Clip | Frames | Loops | Stage | |
|---|---|---|---|---|
| `idle` | 72 | yes | 1, exists | Breathes, looks around a little |
| `walk` | 24 | yes | 1, exists | Two steps. Left foot lands at frame 6, right foot at 18 |
| `work` | 48 | yes | 1, exists | Both hands busy at table height, 0.87 |
| `carry_idle` | 72 | yes | 2 | Arms hold a pot at `carry` |
| `carry_walk` | 24 | yes | 2 | Same steps as `walk` |
| `water` | 48 | yes | 2 | Tips the watering can with the right hand |
| `look` | 72 | yes | 3 | A customer bends towards a shelf |
| `happy` | 36 | no | 3 | Small jump or raised arms |
| `annoyed` | 36 | no | 3 | Shakes the head, taps a foot |

## Layout and texture
- `layout.glb` holds only empties. Each is named after its prefab, plus a number: `pot_small.012`. Move them in Blender to
  change the shop.
- `leaf_mask.png`, 4096 x 4096: white lets the sun through, black is a leaf shadow.
