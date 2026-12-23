# Models and sounds for the plant shop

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
| `room` | 11.2 x 3.2 x 5.4 | Floor, walls, ribs, and the bars under the window. The player stands in it, eyes at 1.6. Same origin as `ship` |
| `door` | 1.54 x 2.25 x 0.57 | Frame, and the dark airlock behind it. The mesh `col_door` is never drawn, it keeps the keeper out |
| `door_panel` | 0.6 x 2.03 x 0.1 | One half of the door, used twice, so it looks the same from left to right. Slides 0.56 to the side |
| `ground` | 30 x 0.3 x 24 | Slabs and landing pad |
| `meadow` | 945 x 88 x 945 | Grass, hills, shore and trees around the ground, only to be looked at. Origin in the middle, on the ground |
| `planter` | 2.6 x 0.45 x 0.9 | Outside |
| `shrub` | 1.1 x 0.8 x 1.1 | Outside, 30 copies: keep it light |

## City around the shop

Only to be looked at, from 20 m and more. A model with `_lights` in its name holds the windows that shine at night, a little in front of the wall, with
a material whose name starts with `glow`. It has the same origin as its building. By day it can't be seen.

| File | Size | Notes |
|---|---|---|
| `house_a`, `house_b` | 7.0 x 4.6 x 6.2, 7.6 x 7.4 x 5.2 | Small houses with green roofs. Origin on the ground |
| `tower_a`, `tower_b` | 25 x 78 x 25, 25 x 53 x 25 | Round towers with plants on every floor. They go 6 m into the ground, because the hills are uneven |
| `giant_tree` | 118 x 146 x 81 | Trunk and branches with walkways |
| `giant_crown` | 160 x 94 x 129 | Its leaves, apart from the trunk so that the story can change them later |
| `sea` | 1407 x 0.6 x 1035 | Water with lines of foam |

## Lift and roof

The floor of the roof is 3.5 above the one in the shop. A mesh whose name starts with `col_` is never drawn: people bump into it.

| File | Size | Notes |
|---|---|---|
| `lift_cabin` | 1.68 x 2.39 x 1.21 | Open at the front (-Y) and to be looked out of at the back. Origin in the middle of its floor, which moves. Pots stand on two boards at the right side, 0.45 and 1.12 high |
| `lift_door` | 0.56 x 2.04 x 0.05 | One half, used twice, so it looks the same from left to right. Slides 0.5 to the side |
| `lift_button` | 0.24 x 0.21 x 0.21 | On a post in the cabin. Origin under it |
| `lift_portal` | 1.52 x 2.56 x 0.62 | The frame in the shop's back wall |
| `lift_shaft` | 2.20 x 7.25 x 1.60 | Behind the ship, from the ground to above the roof. Keep the inside free |
| `lift_house` | 2.50 x 2.69 x 1.78 | Around the lift on the roof |
| `deck` | 9.43 x 5.89 x 4.48 | Boards with railings and legs. Origin on top of the boards, above the middle of the shop |
| `farm_bed` | 1.67 x 0.46 x 0.70 | Three plants in a row, 0.52 apart. The soil is at 0.4 |
| `plot_soil` | 0.48 x 0.04 x 0.48 | The soil around one plant in a bed, a bit higher than the rest. The game makes it darker when it is wet |
| `bed_boards` | 1.62 x 0.26 x 0.68 | Lies where a bed can be built |
| `roof_table` | 1.60 x 0.83 x 0.50 | Four pots stand on it at 0.83 |
| `seed_box` | 0.86 x 1.23 x 0.57 | The seeds on the roof |
| `rain_barrel` | 1.20 x 0.90 x 0.68 | With a box beside it, where the can stands at 0.32 |
| `roof_bench`, `light_post` | 1.50 x 0.90 x 0.47, 0.18 x 2.86 x 0.18 | |

## Furniture and tools

| File | Size | Notes |
|---|---|---|
| `workbench` | 2.4 x 1.0 x 0.95 | Potting table, top at 0.87. Five pots stand along the back half: keep tools at the front |
| `counter` | 1.85 x 0.96 x 0.92 | Customers stand in front (-Y) |
| `register` | 0.36 x 0.31 x 0.31 | On the counter |
| `shelf` | 1.5 x 1.5 x 0.42 | Three boards |
| `wall_shelf` | 1.3 x 0.21 x 0.29 | Origin under the board, at the wall. Pots stand 0.035 higher |
| `window_bench` | 3.6 x 0.49 x 0.63 | Flat top for pots |
| `seed_cabinet` | 1.25 x 1.52 x 0.58 | Drawers with coloured labels |
| `water_tank` | 0.66 x 1.16 x 0.81 | |
| `watering_can` | 0.47 x 0.25 x 0.23 | Carried: origin at the bottom, spout towards -X |
| `soil_bin`, `compost_bin` | 0.73 x 0.81 x 0.58, 0.52 x 0.65 x 0.52 | |
| `crate` | 0.56 x 0.32 x 0.40 | Can be stacked |
| `wall_parts`, `pipes` | 1.2 x 0.78, 1.33 x 1.19 | Wall decoration, about 0.1 to 0.4 deep, back at the wall |
| `strip_light` | 0.98 x 0.10 x 0.07 | Material `glow` |
| `mat`, `rug` | 1.5 x 0.8, 2.1 x 1.7 | Flat, under 0.05 high |
| `soil_scoop` | 0.31 x 0.12 x 0.18 | Carried, full of soil |
| `seed_bag` | 0.16 x 0.22 x 0.07 | Carried |
| `hand_left`, `hand_right` | 0.15 x 0.3 x 0.56 | The player's own hands with sleeve, half closed. Fingers point to +Y, thumb up, the arm goes back and down. Origin in the palm |
| `pour` | 0.04 x 0.3 x 0.06 | Water that falls out of the can. Origin at the top, where the spout is |
| `spot` | 0.37 x 0.01 x 0.37 | A flat ring that shows where a pot can be put down. The mesh `col_spot` is a low drum that is never drawn: clicks hit it, on a high shelf too |
| `plant_stand` | 1.52 x 0.46 x 0.38 | Bought in the evening. Four pots stand on it at 0.45. Materials `stand_top` and `stand_side` get other colours in the shade |
| `grow_lamp` | 2.31 x 1.24 x 0.11 | Bought. A bar of light on two posts, origin on the workbench. The bar must be above the player's eyes, so at least 1.1 high. Material `glow.lamp` |
| `sprinkler` | 0.26 x 0.38 x 0.25 | Bought. Stands between pots |
| `sign` | 0.46 x 0.40 x 0.03 | Turns around its origin, which is where it hangs. The closed side faces -Y, the open one +Y |
| `sign_bracket` | 0.07 x 0.16 x 0.37 | Origin at the wall. The sign hangs 0.27 in front of it |
| `wall_clock` | 0.50 x 0.50 x 0.17 | Origin in the middle of the face |
| `clock_hour`, `clock_minute` | 0.14 and 0.21 long | Same origin as the clock, both point to 12. The game turns them |
| `light_string` | 8.7 x 0.45 x 0.07 | Hangs along the shop, origin on the floor. Material `glow.warm`, on from 17:36 |
| `hanging_lamp` | 0.40 x 0.37 x 0.40 | Origin at the top, where it hangs on the string. Material `glow.warm` |
| `bunk` | 0.86 x 0.71 x 1.79 | Pillow at -Y. Only until there is a house |
| `bed_lamp` | 0.20 x 0.29 x 0.18 | Stands on the end of the bunk |

## Pots

| File | Size | Soil at |
|---|---|---|
| `pot_small` | 0.23 x 0.17 x 0.23 | 0.145 |
| `pot_medium` | 0.33 x 0.25 x 0.33 | 0.215 |
| `farm_pot` | 0.32 x 0.24 x 0.32 | 0.205. What came with the shop, and what comes from the roof. For sale with its plant |
| `floor_bed` | 0.68 x 0.14 x 0.68 | 0.12. Built into the floor, for a large plant that is a part of the ship |
| `ceiling_bed` | 0.42 x 0.28 x 0.43 | Origin at the ceiling, the soil is 0.1 below it |
| `grow_pot` | 0.34 x 0.25 x 0.34 | The pot the player uses. Empty inside, the game puts `soil` in at 0.215 |
| `soil` | 0.29 x 0.06 x 0.29 | Origin on top, in the middle, where stems come out |

The game makes `soil` lighter when it is dry and darker when it is wet, so give it a medium brown.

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
| `creeping_ivy` | 0.82 x 0.29 x 0.71 | The star ivy that the player grows: creeps over the rim, may hang 0.2 below the soil |
| `star_ivy` | 0.52 x 0.69 x 0.53 | Hangs from the beds in the ceiling. Only the fourth one is used |

## People

The shopkeeper and all customers share **one skeleton**. Animate it once, then change bodies, clothes and colours.
`keeper` (1.65 m without the hair), `customer_a` (neighbour: cap and bag), `customer_b` (collector: bob, glasses, wide coat) and
`customer_c` (traveller: straw hat, vest, rucksack) exist. Make all of them equally tall: `size` in `customers.ron` makes collectors smaller
and travellers taller.

**Only `keeper` needs clips.** The scene file gives them to everybody else (`clips: "keeper.glb"`), as long as the bones have the
same names and rest pose. The scene file also makes several people out of one customer by changing colours, so keep these
material names: `skin`, `hair`, `shirt`, `trousers`, and `cap`, `coat` or `hat` and `vest`.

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
| `carry_idle` | 72 | yes | 2, exists | Arms hold a pot at `carry` |
| `carry_walk` | 24 | yes | 2, exists | Same steps as `walk` |
| `water` | 48 | yes | 2, exists | Leans forward and tips the can by turning `carry`. Plays for 1.6 seconds |
| `look` | 72 | yes | 4, exists | A customer bends towards a shelf |
| `happy` | 36 | no | 4, exists | Two small hops, holding a pot at `carry` |
| `annoyed` | 36 | no | 4, exists | Hands at the hips, shakes the head, taps a foot |

## Layout and texture
- `layout.glb` holds only empties. Each is named after its prefab, plus a number: `pot_small.012`. Move them in Blender to
  change the shop. `entrance`, `inside`, `browse` and `queue` are places without a model: where customers
  appear, enter, look around and wait. `sunny_stand_a`, `sunny_stand_b`, `shady_shelf`, their `..._spot`, `grow_lamp`, `sprinkler_bench` and
  `sprinkler_window` are places where something appears once it is bought. `wake` is where the player gets up. `bed_site` to `bed_site.005` are the beds in the order in which
  they are built, and `plot` marks the three places in each. The names of the plants that came with the shop start with `stock_`, and saved games know
  them by those names: move them as you like, but don't rename them.
- `leaf_mask.png`, 4096 x 4096: white lets the sun through, black is a leaf shadow.

## Sounds
WAV files in `assets/audio`, mono, made by `tools/placeholder_sounds.py`. Export yours over the same name. `assets/audio.ron` sets loudness,
channel and variation, and can name more files for one sound: they take turns.

| File | Length | When |
|---|---|---|
| `music` | 32 s, loops without a gap | Always. Quiet and slow |
| `step_1` to `step_3` | 0.2 s | A foot lands, for everybody in the shop |
| `door` | 0.8 s | The door or the lift starts to open or to close |
| `lift` | 4.5 s | The lift is on its way, as long as `seconds` in `shop.ron` |
| `soil` | 0.6 s | Taking soil, filling and emptying a pot |
| `seed` | 0.4 s | Planting |
| `water` | 1.5 s | Watering, as long as the clip `water` |
| `pot` | 0.4 s | Picking up and putting down a pot or the can |
| `coins` | 0.8 s | A sale, and buying something in the evening |
| `welcome` | 1.2 s | A customer is first in the queue |
| `refuse` | 0.5 s | A price is too high, or somebody gives up |
| `evening` | 2.2 s | The day is over |
| `rain` | 12 s, loops without a gap | While it rains. Quieter inside the shop |
| `wind` | 25 s, loops without a gap | Louder the more wind there is. Quieter inside the shop |
| `win` | 2.6 s | 5 stars |
