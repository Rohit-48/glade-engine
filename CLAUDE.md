# Glade

A reusable 3D engine in Rust for many small and medium games. The glade is its first sample game and the plant shop its
second, a complete small game. Marble and ruins follow. `docs/ENGINE_PLAN.md` holds the rules, design and milestones from 11 on, and wins over `PLAN.md`, which
holds milestones 0 to 10, the glade's style targets and the log.
`docs/reference.png` is the target of the glade sample only: match its mood and style, never copy it.

## Where things are
- `crates/engine`: the engine and its shaders. `src/game.rs` holds what a game sees: `Game`, `Plugin`, `Context`.
- `crates/engine/src/plugins`: the parts a game switches on.
- `samples/plant_shop`: a shop game. `docs/MODELS.md` there lists its models, sizes, bones, clips and sounds.
- `samples/glade`: the first sample. `template`: the smallest game, copied to start a new one (`template/README.md`).
- New games live in their own folders outside this repository, with the engine as a path dependency.

## Commands
The project lives at `C:\dev\glade` and builds with the Windows toolchain. From WSL, call
`/mnt/c/Users/Rohit/.cargo/bin/cargo.exe` with the repo as the working directory.

- `cargo run -p glade` (WASD walks, E wakes the lantern, right mouse drag turns, wheel zooms, Esc menu). `-p my_game` is
  the template. Every game has the F1 panel, and F2 flies with WASD and Q/E.
- `cargo run -p plant_shop` (first person: the mouse looks, WASD walks, E or click uses what the dot is on, Q puts away, number
  keys or arrows and Enter choose from a list, T skips the tutorial, Esc menu). `--play` starts without the menu. `--busy` builds every upgrade and fills the
  queue with 8 customers, for measuring. `--evening` starts after the first day, and with `--busy` at dusk with all lamps on. These three never load or save a game.
  They play the cosy mode, and with `--classic` the classic one.
- `--ui` next to `--shot` draws the user interface into the picture too.
- `cargo run -p glade -- --frame 120 --shot out.png`, for every game. `--awake` is the glade's own option.
- `cargo run -p glade -- --timings` prints the median GPU time per pass and the CPU time per step and per save. `--size 960x540` works with it
  and with `--shot`.
- `powershell.exe -ExecutionPolicy Bypass -File tools/package.ps1 samples/glade` builds the zip for other computers in
  `target/dist`. It takes the folder of any game.
- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `grep -rniE "lantern|creature|glade|liquid|shop|keeper|customer" crates/engine` must find nothing
- `python3 tools/compare.py out.png` compares the glade's brightness with the reference

Placeholders: `python3 samples/glade/tools/placeholder_sounds.py` (or `plant_shop`), and Blender with `-b --factory-startup -P` and
`samples/glade/blender/placeholders.py`, `samples/plant_shop/blender/placeholders.py` (add `-- name` for one model) or
`template/blender/start.py`. The samples' scripts never overwrite a file, because
the user replaces placeholders with finished models.

## Engine rules
- A new game starts from the template and never needs a change in the engine.
- Every engine feature is used by a sample now. Don't build for imagined games.
- Engine code never names game things: no lantern, creature, glade or liquid in the engine crate.
- Games use the engine's public API, not wgpu or Rapier. A workaround in a sample is an engine gap: report it.
- Features are plugins a game switches on. Each game chooses its own look.
- Gameplay values live in components and scene files. Settings and saved games are separate files.
- Prefabs are patches: a scene lists only what differs. `Ready` fires once an object and all its children have loaded.
- No editor (Blender is it), scripting language, second graphics backend, custom physics or networking.
- Fixed 60 Hz update with interpolated rendering. Explain the maths of each milestone briefly.

## Engine code
- wgpu stays at 30 (egui-wgpu needs it), kira at exactly 0.12.5 (0.12.6 uses glam 0.34).
- wgpu clip space is DirectX-style: use `glam::camera::rh::proj::directx`. Depth is reversed
  (near 1, far 0): clear to 0, compare with `Greater`.
- Read the pinned crate's source or docs.rs before using an API. Do not trust memory.
- Style values live in the game's `assets/style.ron`, never in code. Each part owns a section, a struct that
  implements `Section` with its sliders. The F1 panel rewrites that file, so document values in the struct. Hex colours
  convert to linear on load.
- Scene shaders start with `#include "common.wgsl"`. Its `Frame` must match `FrameUniform` in `src/render/frame.rs`. What
  only one plugin needs goes into that plugin's own uniform (group 3), not into `Frame`.
- `kept_share` and `SHRINK` in `src/plugins/grass.rs` must match `grass.wgsl`, and `Blade` in `src/plugins/meadow.rs` must
  match the shader's `Blade`.
- Material names in the glTF choose the shading: `terrain`, `moss_rock`, `foliage`, `glass`, `filling`, `window`, `glow`, otherwise
  the plain ramp. Stops at nearly the same place in the ramp give hard shading steps. A suffix after a dot is ignored. A prefab can map other names: `materials: {"liquid": Filling}`.
- Models are solid as drawn, unless they contain meshes named `col_...`, which are never drawn. Prefabs with
  `moves: true` are not solid. Spawned ones are solid too, until they are removed.
- `Influence` in `src/assets/gltf.rs` and `Instance` in `src/render/mesh.rs` must match `common.wgsl`. All skeletons share one
  storage buffer, and each instance knows where its joints start.
- Everything visible is collected from the world for every picture. A layout object that never moved keeps its exact matrix, so
  pictures repeat to the pixel.
- `ctx.spawn(world, "prefab", (components,))` and `ctx.despawn(entity)` take effect at the end of the step. The entity is reserved at
  once, but has no components until then. `ctx.ready()` lists what has appeared since the last step, children first: use it for
  what needs the prefab's components.
- `ChildOf` ties an object to another one, or to a bone. The engine then sets its `Transform`, so move it by changing `place`.
- `Hidden`, `Tint` and `Highlight` (plugin `Outlines`) change how one object looks. `pick` tests triangles, or the `col_`
  meshes if there are any. Things with a skeleton count as a box.
- Ask for `ctx.pointer_ray()` before `input.take_click()`: until then it stays where the click was.
- `Paths` finds ways on one level floor and doesn't see things that appear later: make a new one then.
- `Panels` draws boards, buttons and bars with the colours of the style section `panels`. `ctx.random.weighted` picks by weight.
- A game's own data are RON files read with `read_asset`. `ctx.asset_changed("data")` says when a file in `assets/data` changed.
- A plugin with a render pass implements `Feature` in `src/render/mod.rs`. The order there is fixed: solid things first,
  see-through things last. Draw what hides other things first: ground before rocks cost 0.16 ms.
- `Outlines` needs the shapes picture (`src/render/shapes.rs`): object number, normal and distance of what is in front. It is only
  drawn when a plugin asks for it. A plugin that draws solid things with its own shader draws into it too (`draw_shapes`).
- `Lamps` lights with the 16 lamps nearest to the camera, without shadows. The count must match `common.wgsl`.
- WGSL entry points can't call each other. Put shared code in a plain function.
- Sounds are listed in the game's `assets/audio.ron` and played with `ctx.play(name, place)`. Each channel there gets a slider.
- A saved game holds the differences from the scene file, for components marked with `App::saves`, by the object's name in the
  layout. Raise `App::save_version` and extend its convert function when old files no longer fit.
- Spawned objects are saved if they have a marked component besides `Transform`, and layout objects that are gone are listed. Spawned
  children are saved too, but come back without their parent: the game puts them back in `loaded` or when `ctx.ready()` lists the object.
  `Unsaved` keeps an object and everything that belongs to it out.
- With `App::rest_without_focus` a game stops when another window is in front: no steps, no pictures, no sound. It saves in
  `Game::resting`. The time away never counts as steps. Not while the F1 panel is open, so files can be edited next to a running game.
- `App::choice` puts a choice on the settings page, and `ctx.screen` limits frames and resolution. Follow both in `Game::ui`, because a
  menu can stop the steps.
- Files of saved games are written on another thread. Use `SaveFiles::finish` before reading one.
- `Menu::pauses` stops the game's steps while the menu is open. Plugins go on. The menu only opens in a window or with `--ui`.
- `ClipPlayer` blends clips: `play` starts one, `vary` changes to a variant without losing the beat, `passed(0.25)` is true in the step
  in which that share of the clip goes by.
- `FirstPerson` moves whoever has `Eyes`, and needs `Physics`. A game sets `eyes.busy` while somebody reads a list: that frees the mouse and
  stops the feet. Call `eyes.arrive()` after putting them somewhere else. With `OnlyShadow` their own body only casts a shadow.
- `Lifts` moves everything with a `Lift`, and every `Passenger` inside. Put it before `FirstPerson` in the list of plugins, or the view lags one step
  behind. `stays_solid: true` in a prefab gives something that moves a solid shape that follows it.
- `InView` keeps an object at a place in front of the camera (+X right, +Y up, -Z ahead) with everything that belongs to it. Nothing in the
  world hides it. That is how hands are shown.
- The game asks for the mouse with `input.caught`, and the window hides and locks it only while it has the focus. **Window tests set
  `ENGINE_LEAVE_MOUSE=1`**, or they grab the user's mouse. Then the view follows `WM_MOUSEMOVE`.
- `App::number` puts a slider on the settings page. Read it with `ctx.settings.number(name)`.
- `times` in the style file lists looks by the hour, each a patch on the rest of the file. A game calls `ctx.style.set_hour(hour)`, and everything in
  between is blended (`Section::blend`). In F1, "Clock" chooses which look the sliders change. Without `set_hour` nothing changes.
- The plugin `Daytime` draws the sky (style section `sky`) and brings `LitAt`: from when to when a `Lamp` or `Glow` is on. The disc in the sky is
  wherever `light.sun` is, so the moon is the same light with other colours. They change places while both are below the horizon.
- The plugin `ShowWeather` shows `ctx.weather`: clouds, rain, wind and mist, each from 0 to 1. The game decides what the weather is, the engine keeps
  `ctx.passed` (how wet everything is, how far the clouds went). Its looks are in the style section `weather`. Rain, wetness and drops on panes only
  appear under the open sky: a second depth picture from straight above, the pass `cover`, knows where that is.
- The clouds in the sky and their shadows are the same function (`cloud_edge` in `common.wgsl`), so they always match. Ink lines fade in fog and mist.
- `Glow` with `vanishes: true` can't be seen while it is off, such as light in a window. `ctx.set_loudness(name, 0..1)` turns a sound that loops up and down.
- `sun.open` in the style lights what lies beyond the light pool. Without it, everything out there is in the shade.
- Ask for the next frame in `about_to_wait`, never while drawing: Windows can lose that request, and the picture freezes.
- Files that a game writes go to `%APPDATA%\<title>`: `settings.ron`, saved games and the log. Live tests set their own `APPDATA`, so they
  never touch the user's game. Run a program directly only with `CARGO_MANIFEST_DIR` set to the game's folder, because
  that is where it finds `assets/` while developing. A packaged game finds `assets/` next to the exe.
- Never write a path of this computer into the program.
- Lighting is linear HDR. Tonemap once, at the end, in `composite.wgsl`. `Post` in `post.wgsl` must
  match `PostUniform` in `src/render/post.rs`.
- Assets and engine shaders reload while running. A failed reload logs and keeps the old version.
- Test the window as well as headless mode: the panel only exists there. Play one window at a time, with the window on top:
  Windows draws no covered window, and egui needs the focus. Scripted windows go off the screen (x = -4000), so that the user's
  own mouse can't get in the way. A resting game needs the messages for focus (`WM_NCACTIVATE`, `WM_SETFOCUS`) first. Close it by its first window
  handle, because `MainWindowHandle` changes when the window goes behind others. Clicking twice needs two places, or winit ignores the move. Send move, press and release of a click together, because Windows reports that the mouse left at once.
- The log says how many pictures per second there were each time a game rests (`RUST_LOG=engine=debug`). Measure only while the computer is
  unlocked: on the lock screen, Windows draws 3 per second for every window.
- Any wgpu error is a bug. They are logged and make the program exit with a failure code.
- +Y up, right-handed.

## The glade
- 1 unit = one creature length. A computer without a sound device must still work.
- The creature's model needs clips `idle`, `walk` and `interact` if it has a skeleton.
- Where light falls is in the scene file, how it looks is in the style.
- Its pictures at frame 0, 120 and 400 (`--awake`) are the engine's regression test: compare the pixels before and after a
  change that should not change the look.

## The plant shop
- `docs/shop_reference.webp` is its target: match mood and style, never copy the character or layout.
- `src/play.rs` plays the game with the mouse and keys, without a window: it finds a place from where a thing can be seen, walks there with W,
  turns the head and presses E. Extend it with every stage.
- `view.rs` holds the player's hands: where they are for each thing (`Holds`), and how they move while they work (`gesture`).
- `clock.rs` holds the day: `Morning` (the clock waits), `Open`, `Summary`, `Evening` (free time, until 24:00), and sleeping. Only the sign opens the
  shop and only the bunk ends the day. The night grows plants for `night_growth` seconds in total, no matter when the player goes to bed.
- `cargo test -p plant_shop pictures_of_every_hour -- --ignored` writes `target/hour_*.png`. Look at them after every change of the light.
- `cargo test -p plant_shop pictures_through -- --ignored` writes what the keeper sees at many places to `target/eyes_*.png`. Look at them after
  every change of a model or a place.
- `cargo test -p plant_shop pictures_of_the_roof -- --ignored` does the same for the lift and the roof (`target/roof_*.png`). `--timings --roof` measures the
  view from up there.
- **Every plant is a `Pot`.** `is_farmed` ones came with the shop or from the roof and cost 60 %. A `Plot` is a pot that is a part of a bed. `Spot::kind` says
  what a place is for: plants grow on a `Bench`, and rest everywhere else once they are ready (`pots::settle`).
- `weather.rs` holds the weather (`Books.sky`, saved), `assets/data/weather.ron` how often each kind comes. `cargo test -p plant_shop
  pictures_of_every_weather -- --ignored` writes `target/weather_*.png`. `--timings --rain` measures it in the rain.
- `blender/city.py` builds the houses, towers, giant tree, sea and meadow, and `blender/layout.py` puts them down.
- Everything above 2.6 m is on the roof (`cabin::is_up`). The keeper can only be there while the lift is, so it always waits for them.
- `every_place_can_be_reached` takes each plant from its shelf and puts it back. Run it after moving a shelf or a plant.
- Real saved games of older versions are in `src/play/old_saves`. Add one before changing what is saved.
- The places are built in the order of `docs/LIFE_PLAN.md`, one stage at a time. It wins over `COSY_PLAN.md`.
- `assets/data`: `plants.ron`, `customers.ron` (kinds and hints), `upgrades.ron`, `farm.ron` (roof farm, promises, liked plants), and `shop.ron` with the rules and the balance. After a change
  there, `a_careful_shopkeeper_wins` and `a_lazy_shopkeeper_goes_bankrupt...` show whether the game can still be won and lost.
- Upgrades are markers in the layout. `for_sale` in the scene file says which prefab appears there once it is bought.
- `Books` (`day.rs`) holds everything about the business. The keeper carries a copy, which is what gets saved. New values that must survive a
  restart go there. It is saved every `save_every` seconds, after buying something, and when the player leaves.
- `modes` in `shop.ron` holds only what differs between cosy and classic. Code asks for a rule (`rules.mode.customers_leave`), never for the
  mode's name. Each mode has its own saved game: `cosy.ron`, and `shop.ron` for classic, as before there were modes.
- Whatever a customer or the keeper is in the middle of must survive a save. `load_many_moments` in `play.rs` checks that at many moments, and
  `a_hundred_focus_changes_change_nothing` that leaving changes nothing.
- **Everybody can be helped.** `farm.rs` counts what is ready (`Supply`) and takes away what those in the shop and those with a promise need. Only if
  something is left does a new customer come in, and they only wish for that. A new way to use up a finished plant must keep this true:
  `play/farm.rs` checks it over 10 or 20 days for each case, and over 56 cosy and 200 classic ones with `cargo test -p plant_shop many_days -- --ignored` (3 minutes).
- A pot must earn more than a bed, per plant and per minute. `a_pot_earns_more_than_a_bed` compares all plants.
- A plant from the lift belongs to the roof until it is put down or sold: `Unsaved` in the hands, back in its bed in the saved game.
- `lessons.rs` is the tutorial: it looks at the hands and says what comes next. `the_tutorial_leads_to_the_first_sale` only does what it says.
- 1 unit = 1 metre. The brief, its rules and stages are in `docs/ENGINE_PLAN.md`.

## Finishing a milestone
From 11 on:
- `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass, no wgpu errors.
- Every sample still runs, checked in a window and by screenshot.
- GPU time per pass and CPU time per step for each sample. Each frame stays under 16.6 ms at 1080p.
- List what the samples had to work around. Gaps to the reference only when the glade's look changed.
- Update the plan, commit, then stop for review.
