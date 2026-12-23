# From one scene to a game engine

Glade was built to match one picture. From milestone 11 on, the goal is different: **an engine for
small and medium 3D games, in Rust, that a new game can start from without editing the engine.**
The glade stays as the first sample game and as a visual regression test.

This file replaces the "what comes next" part of `PLAN.md` after milestone 10.

**Status: design approved on 22 Dec 2026. Milestones 0 to 11 are finished, including 10b. All 4 stages of the plant shop
are finished. Of the shop's cosy mode, C1 is finished and approved, and C0 is finished and waits for review. What follows C0 is in the user's `samples/plant_shop/docs/LIFE_PLAN.md`.**

## Instructions for Claude

Goal
- Build a reusable engine. `docs/reference.png` is now the target of the glade sample only, not of
  the engine. Stop listing "biggest gaps to the reference" except when the glade's look changed.

Scope
- Every engine feature needs a sample game that uses it now. This replaces "nothing the demo
  scene doesn't need". Never build for an imagined game.
- Engine code never names game things. No lantern, creature, glade or liquid in the engine crate.
- Game code never touches wgpu or Rapier directly in normal use. If a sample has to, the engine is
  missing something: report it.
- Features are plugins that a game switches on: grass, foliage, glass, physics, audio, post effects.
- Each game chooses its own look. Painterly is one option, next to a standard lit material.
- Gameplay values live in components and scene files, not in engine constants.
- Settings (volume, keys, quality) are stored separately from saved games.
- Still no editor (Blender places things, RON gives them meaning), no scripting language, no second
  graphics backend, no custom physics, no networking.

Unchanged rules
- Pinned versions (wgpu 30, kira =0.12.5, glam 0.33). Read the pinned crate's source before using it.
- Fixed 60 Hz update, interpolated rendering, linear HDR, one tonemap at the end.
- Hot reload keeps the old version on failure. Style values live in RON with sliders.
- Headless screenshots with fixed time and seed, now for every sample.
- Explain the maths of each milestone briefly. The user is learning.

Done means, for every milestone
- `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` and
  `cargo test --workspace` pass, with no wgpu validation errors.
- **Every sample still runs**, checked in a window and by screenshot.
- GPU time per pass and CPU time per step for each sample. Each frame stays under 16.6 ms at 1080p on
  the RTX 3050.
- Report what the samples had to work around. Those are the engine's real gaps.
- Update this file, commit, then STOP for review.

## The sample games

| Sample | Kind | What it forces the engine to have |
|---|---|---|
| **glade** | Mood piece, exists | Painterly look, grass, glass, skeletal animation |
| **plant_shop** | Run a shop: grow plants, serve customers, buy upgrades. Finished | Ink outlines, lamps, windows, picking with the mouse, several characters, game UI, paths, spawning, saving what was added |
| **marble** | Roll a ball through 3 short levels, collect, reach the goal | Rigid bodies, triggers, level changes, score, restart, a plain bright look |
| **ruins** | Small third-person adventure: explore, avoid 2 kinds of enemies, open doors with keys | Many animated characters, enemy behaviour, checkpoints, indoor lights, saving |

If all four run on the same unmodified engine crate, it is an engine.

## Design (approved)

### Crate layout

```
Cargo.toml                 workspace, one Cargo.lock
crates/engine/
  src/  app.rs             App builder, command line, window loop, hot reload
        game.rs            Game, Plugin, Context, Setup
        menu.rs  settings.rs  save.rs  files.rs
        runner.rs          one running game: steps, scene changes, camera; used by window, screenshots and tests
        headless.rs        screenshots and timings
        scene.rs  style.rs  ron_fields.rs  transform.rs  camera.rs  animation.rs  input.rs  time.rs ...
        assets/            glTF, textures
        render/            frame setup, pass order, timing, the painterly material, shadows
        plugins/           physics, audio, post, grass, foliage, glass
  shaders/                 built into the program; read from disk while developing, so they reload
samples/glade/             src/, assets/, blender/, tools/
template/                  the smallest game
tools/                     package.ps1 (takes the folder of a game), compare.py
```

`samples/plant_shop` came before 12, `samples/marble` and `samples/ruins` join in 14.

One engine crate with modules, not one crate per feature. Splitting later is easy, and doing it now
would make every type public between crates.

### Game, Plugin and Context

```rust
pub trait Game: 'static {
    fn start(&mut self, world: &mut World, ctx: &mut Context);
    fn step(&mut self, world: &mut World, ctx: &mut Context);
    fn ui(&mut self, ui: &mut Ui, world: &World, ctx: &mut Context) {}
    /// The objects of a scene have appeared, also after its file was edited.
    fn loaded(&mut self, world: &mut World, ctx: &mut Context) -> Result<()> { Ok(()) }
    /// The last chance to save.
    fn closing(&mut self, world: &World, ctx: &mut Context) {}
}

pub trait Plugin: 'static {
    fn name(&self) -> &'static str;
    /// Registers components, a section of the style file and, inside the engine, render passes.
    fn setup(&mut self, setup: &mut Setup) -> Result<()>;
    fn step(&mut self, world: &mut World, ctx: &mut Context) {}
}
```

- `World` is hecs. `Context` holds everything else: input, time, events, random numbers, sounds, saving,
  `load_scene`, `spawn`, `despawn`, `quit`.
- Order of one step: events of the last step arrive, `Game::step`, then each plugin in the order it was
  added, then child transforms, then `Ready`. The order is fixed, so there is no scheduler.
- `load_scene`, `spawn` and `despawn` take effect at the end of the step, never in the middle of a query.
- A plugin may add render passes only from inside the engine crate. So wgpu never appears in the public
  API, and the price is that a game can't bring its own pass. It can bring its own WGSL material (14).
- `DefaultPlugins` is physics, audio and post effects. Grass, foliage and glass are added by name.
- Each plugin owns its style section, sliders, uniform buffer and timed passes. A style section for a
  plugin that is switched off is an error that names the plugin.
- Physics follows the world: a body appears with its component and goes away with it, so a forgotten
  handle can't leak.

### Prefabs are patches

```ron
prefabs: {
    "door": (model: "door.glb", components: { "door": (speed: 2.0), "body": (kind: Moving) }),
    // Starts from another prefab and changes one field.
    "red_door": (from: "door", components: { "door": (key: Some("red")) }),
},
objects: {
    // One object from the Blender layout, by its name there.
    "door.003": { "door": (speed: 0.5) },
},
```

Values are found in this order: object, prefab, the prefab it starts from, the component's `Default`.
Fields merge one level deep, and a list is replaced as a whole. Tried with the pinned ron 0.12.3: its
`Value` type forgets enum names, so patches keep each field as raw text (`RawValue`) instead. That
works for enums, and errors still name the wrong field.

### The smallest game

This compiles against empty versions of the types above.

```rust
use engine::prelude::*;

struct MyGame;

#[derive(Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Spin {
    speed: f32,
}

impl Game for MyGame {
    fn start(&mut self, _: &mut World, ctx: &mut Context) {
        ctx.load_scene("start");
    }

    fn step(&mut self, world: &mut World, ctx: &mut Context) {
        for (place, spin) in world.query_mut::<(&mut Transform, &Spin)>() {
            place.rotate_y(spin.speed * ctx.dt());
        }
    }
}

fn main() -> ExitCode {
    App::new("My game")
        .plugins(DefaultPlugins)
        .component::<Spin>("spin")
        .run(MyGame)
}
```

### Decided by the user

1. New games live in their own folders or repositories, with the engine as a dependency.
2. Game code is plain functions that loop over entities.
3. A saved game stores the components marked as saved, as patches on the scene.

## What tied the code to one scene

| Before milestone 11 | Has to become | Milestone |
|---|---|---|
| `sim.rs` holds the walking, lantern and camera logic | Game code in `samples/glade` | 11, done |
| Lantern and liquid values in the shared `Frame` uniform and `Style` | Data of an optional glass effect | 11, done |
| `Role::{Player, Lantern}` in `scene.rs` | Components that each game registers | 11, done |
| Walk speed, gravity, capsule size, camera speeds as constants | Component fields in the scene file | 11 started, 12 |
| Fixed key codes in `sim.rs` | Named actions | 13 |
| One sun, one light pool, one leaf mask | Many lights, the pool being one of them | 14 |
| One skeleton per scene | Any number | Shop 2, done |
| Fixed list of solid objects | Bodies that appear, move and vanish | Shop 3: appear and vanish. Moving: 15 |
| Path of this computer compiled in as a fallback for `cargo run` | Asked from cargo at run time | 11, done |
| `Cue`, sound names and levels in `audio.rs` and `style.ron` | Named sounds and channels that a game lists | 10b, done |
| Title, colours and key help in `menu.rs` | Given by the game | 10b, done |
| Position and lantern in `save.rs`, volumes in the same file | Components marked as saved, settings in their own file | 10b, done |

## Milestones

### 9. Skeletal animation - finished

### 10. Audio, menu, save, release - finished
Three volumes, varied pitch, versioned save, menu, live GPU times, Windows package.

### 10b. Audio, menus, settings and saving for any game - finished
- **Audio:** `ctx.play("coin", place)`. A game lists its sounds in `audio.ron`: files, channel, level, loop, pitch variation,
  distance. Each channel gets a volume slider. Loops only start once.
- **Settings:** `settings.ron`, written half a second after a change. Keys join in 13 and quality in 14.
- **Saving:** `ctx.save("slot")` and `ctx.load("slot")`. A saved game lists only what differs from the scene file, for components
  marked with `.saves::<T>()`. `.save_version(2, convert)` reads older files.
- **Menu:** `ctx.menu(ui, &menu)` adds Continue, Settings and Quit to the game's own entries. Colours are the style section `menu`.
- Different from the plan: no settings section of a game's own, because no sample needs one.
- The two known limits are gone since the shop's stage 4: added and removed objects are saved, and `Menu::pauses` stops the game.
- **Maths:** none new. Decibels and falloff were in 10.

### 11. Split engine and game - finished
Results and times are in the log of `PLAN.md`. Different from the plan:
- Scene files can already attach components, and `Game` has `loaded` and `closing`. The glade could not leave the engine
  without them. Prefab patches, `Ready` and spawning are still 12.
- "Liquid" is called "filling" in the engine. The glade's scene maps its material: `materials: {"liquid": Filling}`.

What the glade has to work around, and where it gets fixed:

| Workaround | Fixed in |
|---|---|
| Asks for fixed keys | 13 |
| Only one skeleton can be shown at a time | Shop 2, done |
| Only one filled glass and one thing that bends grass can be shown at a time | 14 |

The task was:
- Workspace with `engine` and `samples/glade`. The `Game` trait, `Context`, and `template`.
- Plugins: grass, foliage, glass, physics, audio and post effects are modules that a game switches
  on. A plugin adds its own components, passes, style values and shaders. One default set covers the
  usual needs, so the template stays short.
- `--timings` also reports CPU time per step.
- **Check:** the glade's screenshot is pixel-identical to before the split. A search for "lantern"
  or "liquid" in `crates/engine` finds nothing. The template opens a window in under 30 lines.
- **Risk:** the biggest refactor of all. Move first, improve later. No new features here.

### Plant shop, in 4 stages
A complete small game, asked for by the user on 22 Dec 2026, before marble. It pulls features forward from later milestones, so
those milestones shrink. **Build none of these twice.**

| Stage | The game gets | The engine gets | Comes from |
|---|---|---|---|
| 1, finished | The look, a still image | `Outlines` | new, was not planned |
| | | `Lamps` (no shadows), a glow for each object | 14 |
| | | `window` material in `Glass` | 14, new |
| 2, finished | Walk, plant, water, grow, carry, sell to one kind of customer | Any number of skeletons, tint for each object | 14 |
| | | Spawning, removing, parents, prefab patches, `Ready`, random numbers | 12 |
| | | Data files of a game's own, with hot reload | 12 |
| | | Mouse position, clicks, what is under the mouse | 13 and 15 (ray casts) |
| | | Finding a way around furniture | 17 |
| | | Labels at a place in the world, the user interface in screenshots | 16 |
| | | Clips of one model used by another, colours changed by a prefab, highlighted outlines | 17, new |
| 3, finished | All plants and customers, patience, reputation, upgrades, day summary, winning and losing | `Panels`: boards, buttons and bars in the game's own colours | 16 |
| | | Spawned things are solid, and stop being solid when they go | 15 |
| | | `pick` tests the triangles instead of a box | 15 |
| | | `Random::weighted` | new |
| 4, finished | Animations (also `look`, `happy` and `annoyed`), sound, tutorial, menus, saving, package | `ClipPlayer`: clips flow into each other, and report moments such as a footstep | 17 |
| | | Saving objects that were added or removed | 10b's known limit |
| | | A menu that stops the game (`Menu::pauses`) | 10b's known limit |

Decided: the fastest plant grows in about 1.5 minutes, the slowest in about two days, and pots stay overnight. The shopkeeper and
the customers share one skeleton. A day lasts about 4 minutes. 5 stars of reputation win, going bankrupt loses.

Done means, for each stage: the usual checks, scripted play without a window (from 2: plant, grow, sell, check the money; from 3: a
full day, winning and losing), the 3 biggest gaps to `docs/shop_reference.webp`, and under 16.6 ms with 8 customers and 60 plants.

What stage 1 was missing or had to work around:

| Gap | Fixed in |
|---|---|
| One skeleton per scene, so only the shopkeeper is there | Shop 2, done |
| Lamps cast no shadows and shine through furniture and walls | 14 |
| The shadow map has a fixed size for a whole scene, so shadow edges get steps when zoomed in | 14 |
| Glowing parts and see-through panes get no ink line of their own | when it bothers someone |
| Every copy of a prefab has the same colours | Shop 2, done |
| A plant and its pot are two separate objects, placed by the layout script | Shop 2: done for pots that can be used. The decoration stays |

What stage 2 was missing or had to work around:

| Gap | Fixed in |
|---|---|
| A place in the queue needs its number in the scene file, because a game can't ask for an object's name in the layout | when a second sample needs it |
| Spawned objects can only get what their prefab registers one step later, through `ctx.ready()` | stays: it is what `Ready` is for |
| Editing the scene file while playing starts the shop's day again: customers and money are not in saved components | Shop 4, done: day, money and pots stay. Customers leave |
| Finding the counter or the children of an object means looping over everything | when it gets slow |
| Paths don't see people, so customers can walk through each other and the keeper | 17 |
| Paths don't see furniture that appears later | Shop 3, done: the game makes new `Paths` after something was built |
| Blending between clips is written in the game | Shop 4, done |
| Colours, frames and fonts of the user interface are set by hand in egui | Shop 3, done |
| Keys are fixed | 13 |

What stage 3 was missing or had to work around:

| Gap | Fixed in |
|---|---|
| `pick` tested boxes, so a click between the leaves of one plant hit that plant and not the pot behind it | Shop 3, done |
| Choosing from a list with arrow keys, number keys and Enter is written in the game. The engine's menu has its own version | 16 |
| Bubbles over people cover each other in a long queue. The game only draws the important one on top | 16 |
| A person counts as a box for `pick`, because the triangles follow the bones | when it bothers someone |
| Playing by script (point at a thing, click, wait until something is done) is written in the shop's tests | when marble needs it |
| Still open from stage 2: names from the layout, fixed keys | see above |

What stage 4 was missing or had to work around:

| Gap | Fixed in |
|---|---|
| Only objects can be saved. The day, money and stars are the game's own, so the keeper carries a copy of them as a component | when a second sample needs it |
| Children and what the game builds from data are not saved. The game builds bought stands again from the list of what is owned | stays: the list is enough, and it survives a changed layout |
| Customers are not saved, so a saved game always goes on in the evening or at the start of a day | stays: a rule of this game |
| `New game` replaces the old game without asking | 16 |
| The glade still blends its clips itself, because its walk fades by speed. `ClipPlayer` fades by time | 17 |
| The moments of a clip (a foot lands after a quarter) are numbers in the game, not marks in the clip | 17 |
| Sounds can't be stopped or faded by a game. Music goes on through menus and evenings | when a sample needs it |

Timers were planned here but not built: a number that counts down was enough every time.

- **Maths of stage 3:** a ray against a triangle, weighted random choice. See the log in `PLAN.md`.
- **Maths of stage 2:** places inside places, a ray against a turned box, A*. See the log in `PLAN.md`.
- **Maths of stage 1:** finding lines in a picture of normals and distances, lamp falloff. See the log in `PLAN.md`.

### Cosy mode of the plant shop: C1 and C0 finished
**Changed by the user on 22 Dec 2026, while C0 was being built:** `LIFE_PLAN.md` (days by a clock, a walk-in farm, a house, first person) comes after C0 and wins
over `COSY_PLAN.md`. On 23 Dec the user changed it again: all places first, story later, first person only. Its 7 stages are listed there.
See "Places of the plant shop" below.

For the 1 to 5 minutes in which people queue for a match in another game. The promise: **leave at any second, never lose anything.** The idea,
the loops and the lines not to cross are in `samples/plant_shop/docs/COSY_PLAN.md`. This section says what the engine gets, and wins where the two
disagree. Each stage ends with the usual checks, a commit and a stop for review.

| Stage | The game gets | The engine gets | Pulled forward from |
|---|---|---|---|
| **C0** Always able to help - finished | Roof farm with a lift, order slips, offers that fit, fair demand | Nothing was needed. See "C0" below | |
| **C1** Safe to leave - finished | Cosy and classic rules, customers who stay, plants that never die, saving in the middle of a day | A game can ask to stop without focus: no steps, no frames, sound faded out, and a hook to save | new |
| | | Frame limit, resolution scale | 14 |
| | | Settings beyond volumes: on/off, a choice, a number, registered by the game | 13 and 14 |
| | | The window remembers its size and place, and can stay on top | new |
| **C2** Glad to return - dropped by `LIFE_PLAN.md` | Growing while away, welcome card, one glowing next step, shop level | `ctx.away()`: real seconds since the last save, given from outside in tests | new |
| **C3** Small goals | Three wishes, plant book, rare colours | Probably nothing: rare colours are prefabs with other `colors` | |
| **C4** Sound of calm | Radio, song line, credits, streamer mode, larger text | Playlist, crossfade, stop and fade a sound, long files streamed from disk, `ogg` | shop 4's gap |
| | | `package.ps1` stops if a listed track has no licence file | 20 |
| **C5** Yours | Regulars, decoration, cat, weekly card, breathing | Whatever placing things freely needs. Undo stays in the game | |

C6 (names from a stream's chat) needs networking, which the rules exclude. It is not planned.

**Already there, so don't build it again:** a crash while saving never costs the old file (`files::write` swaps two files). Added and removed objects are
saved. The menu can hold the game (`ctx.paused`). Customers browse with their own clip. Nothing is drawn while the window is minimised.

**Corrections to `COSY_PLAN.md`**

| The plan says | In the code | So |
|---|---|---|
| Saving at any moment builds on what exists | Customers, hands and the queue are not saved, and an added pot that somebody holds is skipped as a child | The biggest part of C1. In memory nothing changes on leaving. The file holds a tidy version: a held pot stands where it came from, a seed is back in the cabinet, customers who are leaving are gone |
| One watering wakes a sleepy plant | Too much water makes plants wilt as well, and more water can't help those | In cosy mode the can and the sprinkler stop at the plant's upper limit |
| No bankruptcy | Somebody without money, seeds and plants could never go on | In cosy mode a moon fern seed is free when nothing is growing |
| Customers never leave | Only the first in the queue can be served, so one wish for a plant that takes 460 s blocks everybody | See the open question about the order |
| Modes in `shop.ron` | Only about ten values differ | `modes` holds just those. Everything else stays shared, so the balance is not written twice |
| Coming back needs no thought | The click that brings the window back would also use whatever is under the mouse. A long pause would be caught up with 15 steps at once | The first click only wakes the window, and the clock starts again at that moment |
| 30 frames a second | Today it draws as often as the screen does, 144 times on a 144 Hz screen | The limit is also right for classic mode |
| | The tutorial and `README.txt` talk about rent and bankruptcy | Own words for each mode |

**Decided:** cosy and classic have saved games of their own, and today's saved game counts as classic. Classic stops without focus
too, because losing a day to alt+tab helps nobody. The glade and template don't ask for it and stay as they are.

In cosy mode waiting customers can be served in any order (user, 22 Dec).

**C1 is done when:** 100 focus changes at random moments give the same world as none. Loading the file written at each of them gives a shop with the same money,
seeds, pots and customers. Killing the program costs at most 5 seconds. Without focus: 0 steps, no frames except when Windows asks for one, under 1% of a
processor. Saving is measured, and moves to another thread if it takes longer than 2 ms. Classic passes all its tests unchanged. The user
measures the frame rate of the other game.

**Result of C1:** all of it holds, except that the frame rate of the other game is still to be measured by the user. Numbers are in the log in `PLAN.md`.

| The engine now has | How a game uses it |
|---|---|
| Resting without focus | `App::rest_without_focus`, and `Game::resting` to save. `Runner::rest` and `wake` do the same in tests |
| Choices on the settings page | `App::choice("Mode", &["Cosy", "Classic"])`, then `ctx.settings.choice("Mode")` |
| Frame limit, resolution, window on top | `ctx.screen` |
| The window remembers size and place | Every game, without asking |
| Keeping something out of a saved game | The component `Unsaved`. What belongs to it stays out too |
| Saved games are written on another thread | `ctx.save` as before. Leaving, closing and loading wait for the file |
| Smaller interface in small windows | Every game, below a height of 620 |

What C1 was missing or had to work around:

| Gap | Fixed in |
|---|---|
| Settings are only sliders for volume and choices with a click. A number with a slider was planned, but nothing needed one | when a sample needs it |
| A game reads its choices in every `ui` call. There is no event when one changes | when it bothers someone |
| `ctx.screen` can only be followed in `ui`, because the menu stops the steps | stays |
| A saved child loses its parent. The shop notes where a held pot came from and puts it back itself | 16, if a second game needs it |
| The sound device stays open while resting. In C1 it rested at 0.6% of a processor. Measured longer in C0, with other programs playing sound, one thread that is very likely the sound device took 0.6 to 2.7%, and the main thread nothing. So "under 1%" does not always hold | when it bothers someone |
| In cosy mode only the first wish is written above the queue. The others show one when the mouse points at them | C0, with the offers |
| Customers who are leaving are gone after loading, together with the plant they bought | stays: the sale is done |

#### C0 Always able to help - finished
**The problem:** a customer wants a plant that isn't ready, and the player can only stand there. **The promise:** at the moment somebody asks, there is
always a way to help them within 20 seconds. The idea is in `COSY_PLAN.md`, "The roof farm". This section wins where the two disagree.

**What no longer fits, or never did**

| The design says | In the game after C1 | So |
|---|---|---|
| 2 beds and 3 slips are enough to help everybody | In a rough model of 200 days they help 96 to 99% of the customers of a busy player, and only 32 to 42% if nobody grows anything in pots. Two beds make a plant about every 2 minutes, but somebody comes every 24 s | **The bell only rings if you can help:** nobody comes in, and nobody wishes for anything, unless a finished plant that nobody else is counting on or a free slip is there for them. The model then gives 100% in all cases (**approved**) |
| Farm plants sell at the usual price, plants from pots for 25% more | A bed needs no seed. So a farm plant would earn as much as one from a pot (fern 14 against 13.5, palm 105 against 111), without any work | Today's price stays the price of a plant from a pot. A farm plant sells for 60% of it (**approved**) |
| People wait 55 to 130 s | True in classic only. Cosy customers wait for ever, so there the shop fills up with 5 people whom nobody can help | The same three answers help in both |
| The farm also grows while you are away | `ctx.away()` is part of C2 | In C0 the farm grows while the game runs. C2 adds the time away for beds and pots together |
| Plants raised by hand can have rare colours and count for the plant book | Both are C3 | C0 only notes on each pot whether it came from the farm |
| The bubble shows what else would please | Somebody who names a plant takes only that one. Only hints can be met in part | Any plant that shares a trait with the named one will do. It pays 25% less, as for hints today |
| | ~~In classic a poor match costs more stars than sending somebody away~~ **This was wrong.** At the usual price it brings +0.10 - 0.08 = +0.02. The real obstacle: some people refused a similar plant even at the lowest price (1.05 * 0.75 = 0.79, below 0.8) | No stars were changed. The lowest price is always accepted |
| | Every customer brings back an old pot. With farm plants that would be a free pot each time (they cost 8) | Only customers who take a plant from a pot bring one back |
| `favour_growing` counts only finished plants | It counts every seed in the ground | It counts finished plants that nobody in the queue is counting on yet |
| A slip runs for one day in classic | A day there is 240 s, and a palm takes 460 s | It runs until the end of the next day. A broken promise costs 0.1 stars |
| Saved like everything else | Books, pots and customers are saved. An old saved game has no farm | Beds and slips are part of `Books`. An old game gets the 2 full beds |

**Numbers** (all in `data/farm.ron`, times for the right light)

| Plant | Pot | Farm bed | Classic patience | Profit from a pot | From the farm |
|---|---|---|---|---|---|
| Moon fern | 90 s | 180 s | 55 to 130 s | 10 | 8 |
| Star ivy | 130 s | 260 s | | 16 | 13 |
| Star cactus | 170 s | 340 s | | 18 | 15 |
| Comet lily | 240 s | 480 s | | 32 | 25 |
| Cloud leaf | 320 s | 640 s | | 48 | 37 |
| Ribbon palm | 460 s | 920 s | | 85 | 63 |

- 2 beds at the start with 3 moon ferns and 2 star cacti, 3 finished plants per bed, up to 6 beds. New beds cost 40, 60, 80 and 100.
- Lift 2 s. 3 slips. A kept promise pays 20% more.
- Two plants are liked each day and are asked for 3 times as often. The evening shop says which ones for tomorrow.

**In the shop:** new `farm.rs` and `data/farm.ron`; `Pot` notes that it came from the farm; `What::Lift`; lists for the lift and the beds; slips at the edge of the
picture; bubbles for everybody in the queue in cosy mode, which closes the gap from C1. New placeholders `farm_bed.glb` and `farm_lift.glb`. The lift takes
the place of the console on the back wall, two steps from the counter.

**In the engine:** nothing planned. The lift moves by its position, slips are egui, and saving works as it is. If something turns out to be missing, it goes into the table of gaps first.

**Added while building it**
- **Changing their mind.** The bell alone did not reach 100%: somebody can take the plant that another person's wish was counting on (a hint fits several
  plants). Whoever then has no way to be helped asks for something else that there is, with the words "Or rather something else".
- Farm plants bring half the stars in classic and all of them in cosy (approved).

**C0 is done when**
- Scripted play over 200 days in the real game, in cosy and in classic mode, once with pots and once with the farm alone: whenever somebody asks, a way to help exists,
  and the keeper really gets there in 20 s, starting from the far end of the shop. In cosy mode "asks" is when they join the queue, in classic when they reach the counter.
- Every plant earns more from a pot than from the farm, per plant and per minute. A test compares all plants, so that a new one can't break it.
- Focus changes and saved games at random moments lose no bed, no slip, and no plant in the lift or in the hands. A killed program costs at most 5 s.
- Pictures show the lift with its list, and a slip.
- The old tests of both modes still pass. If the farm makes classic too easy (won before day 4), the numbers change, not the test.

**Result of C0:** all of it holds. Numbers are in the log in `PLAN.md`.

What C0 had to work around:

| Gap | Fixed in |
|---|---|
| Labels above things don't know of each other. The shop raises each wish in the queue by hand so that they don't cover one another. With 8 people in a small window (only `--busy`) some still do | when a second game needs it |
| Something spawned has no components until the end of the step. For that one step the shop has to remember by itself which plant came out of the lift, or it would count as gone | stays: the rule keeps a step simple |
| The lift's platform and the plant on it are moved by the shop's own code. There is no small tool for "go from here to there in 2 s" | 17, if a second game needs it |

### Places of the plant shop: stages 1 and 2 and parts A and B finished
The stages are in `samples/plant_shop/docs/LIFE_PLAN.md`. This section says what the engine got.

- **`FirstPerson`** with the component `Eyes`: walking, looking, steps up and down, head movement, footsteps. Three settings: mouse speed, field of
  view, head movement. The view follows the mouse in every picture, not only 60 times per second.
- **Catching the mouse**, only with the focus, free in menus, lists and the F1 panel.
- **`InView`** for what is in the hands, **`OnlyShadow`** for the player's own body.
- **`App::number`**: sliders on the settings page.
- **`sun.open`**: sunlight beyond the light pool. **Window panes** can be seen from both sides.
- **`pick`** looks at small groups of triangles and starts with the nearest objects. A step of the shop with the dot in the middle went from 0.62 to
  0.04 ms.
- **`SavedGame::from_text`**, so that a game can test its old files.

What stage 1 had to work around:

| Gap | Fixed in |
|---|---|
| People are not solid. The shop pushes the player back gently when somebody comes too close (`keep_distance`) | when a second game needs it |
| Shadows reach 10 m around the shop. The landscape outside has none | stage 4 |
| The sky is one flat colour | done in stage 2 |
| How the hands hold and move things is a table of numbers in code, not clips from Blender | when the user models hands of their own |

**Stage 2, day and night**, brought:

- **Looks by the hour** in the style file (`times`). Each one lists only what differs, and everything in between is blended. The F1 panel changes one look at a time.
- **`Daytime`**, a plugin: a drawn sky with sun or moon, stars and flat clouds, and `LitAt`, which turns lamps on and off by the hour.
- The glade and the template don't use either, and look the same as before.

What stage 2 had to work around:

| Gap | Fixed in |
|---|---|
| There is one large light. Sun and moon take turns while both are below the horizon, so they can't shine at the same time | stays: one shadow map is enough |
| Small lamps cast no shadows, so their light goes through walls | when a sample shows it. The house may |
| The clouds are only in the sky. They cast no shadows on the ground | done in part B |
| Fading the picture to black for the night is a dark board in the shop's own user interface | when a second game needs it |

**Part A of FEEDBACK.md, a roof to walk on**, brought:

- **`Lifts`**, a plugin: `Lift` goes between two places, starts and stops gently, takes every `Passenger` inside along, and is saved in the middle of a
  ride. It closes the gap from C0 ("go from here to there in 2 s") for everything that carries something.
- **`stays_solid`** in a prefab: the solid shape of something that moves follows it. Until now only things that never move were solid.
- **`pick`** goes by the shape that can be hit, not by the visible one. A `col_` mesh that was larger than its model did nothing where it stuck out.

What part A had to work around:

| Gap | Fixed in |
|---|---|
| The two halves of the lift's door are moved by the shop's own code, because they open and also go up and down | 17, with parts that belong to something that moves |
| `Paths` knows one level floor, so the shop has one for each floor and rides between them by itself | 17 |
| Things on the roof and in the shop are told apart by their height. There are no named areas | with going between places, stage 3 |
| Something spawned still has no components for one step. A plant that has just been cut on the roof is remembered by hand | stays |

**Part B of FEEDBACK.md, sky and weather**, brought:

- **`ShowWeather`**, a plugin: clouds with shadows, rain with rings and puddles, drops that run down panes, mist, and wind for plants and grass. A game sets
  four numbers from 0 to 1, and two switches for slower computers. Nothing rains through a roof.
- **`Glow` with `vanishes`**, **`set_loudness`** for sounds that loop, and a settings page that scrolls when the window is too small for it.
- `--timings` failed as soon as a game had more than ten passes, because wgpu limits the number of timestamps. It now measures as many frames as fit.

What part B had to work around:

| Gap | Fixed in |
|---|---|
| What is open to the sky is only known within the reach of the sun's shadows. Beyond that, everything counts as outside | stage 4, with shadows that follow the camera |
| Houses, towers and trees far away cast no shadows on the ground, only clouds do | stage 4 |
| The game asks by height whether the player is inside, to make the rain quieter | with going between places, stage 3 |

### 12. Entities, components and prefabs - done by the shop
Registering components came with 11. The shop's stage 2 built the rest: prefab patches, changes for single objects, `Ready`, parents
and children, spawning, removing and random numbers. Events and timers were not needed. **Skip 12** unless a sample asks for them.

### 13. Input actions and gamepad
- A RON file maps keys, mouse and gamepad to actions such as `move`, `jump`, `interact`.
- The mouse position and clicks exist (shop, stage 2). They become actions too.
- Settings of a game's own exist since C1 (`App::choice`). Remapping while running, dead zones, pressed / held / released, hints that show the right button.
- **Maths:** round dead zones and response curves.

### 14. A general renderer
- Shadows for a few lamps, spot lights, sky, shadows that follow the camera.
- A `standard` lit material (colour, roughness, metal, normal map) next to the painterly one. Each
  game chooses its look in its style file.
- Animated characters are culled by their current pose, so a raised arm does not vanish at the edge
  of the screen.
- Culling and automatic instancing for everything, not only grass. A quality preset. Frame limit and
  resolution exist since C1 (`ctx.screen`).
- **Samples:** marble starts here with its look (standard material, sky, following shadows). `ruins` starts here as
  one indoor room with lamps and several characters, because nothing else needs many lights yet.
- **Maths:** Cook-Torrance shading, light falloff, shadow cascades.
- **Risk:** GPU time. Test 50 lights and 100 characters, and publish the numbers.

### 15. Physics for games, and the marble sample
- Rigid bodies, triggers, collision events, layers, ray and shape casts against solid things (`pick` only finds what is under the mouse), moving
  platforms, a jump for the character controller. Spawned things are solid since the shop.
- Debug drawing any game can call: lines, shapes and text in the 3D world. Colliders use it first.
- **Sample:** `marble`, playable from start to finish with 3 levels.
- **Maths:** impulses, friction and restitution, torque.

### Checkpoint after 15: continue, or move to Bevy?
No engine code. The result is a written comparison and the user's decision.
- **Same test for both:** rebuild one marble level in the Bevy version that is current then, in at most one
  day of work, using its documentation and ready-made plugins.
- **Compare with numbers:** lines of game code, build time after a small change, GPU and CPU time per
  frame, size of the package, and the number of times each side got stuck.
- **Compare honestly:** what Bevy has that 16 to 20 would still have to build, what this engine does
  better, and what depends on one person maintaining it.
- **Choices:** continue; continue only for the painterly games; or move the grass, glass and painterly
  shaders to Bevy and make games there.
- **Lean towards Bevy** if marble was easier there and the painterly look is the only thing this engine
  does better. Time already spent here is not an argument.

### 16. Game UI and levels
- Images, focus with a gamepad, scaling with the window, one way to choose from a list for menus and games. Text, buttons and bars
  exist (`Panels`, from the shop).
- Loading screens, assets loaded in the background and shared, switching levels without leaks.
- Pause, settings, game over.
- egui with a custom style was enough for the shop. Only build more if a sample needs it.

### 17. Animation and behaviour
- Animation state machines in RON, clips limited to some bones, events as marks in clips (a footstep, a hit). Blending and asking
  for a moment of a clip exist (`ClipPlayer`, from the shop).
- Pathfinding on uneven ground (`Paths` from the shop knows one level floor), avoiding others, simple enemy states, sight checks.
- **Maths:** A*, additive blending, steering.

### 18. Effects and atmosphere
- GPU particles, light shafts, contact shadows, decals, camera shake. Each can be switched off.
- The glade gets fireflies and shafts into its pool, the marble game gets sparks and dust.
- **Maths:** ray marching, exponential fog, random directions.

### 19. The ruins sample
- The small adventure, built **only** with the public engine API. About 10 minutes of play.
- Every workaround becomes an issue, and the worst ones are fixed here.
- **Risk:** content. Placeholder models are fine, because this tests the engine.

### 20. Tools and version 0.1
- In-game inspector for entities and components, with a handle in the 3D world to move objects.
- FPS overlay, CPU and GPU timeline, pause and single step.
- `new-game` command that copies the template. A guide, "your first game in an hour", and API docs.
- One command that packages any sample for Windows, tested from a clean folder.
- **Check:** start a brand new game using only the guide. Every place you get stuck is a bug.

## Borrowed from Bevy, and not

- Borrowed: plugins (11), scenes as patches and the ready event (12), separate settings (10b), culling
  by pose (14), debug drawing (15), overlay and move handle (20).
- Not borrowed: its own ECS and parallel scheduler (hecs and a fixed order are enough), path tracing,
  DLSS and mesh shaders, WESL shaders, a home-made UI framework.
- Bevy's source is a good reference when stuck. Its MIT/Apache licence needs its notice kept if code
  is copied.

## Order and stopping points

- C1 and C0 of the cosy mode, stages 1 and 2 of `samples/plant_shop/docs/LIFE_PLAN.md` (first person, day and night) and its parts A (real plants, a roof to
  walk on) and B (sky, weather, a first simple city) are done. Next is part C (looks and movement), once the user has reviewed part B. It starts with
  pictures of the 5 weakest looking things and a proposal for each, and the user chooses.
- The order is 11, 10b and the plant shop (all done), then 13, 14, 15, the Bevy checkpoint, then 16 to 20.
- **After 11** the engine exists. **After 15** it has made a second, different game. **After 16** it can make a
  complete small game. That is the first sensible point to start one of your own.
- 17 to 20 can change order to suit the game you want to make.
- **Risk to the whole plan:** building engine for ever. If a milestone gives no sample something new
  to play or see, cut it.

## Prompt for the next session

Run `/clear` and paste: `Read CLAUDE.md and docs/ENGINE_PLAN.md. Read samples/plant_shop/docs/LIFE_PLAN.md too, then do its next stage only and stop for review.`
