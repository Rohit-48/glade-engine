# From one scene to a game engine

Glade was built to match one picture. From milestone 11 on, the goal is different: **an engine for
small and medium 3D games, in Rust, that a new game can start from without editing the engine.**
The glade stays as the first sample game and as a visual regression test.

This file replaces the "what comes next" part of `PLAN.md` after milestone 10. Milestones 0 to 8 stand.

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
- GPU time per pass and CPU time per step for each sample. Each stays under 16.6 ms at 1080p on the
  RTX 3050.
- Report what the samples had to work around. Those are the engine's real gaps.
- Update this file, commit, then STOP for review.

## The three sample games

| Sample | Kind | What it forces the engine to have |
|---|---|---|
| **glade** | Mood piece, exists | Painterly look, grass, glass, skeletal animation |
| **marble** | Roll a ball through 3 short levels, collect, reach the goal | Rigid bodies, triggers, level changes, score, restart, a plain bright look |
| **ruins** | Small third-person adventure: explore, avoid 2 kinds of enemies, open doors with keys | Many animated characters, enemy behaviour, checkpoints, indoor lights, saving |

If all three run on the same unmodified engine crate, it is an engine.

## Target layout

```
crates/engine/     the library: app loop, input, assets, scenes, physics, audio, rendering
samples/glade/     game code + assets
samples/marble/
samples/ruins/
template/          the smallest possible game, copied to start a new one
```

A game implements one trait. This is the intended shape, to be settled in milestone 11:

```rust
impl Game for Marble {
    fn start(&mut self, world: &mut World, ctx: &mut Context) { ctx.load_scene("level_1"); }
    fn step(&mut self, world: &mut World, ctx: &mut Context) { /* 60 times a second */ }
    fn ui(&mut self, ui: &mut Ui, world: &World) { /* score, menus */ }
}
```

## What ties the code to one scene today

| Today | Has to become | Milestone |
|---|---|---|
| `sim.rs` holds the walking, lantern and camera logic | Game code in `samples/glade` | 11 |
| Lantern and liquid values in the shared `Frame` uniform and `Style` | Data of an optional glass effect | 11 |
| `Role::{Player, Lantern}` in `scene.rs` | Components that each game registers | 12 |
| Walk speed, gravity, capsule size, camera speeds as constants | Component fields in the scene file | 12 |
| Fixed key codes in `sim.rs` | Named actions | 13 |
| One sun, one light pool, one leaf mask | Many lights, the pool being one of them | 14 |
| One skeleton per scene | Any number | 14 |
| Fixed list of solid objects | Bodies that appear, move and vanish | 15 |
| Asset path compiled into the program | Relative to the exe | 10 |

## Milestones

### 9. Skeletal animation - in progress, unchanged

### 10. Audio, menu, save, release - unchanged, with three additions
- Separate music, ambience and effects volumes. Repeated sounds vary in pitch.
- The save file has a version number.
- Settings (volume, keys, quality) live in their own file, so deleting a save does not reset them.

### 11. Split engine and game
- Workspace with `engine` and `samples/glade`. The `Game` trait, `Context`, and `template`.
- Plugins: grass, foliage, glass, physics, audio and post effects are modules that a game switches
  on. A plugin adds its own components, passes, style values and shaders. One default set covers the
  usual needs, so the template stays short.
- **Check:** the glade's screenshot is pixel-identical to before the split. A search for "lantern"
  or "liquid" in `crates/engine` finds nothing. The template opens a window in under 30 lines.
- **Risk:** the biggest refactor of all. Move first, improve later. No new features here.

### 12. Entities, components and prefabs
- Games register components, and scene files attach them: `"door": (model: .., components: [..])`.
- Prefabs are patches: a scene names a prefab and lists only what differs. Every other field keeps
  the prefab's value, or the component's default.
- A `Ready` event fires once an object and all its children have loaded and spawned, children first.
- Parent and child transforms, spawning and despawning, events, timers, seeded random numbers.
- Errors name the file, the object and the field.
- **Maths:** transform hierarchies, local and world space.
- **Risk:** inventing a second Bevy. hecs plus plain functions called in a fixed order is enough.

### 13. Input actions and gamepad
- A RON file maps keys, mouse and gamepad to actions such as `move`, `jump`, `interact`.
- Remapping while running, dead zones, pressed / held / released, hints that show the right button.
- **Maths:** round dead zones and response curves.

### 14. A general renderer
- Many point and spot lights with a few shadows, many skeletons, sky, shadows that follow the camera.
- A `standard` lit material (colour, roughness, metal, normal map) next to the painterly one. Each
  game chooses its look in its style file.
- Animated characters are culled by their current pose, so a raised arm does not vanish at the edge
  of the screen.
- Culling and automatic instancing for everything, not only grass. A quality preset and a resolution
  scale.
- **Maths:** Cook-Torrance shading, light falloff, shadow cascades.
- **Risk:** GPU time. Test 50 lights and 100 characters, and publish the numbers.

### 15. Physics for games, and the marble sample
- Rigid bodies, triggers, collision events, layers, ray and shape casts, moving platforms, a jump for
  the character controller.
- Debug drawing any game can call: lines, shapes and text in the 3D world. Colliders use it first.
- **Sample:** `marble`, playable from start to finish with 3 levels.
- **Maths:** impulses, friction and restitution, torque.
- **Checkpoint, before 16:** compare the engine honestly with Bevy: what is missing, how long 16 to
  20 would take, and how the marble game would look in Bevy. The user decides whether to continue,
  or to move the grass, glass and painterly shaders to Bevy.

### 16. Game UI and levels
- Text, images, buttons, bars, focus with a gamepad, scaling with the window. Separate from the egui
  debug panel.
- Loading screens, assets loaded in the background and shared, switching levels without leaks.
- Pause, settings, game over.
- **Risk:** UI eats time. First try egui with a custom style, and only build more if it fails.

### 17. Animation and behaviour
- Animation state machines in RON, clips limited to some bones, events in clips (a footstep, a hit).
- Pathfinding on a walkable mesh, simple enemy states, sight checks.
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

- Borrowed: plugins (11), scenes as patches and the ready event (12), separate settings (10), culling
  by pose (14), debug drawing (15), overlay and move handle (20).
- Not borrowed: its own ECS and parallel scheduler (hecs and a fixed order are enough), path tracing,
  DLSS and mesh shaders, WESL shaders, a home-made UI framework.
- Bevy's source is a good reference when stuck. Its MIT/Apache licence needs its notice kept if code
  is copied.

## Order and stopping points

- **After 11** the engine exists. **After 15** it has made a second, different game. **After 16** it can make a
  complete small game. That is the first sensible point to start one of your own.
- 17 to 20 can change order to suit the game you want to make.
- **Risk to the whole plan:** building engine for ever. If a milestone gives no sample something new
  to play or see, cut it.

## Prompt for the main session

After milestone 10 is reviewed, run `/clear` and paste:

```text
Read CLAUDE.md, PLAN.md and docs/ENGINE_PLAN.md. The project is now a reusable engine for small and
medium 3D games, not one scene. Follow the instructions in ENGINE_PLAN.md where they differ from
PLAN.md. First update CLAUDE.md and PLAN.md to match. Then show me the proposed Game trait and crate
layout, and wait for my approval before moving any code. After that do milestone 11 only, and stop
for review.
```

For each later one: `Read docs/ENGINE_PLAN.md and do the next milestone.`
