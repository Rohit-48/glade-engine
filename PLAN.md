# Glade: plan and history

**The goal changed on 22 Dec 2026.** This is now a reusable 3D engine in Rust for many small and medium
games, and the glade is its first sample. `docs/ENGINE_PLAN.md` holds the rules, the design and
milestones 11 to 20, and it wins where the two files disagree. This file holds milestones 0 to 10, the
facts behind them, the glade's look and its assets, and the log.

"Glade" is a working name: a small creature in a dark forest glade, a pool of warm light, and a glass
lantern it can wake up.

**Status: milestones 0 to 11 are finished, including 10b. `docs/ENGINE_PLAN.md` says what is next.**

| Milestone | State | Commit |
|---|---|---|
| 0 Window | finished | `013fd17` |
| 1 Cube, screenshot mode | finished | `4e5fdf7` |
| 2 Models, scenes, hot reload | finished | `745d97e` |
| 3 Light, shadow, fog | finished | `4cac931` |
| 4 Terrain, moss, grass | finished | `f2fefff` |
| 5 Flowers, leaves | finished | `eb924db` |
| 6 Post effects | finished | `4ca5669` |
| 7 Glass, liquid, glow | finished | `aaea707` |
| 8 Physics, character, camera | finished | `985d3d1` |
| 9 Skeletal animation | finished | `21ffa8e` |
| 10 Audio, menu, save, package | finished for the glade, reusable since 10b | `deeaad2` |
| 11 Split engine and game | finished | `c8f8eaf` |
| 10b Audio, menus, settings, saving for any game | finished | see the log |

The models, textures and sounds are still placeholders.

## 1. Decisions

### Yours

| Topic | Decision |
|---|---|
| Reference | Received and saved as `docs/reference.png`. Section 9 holds what I measured. |
| Build | Native Windows, MSVC toolchain, repo at `C:\dev\glade`. I run cargo from WSL through PowerShell. |
| Assets | You model them in Blender. I supply the export spec (section 7) and placeholders. |
| Camera | Guided diorama: follows the character, with limited orbit and zoom. |

### Mine, please check

1. **Vulkan only.** One backend means one set of bugs, and WGSL reaches it without a DirectX
   shader compiler.
2. **The player is a small creature**, seen close up. A placeholder with a skeleton and three
   clips stands in until your model is ready.
3. **The one interaction:** walk up to the lantern and press E. The liquid rises, the markings
   light up and a sound plays. Save/load stores this state and the player position.
4. **The light pool is sunlight through a gap in the leaves.** The spotlight points the same way
   as the sun, so one shadow map serves both. A second shadow map would cost GPU time for a
   difference nobody would see.
5. **4x MSAA (edge smoothing) is added.** You didn't list anti-aliasing, but thin grass at 1080p
   shimmers badly without it. TAA would smear moving grass, and it makes screenshots depend on
   earlier frames.
6. **Layout comes from Blender, meaning comes from RON.** You place empties named after prefabs
   (`rock_a.003`) and export `layout.glb`. The RON file says what `rock_a` is. Nobody types
   coordinates by hand.
7. **Depth of field runs before bloom**, so blurred highlights glow as they would in a lens.
8. **Creature-sized units.** The reference is a macro shot: the creature is about as long as one
   grass blade. So 1 unit = about one creature length, not 1 metre. At true scale the creature
   would be a few centimetres long, and physics tolerances behave badly that small.
9. **Rocks grow real moss tufts.** In the reference the moss has a fuzzy, leafy outline that
   colour blending alone can't give. The grass system also scatters very short blades on
   up-facing rock surfaces. This adds to your blend by normal and doesn't replace it.
10. **No sky.** The reference has none. A dark wall of large leaves closes the background.
11. **Extra crates:** `egui-winit`, `egui-wgpu`, `pollster`, `bytemuck`, `image` (PNG), `log`,
   `env_logger`, `anyhow`. Random numbers and argument parsing are a few lines of our own.

## 2. Facts checked on 22 Dec 2026

Crate versions come from the crates.io index. API notes come from the published crate source.

| Crate | Pin | Note |
|---|---|---|
| wgpu | 30.0.2 | 31 exists. egui-wgpu 0.38.1 requires `^30.0`, as you said. |
| winit | 0.30.13 | |
| glam | 0.33.12 | rapier3d 0.36 reaches glam through `glamx`, which requires `^0.33`. |
| **kira** | **=0.12.5** | **0.12.6 moved to glam 0.34.** An exact pin avoids two glam versions. |
| rapier3d | 0.36.1 | Includes `KinematicCharacterController`. |
| egui, egui-wgpu, egui-winit | 0.38.1 | Needs Rust 1.95, which sets our minimum version. |
| gltf / hecs / ron | 1.4.1 / 0.11.4 / 0.12.3 | |
| serde / notify | 1.0.230 / 9.0.1 | |

wgpu 30 details that older tutorials get wrong:
- `push_error_scope` returns a guard, and you call `.pop()` on the guard.
- Getting the next surface texture returns a `CurrentSurfaceTexture` enum, with cases such as
  `Suboptimal`, `Timeout` and `Occluded`.
- `bind_group_layouts` and vertex `buffers` take `Option`s, and `enumerate_adapters` is async.

glam 0.33.1 moved the camera functions: use `glam::camera::rh`, with the `directx` projections,
because wgpu clip space follows that convention on every backend.

Your machine:
- RTX 3050 6 GB Laptop, 95 W limit. **The Intel GPU drives the 1920x1080 120 Hz display**, so we
  must request the high-performance adapter and log which one we got.
- VS Build Tools and the Windows SDK are installed. Rust 1.100.1 was installed for milestone 0.
- C: has 48 GB free. Rust build folders can grow to many GB, so I will watch the size.

## 3. Architecture of the glade until milestone 10

Milestone 11 replaced the crate and module layout. The rest still holds. See the design in `docs/ENGINE_PLAN.md`.

One Cargo package: a library (the engine) and a binary (the demo).

```
winit events -> input
                  |
   fixed update, 60 Hz: input -> character -> physics -> interaction -> animation
                  |  keeps the previous and current transforms
   render, any rate: interpolate -> extract visible items -> passes -> present
```

- **Fixed update.** An accumulator collects real time and spends it in 1/60 s steps. Rendering
  blends the last two states by the leftover fraction. On your 120 Hz display this matters:
  without it, every second frame would repeat.
- **ECS (hecs)** holds the objects that do something: the character and the lantern. Everything else
  stays a plain list. Terrain and grass are plain renderer data, because nothing
  queries individual blades.
- **Extract step.** The renderer gets a flat list of draw items and never touches the ECS.
- **Materials** are a small fixed enum: `Ramp`, `Terrain`, `MossRock`, `Foliage`, `Grass`,
  `Glass`, `Liquid`, `Glow`. There is no material graph.
- **Passes** are plain functions called in order. There is no render graph.
- **Style** is one `Style` struct loaded from `style.ron`, edited by egui and uploaded as one
  uniform buffer. A "Save style" button writes it back.
- **Hot reload.** `notify` watches `assets/`. Changes are debounced and applied between frames. A
  shader is compiled inside an error scope, and the live pipeline is swapped only on success. On
  failure the old one stays and the error is logged with file and line.
- **Headless.** `--scene demo --frame 120 --shot out.png` runs 120 fixed steps with a fixed seed,
  renders offscreen through the same passes and saves a PNG. It hides the UI, disables hot reload
  and exits non-zero on any wgpu error. `--timings` renders extra frames after a warm-up and
  prints the median GPU time per pass.

Conventions: 1 unit = one creature length, +Y up, right-handed, colours authored in sRGB and converted to linear once
on load.

## 4. Render pass order

Scene colour is `Rgba16Float` at 1080p. Depth is `Depth32Float`, reversed (near = 1, far = 0).
Budgets are **my estimates, not measurements**. Real numbers replace them from milestone 4.

| # | Pass | Output | What happens | Budget ms |
|---|---|---|---|---|
| 1 | Sun shadow | 2048² depth | Rocks, props, leaf cards, creature. Grass receives but doesn't cast. | 1.0 |
| 2 | Opaque | HDR + depth, 4x | Props, rocks and creature, then terrain | 2.0 |
| 3 | Foliage | same, 4x | Grass, moss tufts, flowers, leaf cards, leaf wall. Resolves to `scene_opaque`. | 3.5 |
| 4 | Glass | same, 4x | Liquid, glow marks, glass. Reads `scene_opaque` for refraction. Resolves to `scene_hdr`. | 0.6 |
| 5 | Blur setup | half-res | Nearest depth of 4 samples, blur radius, near/far split | 0.4 |
| 6 | Depth of field | half-res | Gather blur, near and far layers separately | 1.8 |
| 7 | Bloom | 5 mips | Downsample, then upsample | 0.8 |
| 8 | Composite | 8-bit | Combine, exposure, tonemap, grade, vignette, dither, sRGB encode | 0.5 |
| 9 | UI | 8-bit | egui | 0.3 |
| | **Total** | | Hard limit 16.6 | **10.9** |

Why it is arranged this way:
- Passes 2 and 3 are separate so that grass gets its own GPU timing.
- Glass writes depth. Otherwise the lantern would be blurred by the distance of whatever is
  *behind* it.
- The tonemap happens once, in pass 8. Everything before it is linear HDR.
- The surface uses a non-sRGB format and pass 8 encodes sRGB itself, because egui blends in gamma
  space.

## 5. File layout

See "Crate layout" in `docs/ENGINE_PLAN.md`. Paths in the older log entries below are those from before milestone 11.

## 6. Milestones

Every milestone also meets your DONE MEANS list: fmt, clippy, tests, no wgpu errors, screenshot
compared with the reference, 3 biggest gaps, PLAN.md updated, commit, stop.

### 0. Repo and window
- **Tasks:** install Rust with rustup (I ask first), move this folder to `C:\dev\glade`, git init,
  dependencies (each added when first used), window, clear colour, resize and minimise handling, logging, CLAUDE.md.
- **Maths:** linear versus sRGB colour, and why lighting is computed in linear.
- **Risk:** wrong GPU chosen. We log the adapter name and warn if it isn't the NVIDIA one.
- **Screenshot:** screenshot mode arrives in milestone 1, so this one is a window capture.

### 1. Triangle to textured cube, screenshot mode
- **Tasks:** pipeline, reversed depth, fly camera for development, textured cube, fixed timestep,
  headless PNG output.
- **Maths:** model, view and projection matrices, perspective divide, why reversed depth is more
  precise.
- **Tests:** projection maps near to 1 and far to 0. Two headless runs give identical pixels.
- **Risk:** texture readback needs rows padded to 256 bytes, a classic source of skewed images.

### 2. glTF, RON scenes, hot reload
- **Tasks:** mesh and texture loading with mipmaps, prefab table, `layout.glb` empties, shader,
  style and scene reload, first egui panel, placeholder models.
- **Maths:** quaternions, transform hierarchies, tangent-free normals (inverse transpose).
- **Tests:** RON round trip. A broken shader keeps the old pipeline.
- **Risk:** editors save in several steps, so a file may be read half-written. Debounce and retry.

### 3. Light, shadow, fog
- **Tasks:** ramp lighting from colour stops in RON, sun shadow with soft filtering, spotlight with
  leaf mask, height fog, sliders for all of it.
- **Maths:** Lambert and half-Lambert, ramps as a 1D lookup, projecting a point into light space,
  exponential fog.
- **Risk:** shadow acne or floating shadows. Use slope and normal bias. The shadow map covers a
  fixed area set in the scene file, so its edges cannot shimmer when the camera moves.
  Shadows feed *into* the ramp, so they turn blue-green, not black.

### 4. Terrain, moss rocks, grass
- **Tasks:** terrain mesh with painted grass density, moss by upward normal plus noise, moss tufts, grass in
  chunks, wind, frustum culling, distance fade, **GPU timings per pass**.
- **Grass design:** each blade is real geometry with 7 vertices near and 3 far, so it needs no
  alpha texture. Blades scatter over terrain triangles by area and painted density, and copy the
  terrain normal. Each chunk is stored in random order, so drawing only the first N blades thins
  it evenly. Blades shrink before they disappear, which hides popping.
- **Starting size:** about 60,000 visible blades plus 40,000 moss tufts, tuned by measurement.
  The reference uses *broad, long, clearly separate* blades, not a fine lawn, so blade width and
  curve matter more than count. A few tall, pale blades stand above the rest.
- **Maths:** plane tests for culling, barycentric scattering, scrolling noise for wind, bending a
  blade while keeping its length.
- **Risk:** the largest GPU cost in the project. Fallbacks in order: fewer blades, earlier
  3-vertex blades, 2x MSAA.

### 5. Flowers and leaf cards
- **Tasks:** alpha-tested two-sided foliage, alpha-to-coverage edges, light through leaves, sway
  from vertex colour, dark foreground leaves framing the camera view, leaf wall behind.
- **Maths:** wrapped and back lighting for fake translucency, why alpha shrinks in mipmaps.
- **Risk:** leaves thinning out at distance. Rescale alpha per mip to preserve coverage.

### 6. Post chain
- **Tasks:** passes 5 to 8, focus that follows the subject smoothly, all sliders.
- **Maths:** thin lens and circle of confusion, why a small-to-large blur chain is cheap, tone
  curves, lift/gamma/gain.
- **Risk:** blurred foreground leaves are the hardest part, because they must spread *over* sharp
  objects. That is why the near layer is separate. Expect tuning here.

### 7. Glass, liquid, glow
- **Tasks:** fresnel edges, refraction by offset, coloured liquid with a tilting surface, glowing
  markings that feed bloom.
- **Maths:** Schlick fresnel, Snell's law and our cheap version, absorption with depth (Beer's
  law), a damped spring for slosh.
- **Risk:** transparent sorting. There is one glass object, so the order is fixed: back glass,
  liquid, marks, front glass.

### 8. Physics, character, camera, interaction
- **Tasks:** Rapier colliders from `col_` meshes, character controller, follow camera with limits,
  lantern interaction, grass bending around the player.
- **Maths:** move-and-slide, slope limits, frame-rate independent smoothing (`1 - exp(-k*dt)`).
- **Risk:** camera jitter. The camera follows the *interpolated* position, not the physics one.

### 9. Skeletal animation
- **Tasks:** skin loading, clip sampling, crossfade between idle, walk and interact, GPU skinning
  in the main and shadow passes.
- **Maths:** joint matrices and inverse bind matrices, slerp, weighted blending.
- **Risk:** export mistakes. A loader check reports bad weights or missing clips by name.

### 10. Finish
- **Tasks:** ambient loop, footsteps and lantern sound (kira), menu (start, continue, volume,
  quit), save/load in RON, on-screen timings, release zip, run test from a clean folder.
- **Maths:** decibels and distance falloff.
- **Risk:** works only on this machine. Link the C runtime statically and find assets relative to
  the exe.

## 7. Assets you make

Code never waits for you: I make plain placeholders with a Blender script. The *look* of a
milestone can't be judged properly until your model is in. Triangle counts are guides.

| Needed for | Asset | Guide |
|---|---|---|
| M4 | `terrain.glb` | 40 x 40 units, up to 20k tris. Vertex colour R = grass density, G = moss on bare ground. Without vertex colours, grass grows everywhere. |
| M4 | `rock_a`, `rock_b`, `rock_c` | Up to 2k tris, big rounded boulders, 3 to 6 units wide, smooth shaded, no baked moss |
| M4 | `layout.glb` | Empties only, named after prefabs |
| M5 | `flower_a`, `flower_b`, `flower_c` | One tall, one low cluster, one tiny white. Up to 300 tris each. Vertex colour R = sway (0 at root), G = brightness. Material names start with `foliage`. |
| M5 | `leaf_card_a`, `leaf_card_b`, `leaf_mask.png` | Broad pointed leaves. One 1024² leaf texture with alpha, plus a greyscale mask for the light |
| M7 | `lantern.glb` | Materials named `glass`, `liquid`, `glow`, the rest solid. Glass and liquid are separate closed, convex shapes; the liquid fills the whole inside and the engine cuts it at its level. Markings are a patch just outside the glass, with UVs and a texture with alpha. |
| M9 | `creature.glb` | Faces Blender's +Y, about 0.8 tall and 0.75 wide without ears or leaves, feet at the origin. Up to 8k tris, 40 bones (the engine allows 64), 4 weights per vertex, plain materials only. One NLA track per clip: `idle` and `walk` loop, so their first and last frame must be the same pose; `interact` touches the lantern in the middle. Export with animation mode "NLA Tracks". No root motion: the walk stays in place. Set `stride` in `demo.ron` to the distance one walk cycle covers. |
| M10 | Audio in `assets/audio` | WAV, 16 or 24 bit. `ambience.wav` loops, so its end must run into its start. `footstep_1` to `footstep_3`: one step each, with no silence in front. `lantern_wake`, `lantern_sleep`. `samples/glade/tools/placeholder_sounds.py` makes placeholders and never overwrites a file. Feet must land at the start and in the middle of the `walk` clip, because that is when steps are heard. |

Export rules: glTF binary, active vertex colour layer included, +Y up, scale and rotation applied, modifiers applied, 1 Blender metre = 1 unit (one creature length),
origin at the base. Collision meshes start with `col_`. Material names will choose the shader
(from milestone 3); colour and texture come from the glTF material. Your own designs, please: the reference's creature is a red
frilled caterpillar and its device is a white-capped measuring cylinder with a scale, a pointer,
a number and a blue hose. Avoid all of those.

## 8. Risks across the project

| Risk | Response |
|---|---|
| GPU time over 16.6 ms | Measured from M4. Cut in order: grass count, blur samples, MSAA. |
| Laptop power limits skew timings | Warm up, use the median, note plugged in or on battery. |
| Final art arrives late | Placeholders keep the code moving. The look is re-checked when a model lands. |
| The style drifts toward generic 3D | Compare every milestone with the reference. Style values stay live-editable. |
| Scope creep | If no sample uses it now, it isn't built. |

## 9. Style targets, from `docs/reference.png`

Colours are averages of small areas in the image, so they already include its lighting and grade.
They are what the final picture should land on, not values to type in as surface colours.

| Area | Colour | Area | Colour |
|---|---|---|---|
| Moss, lit | `#93aa3d` | Moss, shade | `#143515` |
| Rock, lit | `#dcc379` | Rock, shade | `#2d3c31` |
| Grass, lit | `#729931` | Grass, middle | `#32641e` |
| Grass, dark front | `#1d2a26` | Background leaves | `#274d2d` |
| Darkest background | `#011a1a` | Bottom corners | `#041d10`, `#0d210d` |
| Glow markings | `#c1dbdb` | Coral flower | `#a0664f` |

Brightness on a 0 to 255 scale: median 48, 95th percentile 166, 99th percentile 199. **Half of
the picture is very dark and almost nothing is pure white.** This is the easiest thing to get
wrong, so every screenshot is checked against these three numbers.

What makes the look, most important first:
1. **Hue shifts with light.** Shade is green to teal, light is yellow-green. The ramp must change
   colour, not only brightness.
2. **One small pool of light** on the mossy rock, falling off quickly, with leaf-shaped breaks.
3. **Large shapes.** Broad blades, big round rocks and wide leaves, with little fine texture.
4. **Low camera and long lens**, close to the ground, with a sharp middle distance. Front flowers
   and the back leaf wall are soft, but their shapes stay readable. The blur is moderate.
5. **Fuzzy moss outline** where the rock meets the light.
6. **Glow is thin and cool:** near-white cyan lines with a tight halo, not a wide haze.
7. **Glass is almost invisible** except for pale edges. Refraction is weak and the liquid is milky.
8. **Small warm accents** (coral, magenta, yellow) against the green, kept to the frame edges.

## Log

- 22 Dec 2026: plan written, then revised against the reference image.
- 22 Dec 2026: plan approved. **Milestone 0 done.**
  - Checked: fmt, clippy, 4 tests. The window opens on the RTX 3050, survives resize, minimise and
    restore, and closes with no wgpu errors. A broken style file gives a clear error and a failure
    exit code.
  - Screenshot `docs/shots/m00.png` is exactly `#011a1a`, the reference's darkest background.
  - Biggest gaps to the reference: no geometry, no light, no depth or blur. All expected here.
- 22 Dec 2026: **Milestone 1 done.**
  - Checked: fmt, clippy, 17 tests. Two of them render real frames: frame 120 is pixel-identical
    across two runs, and the background survives as exactly `#011a1a`. In the window, W moves the
    camera, and resize, minimise and close work with no wgpu errors. A broken shader is reported
    with its line number. Mouse look has only been tested through its maths, not by hand.
  - Screenshot: `docs/shots/m01.png`.
  - Biggest gaps to the reference: no lighting, so faces of the cube look equally bright; no real
    shapes, only test objects; hard jagged edges, with no blur or smoothing (4x MSAA comes with the
    grass in milestone 4).
  - Left for later: textures have no mipmaps until milestone 2.
- 22 Dec 2026: **Milestone 2 done.**
  - Checked: fmt, clippy, 28 tests. While running: edits to the style, a shader and a model showed
    up live; a broken style and a broken shader were logged and the old versions kept; the panel
    draws and F1 hides it. No wgpu errors. "Save style" is covered by tests for the click and for
    the file, but has not been clicked with a real mouse.
  - Found by running it: egui 0.38 panics unless texture changes are drained. Fixed.
  - Screenshot: `docs/shots/m02.png`, with placeholder models.
  - Biggest gaps to the reference: no light pool or coloured shadows, only simple top-down shading;
    bare ground and rocks, no grass, moss or leaves; hard lantern shape with no glass or glow.
  - Known: egui warns that it prefers a non-sRGB window, so its colours are slightly off until
    milestone 6. Loading happens on the main thread, so a big model causes a short freeze.
- 22 Dec 2026: **Milestone 3 done.**
  - Checked: fmt, clippy, 35 tests. While running: edits to the sun, the light pool and the leaf
    mask showed up live; a broken shared shader file and a broken style were logged and the old
    versions kept; closed with no wgpu errors. The sliders have not been dragged with a real mouse.
  - Changed from the plan: the shadow map covers a fixed area instead of following the camera. The
    camera now looks down more steeply, closer to the reference's angle.
  - Found by running it: egui clamps values to the slider range even when nobody touches them, so
    opening the panel changed the look. Fixed, with a test.
  - Screenshot: `docs/shots/m03.png`. `tools/compare.py` compares brightness with the reference:
    median 36 (reference 48), 95th percentile 129 (166), 99th percentile 193 (199).
  - Biggest gaps to the reference: bare flat ground where dense grass should be; no moss on the
    rocks, so the lit area is tan instead of yellow-green; an empty dark background with no leafy
    frame. Milestones 4 and 5 cover all three.
  - Known: the light pool is brighter than white in places and clips until the tonemap in
    milestone 6. A shader error inside `common.wgsl` is reported with a line number past the end of
    the file that includes it.
- 22 Dec 2026: **Milestone 4 done.**
  - Checked: fmt, clippy, 45 tests. While running: edits to the sun and the scene showed up live, a
    broken grass shader and a broken style were logged and the old versions kept, closed with no
    wgpu errors. The new sliders have not been dragged with a real mouse.
  - GPU time at 1920x1080 on the RTX 3050, median of 300 frames, from `--timings`:

    | View | Shadow | Opaque | Grass | Total |
    |---|---|---|---|---|
    | Demo camera | 0.07 ms | 0.44 ms | 0.73 ms | 1.26 ms |
    | Camera down in the grass | 0.07 ms | 0.37 ms | 1.00 ms | 1.46 ms |

    The panel is not included. The budget for these passes was 6.5 ms.
  - Planted: about 142,000 blades, of which the style shows 75%. The camera sees part of them.
  - Changed from the plan: no painted paths, because the demo has none. Grass is left out
    underneath objects automatically, so rocks can move without repainting the terrain. Moss tufts
    grow on the rocks themselves, and their size follows the moss sliders.
  - Found by the tests: Blender exports only the active vertex colour layer, so the first terrain
    had no paint at all. Fixed in `placeholders.py`.
  - Screenshot: `docs/shots/m04.png`. Brightness: median 44 (reference 48), 95th percentile 149
    (166), 99th percentile 194 (199).
  - Biggest gaps to the reference: an empty dark background and no leafy frame; no flowers, so
    green is almost the only colour; everything is equally sharp, with no depth of field or bloom.
    Milestones 5 and 6 cover these.
  - Known: grass casts no shadows, as planned, and the canopy shadow on the rock has a hard
    straight edge that comes from the placeholder leaf mask.
- 22 Dec 2026: **Milestone 5 done.**
  - Checked: fmt, clippy, 48 tests. While running: edits to the sun and the scene showed up live, a
    broken foliage shader and a broken style were logged and the old versions kept, closed with no
    wgpu errors. The new sliders have not been dragged with a real mouse.
  - GPU time at 1920x1080 on the RTX 3050, median of 300 frames:

    | View | Shadow | Opaque | Foliage | Grass | Total |
    |---|---|---|---|---|---|
    | Demo camera | 0.23 ms | 0.46 ms | 0.84 ms | 0.65 ms | 2.20 ms |
    | Low, next to the front leaves | 0.22 ms | 0.33 ms | 0.64 ms | 0.69 ms | 1.91 ms |
    | Close to the leaf wall | 0.22 ms | 0.07 ms | 1.38 ms | 0.16 ms | 1.86 ms |

  - How it works: the `foliage` pass draws flowers and leaves between the opaque and grass passes.
    Any material named `foliage` or `foliage.something` uses it.
  - Changed from the plan: flowers get their colours from the glTF material, not from a texture.
    The two placeholder leaf models carry their own textures instead of sharing one.
  - The front leaves stand at fixed places in the layout. When the camera starts to follow the
    character in milestone 8, their placement needs another look.
  - Screenshot: `docs/shots/m05.png`. Brightness: median 41 (reference 48), 95th percentile 149
    (166), 99th percentile 194 (199).
  - Biggest gaps to the reference: everything is equally sharp, without depth of field; no bloom,
    grade or vignette, so light doesn't glow and the corners aren't darker; the lantern is a solid
    green shape. Milestones 6 and 7 cover these.
- 22 Dec 2026: **Milestone 6 done.**
  - Checked: fmt, clippy, 53 tests. While running: style, scene and mask edits showed up live, a
    broken composite shader and a broken style were logged and the old versions kept, the window was
    maximised and shrunk, closed with no wgpu errors. The new sliders have not been dragged with a
    real mouse.
  - GPU time at 1920x1080 on the RTX 3050, median of 250 frames (wgpu allows 4096 timestamps):

    | View | Shadow | Opaque | Foliage | Grass | DoF | Bloom | Composite | Total |
    |---|---|---|---|---|---|---|---|---|
    | Demo camera | 0.24 | 0.52 | 0.92 | 0.87 | 1.19 | 0.20 | 0.11 | 4.16 ms |
    | Low, next to the front leaves | 0.23 | 0.38 | 0.69 | 0.95 | 1.11 | 0.18 | 0.10 | 3.69 ms |

  - How it works: the scene is drawn into half floats. `src/render/post.rs` then runs `dof.wgsl`,
    `bloom.wgsl` and `composite.wgsl`. The scene file's `focus` is the point that stays sharp;
    milestone 8 replaces it with the character.
  - Changed from the plan: the grade uses exposure, contrast, saturation and a hue for shadows and
    highlights instead of lift/gamma/gain, because those sliders are easier to read. Depth of field
    writes a full-size picture before bloom, so that bloom sees the blurred highlights.
  - Known: the four samples per pixel are averaged before the tonemap, so the edge of something
    extremely bright can look jagged. Check this with the glowing markings in milestone 7.
  - The style was tuned again, because highlights are no longer cut off at white: less pool glow,
    more sun, a greener moss tip.
  - Screenshot: `docs/shots/m06.png`. Brightness: median 50 (reference 48), 95th percentile 167
    (166), 99th percentile 196 (199).
  - Biggest gaps to the reference: the lantern is a solid shape instead of glass with glowing
    markings (milestone 7); the leaf wall is an even dark green, where the reference has readable
    leaves and lit grass in the top left; the placeholder flowers and moss are simpler and less
    varied than the reference's (the user's models).
- 22 Dec 2026: **Milestone 7 done.**
  - Checked: fmt, clippy, 56 tests. While running: style, scene and mask edits showed up live, a
    broken glass shader and a broken style were logged and the old versions kept, holding F tipped
    the liquid, the window was resized, closed with no wgpu errors. The new sliders have not been
    dragged with a real mouse.
  - GPU time at 1920x1080 on the RTX 3050, median of 250 frames:

    | View | Shadow | Opaque | Foliage | Grass | Glass | DoF | Bloom | Composite | Total |
    |---|---|---|---|---|---|---|---|---|---|
    | Demo camera | 0.22 | 0.51 | 0.89 | 0.86 | 0.35 | 1.15 | 0.20 | 0.10 | 4.34 ms |

    With the lantern filling most of the picture, the glass pass takes 0.80 ms and the frame 4.18 ms.
  - How it works: the grass pass resolves to a picture without the lantern. The `glass` pass draws
    the far glass (which repaints that picture, shifted), the liquid's body, its surface, the
    markings and the near glass. The surface is the inside of the liquid's far wall, shaded as if
    it were flat, so the level can change without new geometry.
  - F and G tip the liquid for now. Milestone 8 replaces them with the character.
  - Known: only one lantern per scene has a correct liquid level. Glass and liquid cast no shadow,
    only the wooden base and cap do. Refraction can pick up something that stands in front of the
    lantern. Markings on the far side are hidden below the liquid's level.
  - Screenshot: `docs/shots/m07.png`. Brightness: median 50 (reference 48), 95th percentile 173
    (166), 99th percentile 199 (199). The markings' edges are smooth, which settles the question
    from milestone 6.
  - Biggest gaps to the reference: no creature on the rock (milestone 9); the leaf wall is an even
    dark green, where the reference has readable leaves and lit grass in the top left; flowers and
    moss are simpler and less varied (the user's models).
- 22 Dec 2026: **Milestone 8 done.**
  - Checked: fmt, clippy, 65 tests. Played in a window with scripted key messages: walked to the
    lantern, woke it with E, walked through grass, zoomed, flew with F2, edited the scene halfway
    (the character stayed where it was), broke a shader and the style (old versions kept),
    resized, closed with no wgpu errors. Turning the camera with the right mouse button is only
    tested through its maths, not by hand.
  - GPU time at 1920x1080 on the RTX 3050, median of 250 frames:

    | View | Shadow | Opaque | Foliage | Grass | Glass | DoF | Bloom | Composite | Total |
    |---|---|---|---|---|---|---|---|---|---|
    | Demo camera | 0.23 | 0.53 | 0.89 | 0.85 | 0.35 | 1.15 | 0.20 | 0.10 | 4.36 ms |

  - How it works: every solid mesh becomes a Rapier triangle mesh, or only its `col_` meshes if the
    model has any. The character is a capsule. Rapier's character controller moves it, slides it
    along walls and stops it on slopes above 52 degrees. Nothing else moves, so the physics world
    never needs stepping.
  - Camera jitter: character and camera both advance in the fixed step, and both are blended with the
    same fraction, so they can't drift apart between steps.
  - Zooming in moves the camera's aim from the whole scene to the character.
  - The placeholder creature is a seed sprite with two leaves. A mossy slab was added as a ramp,
    because the lit rock is too steep to climb back up. If you change `rock_a` or the layout, keep a
    way up; a test checks it.
  - `--awake` starts with the lantern awake. The screenshot uses it.
  - Known: walking speed, reach and capsule size are constants in code, because they are not style.
    The front leaves can cover the character when it stands right behind them. The creature
    slides instead of walking until milestone 9.
  - Screenshot: `docs/shots/m08.png`. Brightness: median 52 (reference 48), 95th percentile 169
    (166), 99th percentile 198 (199).
  - Biggest gaps to the reference: the creature is a smooth, plain shape without texture or
    animation (milestone 9 and your model); the leaf wall is an even dark green, where the
    reference has readable leaves and lit grass in the top left; flowers and moss are simpler and
    less varied (your models).
- 22 Dec 2026: **Milestone 9 done.**
  - Checked: fmt, clippy, 73 tests. Filmed in a window with scripted key messages: idle, walking
    from the front and the side, crouching and stretching at the lantern, which wakes at the moment
    of touch. Edited files and broke a shader and the style while playing (old versions kept),
    resized, closed with no wgpu errors.
  - GPU time at 1920x1080 on the RTX 3050, median of 250 frames:

    | View | Shadow | Opaque | Foliage | Grass | Glass | DoF | Bloom | Composite | Total |
    |---|---|---|---|---|---|---|---|---|---|
    | Demo camera | 0.23 | 0.53 | 0.89 | 0.85 | 0.35 | 1.16 | 0.20 | 0.10 | 4.35 ms |

  - How it works: `src/animation.rs` samples clips into poses (translation, rotation and scale per
    joint), blends poses, and turns the result into one matrix per joint. The vertex shader averages
    up to four of those matrices per vertex, in the opaque and in the shadow pass.
  - Idle and walk are blended by the speed really covered, so pushing against a rock looks like
    standing. The walk clip advances with distance instead of time, which keeps feet from sliding.
    Interact fades in and out over both, and the character stands still and turns to the lantern.
  - The loader names the problem for: vertices without weights, more than 64 bones, more than one
    skeleton, curve keyframes that were not sampled, missing clips (it lists the ones it found).
  - Known: one skeleton per scene. Feet don't adapt to slopes. The walk was only seen in still
    pictures taken while it played, so its rhythm needs your eye.
  - Screenshot: `docs/shots/m09.png`. Brightness: median 52 (reference 48), 95th percentile 169
    (166), 99th percentile 198 (199).
  - Biggest gaps to the reference: the leaf wall is an even dark green, where the reference has
    large readable leaves and lit grass in the top left; the front and sides need more and more
    varied flowers (your models); the creature is plain, without texture or a strong silhouette
    (your model).
- 22 Dec 2026: **Milestone 10 done.** It includes the two additions from `docs/ENGINE_PLAN.md`:
  separate music, ambience and effects volumes, and a version number in the save.
  - Checked: fmt, clippy, 84 tests. The zip was unpacked into a new folder with a space and an accent in
    its name and played with scripted keys: start, walk, wake the lantern, menu, close, start again,
    continue in the same place, quit. The development build was played while breaking a sound, a
    shader and the style (old versions kept). No wgpu errors.
  - Checked with the Windows output meter: each volume slider changes only its own sounds, and with
    all three at zero the output is silent. Nobody has judged by ear yet how it sounds.
  - The program needs only DLLs that belong to Windows. It has only run on this computer so far.
  - GPU time at 1920x1080 on the RTX 3050, median of 250 frames:

    | View | Shadow | Opaque | Foliage | Grass | Glass | DoF | Bloom | Composite | Total |
    |---|---|---|---|---|---|---|---|---|---|
    | Demo camera | 0.23 | 0.53 | 0.88 | 0.85 | 0.35 | 1.15 | 0.20 | 0.10 | 4.37 ms |

  - How it works: `Sim` collects cues (a step, the lantern) and `src/audio.rs` plays them, louder when
    the camera is close and on the side where they happen. Steps are tied to the walk clip. The save
    is written to a second file first and then swapped. `tools/package.ps1` links the C runtime
    into the program and collects the licences of all libraries.
  - Known: the GPU times in the F1 panel leave out the panel and the menu themselves. An idle GPU lowers its
    clock, so they can be higher than those of `--timings`. No icon, and Windows may warn about an
    unknown publisher because the program is not signed. In one of the scripted runs the lantern
    did not wake after E. It worked in the six runs after that, and I found no cause in the code.
  - Screenshot: `docs/shots/m10.png`, pixel for pixel the same as milestone 9, so the brightness and the
    three biggest gaps to the reference are unchanged.
- 22 Dec 2026: **New goal: a reusable engine.** Rules, plan and proposed design are in
  `docs/ENGINE_PLAN.md`. No engine code was written for it. Two assumptions were tried in a throwaway crate:
  prefab patches work with ron's `RawValue` but not with its `Value`, and the smallest game compiles in 28 lines.
- 22 Dec 2026: **Design approved**, with new games in their own folders, plain functions over entities, and saved games as
  patches of the components marked as saved.
- 22 Dec 2026: **Milestone 11 done.** The engine is a crate, the glade is a sample, and there is a template.
  - Checked: fmt, clippy, 92 tests, no wgpu errors. The glade's frames 0, 120 and 400 (awake) are pixel for pixel the same as
    those of the program before the split. No game name is left in `crates/engine`.
  - Played in a window with scripted keys: menu, walk, wake the lantern, F1, F2, save, continue, new game, quit. Broke
    the scene, the style, a shader and a sound while playing: each was logged and the old version kept.
  - The template has 29 lines. A copy outside the repository builds, runs and uses the same library versions. The glade was packaged
    with the general script and played from a clean folder.
  - GPU time at 1920x1080 on the RTX 3050, median of 200 frames, and CPU time per step, median of 600:

    | Game | Shadow | Opaque | Foliage | Grass | Glass | DoF | Bloom | Composite | Total | CPU step | Slowest |
    |---|---|---|---|---|---|---|---|---|---|---|---|
    | glade | 0.23 | 0.53 | 0.88 | 0.85 | 0.33 | 1.15 | 0.20 | 0.10 | 4.36 ms | 0.10 ms | 0.23 ms |
    | template | 0.03 | 0.37 | | | | 1.04 | 0.17 | 0.10 | 1.74 ms | under 0.01 ms | 0.01 ms |

  - Found by measuring: the split drew the ground before the rocks that hide it, which cost 0.16 ms. Fixed.
  - Screenshot: `docs/shots/m11.png`. The glade's look is unchanged.
- 22 Dec 2026: **Milestone 10b done.** Sounds, settings, saved games and the menu moved from the glade into the engine.
  - Checked: fmt, clippy, 102 tests (72 engine, 30 glade), no wgpu errors. The glade's frames 0, 120 and 400 (awake) are pixel for
    pixel the same as before.
  - Played in a window with scripted keys. Glade: a version 1 save became a version 2 save plus `settings.ron`, and the game went on
    at the lantern. Deleting the save kept the volumes. A damaged save was set aside. Broken `audio.ron`, sound, scene and shader
    files were logged and the old version kept. Template: sound, menu, a slider moved with the keyboard, saving.
  - Checked with the Windows output meter: each slider changes only its own channel, and with all at zero it is silent.
  - **Bug found and fixed, older than this milestone:** the window could stop drawing after its first frame. It asked for the next
    frame while drawing, and Windows can lose that request. This probably also explains milestone 10's run in which E did nothing.
  - GPU time at 1920x1080 on the RTX 3050, median of 200 frames, and CPU time per step, median of 600:

    | Game | Shadow | Opaque | Foliage | Grass | Glass | DoF | Bloom | Composite | Total | CPU step | Slowest |
    |---|---|---|---|---|---|---|---|---|---|---|---|
    | glade | 0.23 | 0.53 | 0.89 | 0.85 | 0.33 | 1.15 | 0.20 | 0.10 | 4.33 ms | 0.07 ms | 0.14 ms |
    | template | 0.03 | 0.37 | | | | 1.04 | 0.17 | 0.10 | 1.74 ms | under 0.01 ms | 0.01 ms |

  - Not judged by ear. The volume sliders moved to a settings page of their own.
- 22 Dec 2026: **Plant shop, stage 1 done: the look.** A second sample, `samples/plant_shop`. Its brief, stages and engine gaps are in
  `docs/ENGINE_PLAN.md`, its models in `samples/plant_shop/docs/MODELS.md`.
  - New in the engine: plugins `Outlines` and `Lamps`, the material `window`, and a glow for each object.
  - Checked: fmt, clippy, 107 tests (73 engine, 30 glade, 4 shop), no wgpu errors. The glade's frames 0, 120 and 400 (awake) and
    the template's picture are pixel for pixel the same as before. All three were played in a window. In the shop: turning, zooming, F1, and a
    broken style file, which was logged while the old style stayed.
  - The scene has 228 objects: 82 plants, 70 pots and 30 shrubs. **Not measured yet: 8 customers**, because the engine shows one skeleton.
  - GPU time at 1920x1080 on the RTX 3050, median of 200 frames, and CPU time per step, median of 600:

    | Game | Shadow | Shapes | Opaque | Foliage | Grass | Outlines | Glass | DoF | Bloom | Composite | Total | CPU step | Slowest |
    |---|---|---|---|---|---|---|---|---|---|---|---|---|---|
    | plant shop | 0.39 | 0.55 | 2.13 | 0.43 | | 0.46 | 0.25 | | 0.19 | 0.10 | 4.56 ms | under 0.01 ms | 0.01 ms |
    | glade | 0.23 | | 0.54 | 0.90 | 0.85 | | 0.33 | 1.16 | 0.20 | 0.10 | 4.36 ms | 0.11 ms | 0.31 ms |
    | template | 0.03 | | 0.38 | | | | | 1.05 | 0.17 | 0.10 | 1.75 ms | under 0.01 ms | 0.01 ms |

  - How outlines work: a first pass stores for each pixel which object it shows, which way the surface faces, and 1 / distance. A
    line belongs where neighbours show different objects or colours, or face different ways. For steps within one object, 1 / distance
    helps: on a flat surface it changes evenly over the picture, so the average of the left and right neighbour equals the middle. Where it
    doesn't, the surface bends or jumps.
  - How lamps work: brightness is `(1 - (d / range)^2)^2`, which is 1 at the lamp and reaches 0 smoothly at its range. Real light never
    quite reaches 0, and then every lamp would have to be added up everywhere.
  - Biggest gaps to `docs/shop_reference.webp`: (1) detail and wear: the hull and walls are clean and plain, the reference has panels, scratches and
    painted texture. (2) Light: the reference has one warm patch in a dark, cool room, here the floor is lit evenly. (3) The person is small in
    the picture and simple, the reference shows a large figure with folds and a readable face.
  - Screenshot: `docs/shots/shop1.png`.
- 22 Dec 2026: **Plant shop, stage 2 done: the playable core.** Walk, take soil, choose a seed, plant, water, watch it grow through 4
  stages, carry it to the counter and sell it. What the engine gained and what was awkward is in `docs/ENGINE_PLAN.md`.
  - Checked: fmt, clippy, 129 tests (88 engine, 30 glade, 11 shop), no wgpu errors. The glade's frames 0, 120 and 400 (awake) and the
    template's picture are pixel for pixel the same as before. One test plays a whole sale with only the mouse and keys: soil, seed, water
    for 90 seconds, sell to a customer, and the money is 30 - 4 + 14.
  - Played in a window with scripted mouse and keys: the same, with a cactus: 30, 26 after the seed, 50 after the sale. Glade and template too.
  - **Found by playing in a window:** a click was lost if the mouse left right after it, and a quick click on a panel also hit the world behind it. Both
    are fixed in the engine.
  - The scene has 246 objects, 80 of them plants for decoration. Measured with 8 customers in the queue (`--busy --frame 700`).
  - GPU time at 1920x1080 on the RTX 3050, median of 200 frames, and CPU time per step, median of 600:

    | Game | Shadow | Shapes | Opaque | Foliage | Grass | Outlines | Glass | DoF | Bloom | Composite | Total | CPU step | Slowest |
    |---|---|---|---|---|---|---|---|---|---|---|---|---|---|
    | plant shop | 0.41 | 0.57 | 2.26 | 0.44 | | 0.49 | 0.26 | | 0.19 | 0.10 | 5.00 ms | 0.02 ms | 0.09 ms |
    | glade | 0.23 | | 0.54 | 0.90 | 0.85 | | 0.33 | 1.13 | 0.19 | 0.10 | 4.32 ms | 0.08 ms | 0.22 ms |
    | template | 0.03 | | 0.38 | | | | | 1.03 | 0.17 | 0.10 | 1.73 ms | under 0.01 ms | 0.02 ms |

  - Places inside places: a matrix turns points of an object into points of the space around it. A plant's space is its pot, the pot's is a hand,
    the hand's is the person. Multiplying the matrices from the outside in gives the plant's place in the world.
  - A ray against a turned box: turn the ray the opposite way instead, so that the box's sides follow the axes. Between each pair of
    opposite sides the ray is inside for one stretch of its length. It hits the box if the three stretches overlap.
  - A*: the floor is a grid. Always go on from the square where the way so far plus the shortest way that could be left is smallest. Because that guess is
    never too high, the first way found is the shortest. Then every corner that can be skipped in a straight line is left out.
  - Biggest gaps to `docs/shop_reference.webp`: (1) detail and wear: hull, walls and floor are clean and plain. (2) Light: the reference has one warm patch
    in a dark, cool room, here the floor is lit evenly. (3) People are simple and small in the picture, without folds in their clothes.
  - Screenshot: `docs/shots/shop2.png`.
- 22 Dec 2026: **Plant shop, stage 3 done: the full loop.** Six plants with their own light and water needs, three kinds of customers who name a plant
  or give a hint, patience, prices to choose, reputation, rent, an evening summary and shop with 7 upgrades, winning at 5 stars, bankruptcy, and
  playing on after the win. What the engine gained and what was awkward is in `docs/ENGINE_PLAN.md`.
  - Checked: fmt, clippy, 142 tests (91 engine, 30 glade, 21 shop), no wgpu errors. The glade's frames 0, 120 and 400 (awake) and the
    template's picture are pixel for pixel the same as before.
  - Played by script with only the mouse and keys: a careful shopkeeper wins on day 8 and plays on, one who does nothing is bankrupt after day 2
    and starts again, and the money of every day matches the summary. Tried once with 7 other random seeds: 6 won, on days 7 to 11, and one went bankrupt on day 5.
  - Played in a window with scripted mouse and keys: a short day, the summary, buying with keys and mouse, day 2 with the new stand and a customer.
    Rules and plants were changed while it ran, and a broken plant file was reported while the old one stayed.
  - **Found by playing:** a click between the leaves of a plant hit that plant and not the pot behind it. `pick` now tests triangles.
  - Moved to stage 4: the clips `look`, `happy` and `annoyed`. Until then customers stand still while they look around.
  - GPU time at 1920x1080 on the RTX 3050, median of 200 frames, and CPU time per step, median of 600. The shop has every upgrade and 8 customers:

    | Game | Shadow | Shapes | Opaque | Foliage | Grass | Outlines | Glass | DoF | Bloom | Composite | Total | CPU step | Slowest |
    |---|---|---|---|---|---|---|---|---|---|---|---|---|---|
    | plant shop | 0.43 | 0.58 | 2.42 | 0.43 | | 0.50 | 0.27 | | 0.20 | 0.11 | 5.07 ms | 0.02 ms | 0.10 ms |
    | glade | 0.23 | | 0.54 | 0.91 | 0.85 | | 0.33 | 1.16 | 0.20 | 0.10 | 4.40 ms | 0.09 ms | 0.23 ms |
    | template | 0.03 | | 0.40 | | | | | 1.12 | 0.18 | 0.10 | 1.87 ms | under 0.01 ms | 0.01 ms |

  - A ray against a triangle: every point of the triangle's plane is a corner plus u times one side plus v times another. Setting that equal to a
    point of the ray gives three equations, one per axis, for u, v and the distance. It is a hit if u and v are not negative and add up to 1 at most.
  - Weighted random choice: lay the weights end to end on a line, throw a dart at it, and take the one it hits. With weights 5, 2 and 2 the
    first one comes 5 times out of 9.
  - Biggest gaps to `docs/shop_reference.webp`: (1) detail and wear: hull, walls and floor are clean and plain. (2) Light: the reference has one warm patch
    in a dark, cool room, here the floor is lit evenly. (3) People are small in the picture and simple, without folds in their clothes.
  - Screenshot: `docs/shots/shop3.png`.
- 22 Dec 2026: **Plant shop, stage 4 done: finished.** A tutorial on day 1, 14 placeholder sound files with quiet music, the clips `look`, `happy` and `annoyed`,
  a main menu that stops the game, volume settings, saving every evening, and a Windows package. What the engine gained and what was awkward is in
  `docs/ENGINE_PLAN.md`.
  - Checked: fmt, clippy, 147 tests (92 engine, 30 glade, 25 shop), no wgpu errors. The glade's frames 0, 120 and 400 (awake) and the
    template's picture are pixel for pixel the same as before.
  - Played by script with only the mouse and keys: somebody who does nothing but what the tutorial says makes the first sale and hears 9 different sounds.
    A shop with sold pots, new pots, a stand and a sprinkler comes back from a saved game exactly as it was, and day 2 can be played.
    The careful shopkeeper still wins and the lazy one still goes bankrupt.
  - Played in a window with scripted mouse and keys: menu, tutorial, settings, the evening, buying a shelf, quitting, `Continue`, day 2 with the shelf.
  - **Found by playing:** the tutorial promised that the usual price is always fine, but some customers pay less. The first one now never does.
  - The package (13.8 MB) was unpacked into another folder and played there. No path or name of this computer is in it.
  - Editing the scene file while playing no longer starts the day again. Only the customers leave.
  - GPU time at 1920x1080 on the RTX 3050, median of 200 frames, and CPU time per step, median of 600. The shop has every upgrade and 8 customers:

    | Game | Shadow | Shapes | Opaque | Foliage | Grass | Outlines | Glass | DoF | Bloom | Composite | Total | CPU step | Slowest |
    |---|---|---|---|---|---|---|---|---|---|---|---|---|---|
    | plant shop | 0.41 | 0.57 | 2.31 | 0.41 | | 0.48 | 0.26 | | 0.19 | 0.10 | 4.81 ms | 0.02 ms | 0.09 ms |
    | glade | 0.23 | | 0.54 | 0.91 | 0.85 | | 0.33 | 1.16 | 0.20 | 0.10 | 4.38 ms | 0.07 ms | 0.20 ms |
    | template | 0.03 | | 0.38 | | | | | 1.04 | 0.18 | 0.10 | 1.75 ms | under 0.01 ms | 0.01 ms |

  - Clips that flow into each other: in every step the pose covers the same share of what is left to the wanted pose. After n steps
    `(1 - share)^n` of the difference remains, so it starts fast and arrives softly, from any pose and in the middle of any other change.
  - The moment in a loop: a foot lands at a quarter of the clip. Count finished rounds, but let each round begin at that quarter:
    `floor(time / length - 0.25)`. In the step in which this number grows, the foot lands, no matter how long the steps are.
  - Music without a seam: every tone gets a whole number of waves in the 32 seconds, and notes that ring past the end go on at the start.
  - Biggest gaps to `docs/shop_reference.webp`: (1) detail and wear: hull, walls and floor are clean and plain. (2) Light: the reference has one warm patch
    in a dark, cool room, here the floor is lit evenly. (3) People are small in the picture and simple, without folds in their clothes.
  - Screenshot: `docs/shots/shop4.png`.
- 22 Dec 2026: **Cosy mode of the plant shop, C1 done: safe to leave.** The shop stops, saves and falls silent when another window is in front, and goes on
  exactly there. Cosy mode: 6 customers a day in any order, nobody leaves, nothing dies, no rent. Classic is unchanged apart from stopping and saving at any
  time. What the engine gained and what is missing is in `docs/ENGINE_PLAN.md`.
  - Checked: fmt, clippy, 162 tests (98 engine, 30 glade, 34 shop), no wgpu errors. The classic tests kept every assertion. The glade's frames 0, 120 and 400
    (awake) and the template's picture are pixel for pixel the same as before.
  - Played by script: two days with 263 focus changes end in the same world and the same saved game as two days without. At 192 random moments in cosy and
    classic the saved game had the same money, seeds, pots and customers after loading, with a pot in the hands too. Ten minutes without doing anything
    cost nothing.
  - In a window: 0 steps and 0 pictures while resting, 0.62% of one processor (11.7% while playing). Pictures per second: 30.1 in cosy, 60.0 in
    classic, 120.8 without a limit on a 120 Hz screen. The file is written the moment the
    focus goes. After killing the program 12 times it was at most 3.8 s old. The first click after coming back does nothing. Also tried: switching modes with
    a saved game each, the evening and `Continue` in classic, resolution, on top, a window of 640x360, the remembered place, glade and template.
  - Saving holds the game up for 1.0 ms in a full shop. With the file it took up to 3.5 ms, so the file is written on another thread now.
  - **Found while testing:** the first version of `--busy` promised 4 billion customers, and the display drew a dot for each.
  - GPU time at 1920x1080 on the RTX 3050, median of 200 frames, and CPU time per step (600) and per save (40). The shop has every upgrade and 8 customers.
    A normal shop in a window of 960x540 needs 1.96 ms:

    | Game | Shadow | Shapes | Opaque | Foliage | Grass | Outlines | Glass | DoF | Bloom | Composite | Total | CPU step | Slowest | Save |
    |---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
    | plant shop | 0.41 | 0.57 | 2.31 | 0.42 | | 0.49 | 0.26 | | 0.19 | 0.12 | 4.83 ms | 0.02 ms | 0.10 ms | 0.96 ms |
    | glade | 0.23 | | 0.54 | 0.91 | 0.85 | | 0.33 | 1.15 | 0.20 | 0.12 | 4.37 ms | 0.11 ms | 0.31 ms | 0.48 ms |
    | template | 0.03 | | 0.38 | | | | | 1.05 | 0.17 | 0.11 | 1.77 ms | under 0.01 ms | 0.01 ms | 0.04 ms |

  - An even frame limit: the next picture is due at `last due time + 1/30 s`, not at `now + 1/30 s`. Otherwise every small delay would add up, and it would
    never quite reach 30.
  - Resolution: 75% in both directions is 0.75 * 0.75 = 56% of the pixels, and 50% is only a quarter.
  - Why a game must not catch up after a pause: steps have a fixed length, so 10 minutes away would be 36,000 steps at once. The clock starts anew instead.
  - Screenshot: `docs/shots/shop_c1.png`.
- 22 Dec 2026: **Cosy mode of the plant shop, C0 done: always able to help.** Beds on the roof grow plants by themselves, and a lift brings them down in 2 s.
  Customers also take a similar plant, or leave with a promise and come back. Nobody comes in for something that there is no way to help with. The evening
  shop says what people will like tomorrow. The engine did not change. What the shop had to work around is in `docs/ENGINE_PLAN.md`.
  - Checked: fmt, clippy, 181 tests (98 engine, 30 glade, 53 shop), no wgpu errors. The old tests of both modes kept their assertions. The glade's frames 0,
    120 and 400 (awake) and the template's picture are pixel for pixel the same as before.
  - Played by script, 200 days for each case. Everybody who asked could be helped, and nobody gave up. "Longest" is from turning to somebody until they had what
    they wanted, with every failed attempt:

    | Case | Asked | Longest | From a pot | From the roof | Promise | Similar | Income per day | Per minute |
    |---|---|---|---|---|---|---|---|---|
    | cosy, pots and farm | 1424 | 9.8 s | 823 | 227 | 234 | 138 | 188 | 116 |
    | cosy, farm alone | 1385 | 8.1 s | 5 | 807 | 200 | 373 | 89 | 17 |
    | classic, pots and farm | 3900 | 6.3 s | 2036 | 653 | 805 | 405 | 489 | 119 |
    | classic, farm alone | 755 | 4.2 s | 24 | 479 | 433 | 85 | 38 | 9 |

    From the far end of the shop it takes 2.4 s with a pot or a promise, and 5.3 s with the lift.
  - Pots are worth it: a plant from a pot brings 2.5 to 2.7 times as much per minute as one from a bed, for all 6 plants.
  - Saving: two days with 213 focus changes end in the same world as two days without. At 172 random moments (21 with a plant in the lift, 24 with a pot in the
    hands, 63 with an open promise) nothing was missing after loading. In a window the program was killed with a plant in the hands and with the lift on
    its way, and the plant was there again each time.
  - **Found by the 200 days:** (1) somebody can take the plant that another person's wish was counting on. Up to 1 in 200 customers then had no way to be helped, so
    they now ask for something else. (2) In the step in which a plant came out of the lift, it was counted nowhere.
  - **Wrong in the plan:** a poor match never cost stars at the usual price. What stood in the way was that some people refused even the lowest price.
  - Resting took 0.6 to 2.7% of one processor in a longer measurement, more than the 1% that C1 aimed for. Very likely that is the open sound device.
  - GPU time at 1920x1080 on the RTX 3050, median of 200 frames, and CPU time per step (600) and per save (40). The shop has every upgrade and 8 customers:

    | Game | Shadow | Shapes | Opaque | Foliage | Grass | Outlines | Glass | DoF | Bloom | Composite | Total | CPU step | Slowest | Save |
    |---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
    | plant shop | 0.41 | 0.56 | 2.23 | 0.42 | | 0.48 | 0.26 | | 0.19 | 0.12 | 4.73 ms | 0.02 ms | 0.10 ms | 0.99 ms |
    | glade | 0.24 | | 0.55 | 0.93 | 0.86 | | 0.33 | 1.18 | 0.20 | 0.12 | 4.47 ms | 0.13 ms | 0.35 ms | 0.85 ms |
    | template | 0.03 | | 0.39 | | | | | 1.10 | 0.18 | 0.11 | 1.84 ms | under 0.01 ms | 0.01 ms | 0.03 ms |

  - Counting on something: `left = ready plants + free slips - what everybody here needs`. A new customer comes in only while `left` is above 0, so there are
    always at least as many ways to help as people. It is the same idea as not selling more tickets than seats.
  - Liked plants: with weights 3, 3, 1, 1, 1, 1 the sum is 10, so each liked plant is asked for in 3 of 10 cases.
  - The lift starts and stops softly: its height follows `3t^2 - 2t^3` instead of `t`. At both ends the slope of that curve is 0, which means no speed.
  - Screenshots: `docs/shots/shop_c0_lift.png`, `docs/shots/shop_c0_slip.png`.
- 23 Dec 2026: **Plant shop, stage 1 of the places: first person, done.** `LIFE_PLAN.md` was rewritten first, after the user's message.
  - The view from above is gone. The mouse looks, WASD walks, E or click uses what the dot is on. Hands show what they hold and move while they work.
  - The shop was fixed for eyes at 1.6 m: bars under the glass, window panes seen from both sides, a landscape outside, a grow lamp above eye height, a filled end wall.
  - Checked: fmt, clippy, 189 tests, no wgpu errors. A script plays with keys and mouse movement only: 4 x 200 days in both modes, with pots and with the farm alone.
    Everybody was helped within 11.2 s (limit 20 s). A real saved game of C0 loads, in a test and in a window.
  - The template's picture is identical. In the glade, 3, 1 and 6 pixels out of 2 million differ by 1 of 255, because the light formula has a new term.
  - In a window of 1902 x 1033: 60 pictures per second with the automatic limit, 120 without a limit, which is what the screen can show. The longest wait
    between two was 18.5 ms.
  - Times at 1080p, release build, the shop with every upgrade and 8 customers (`--busy`):

    | Game | Shadow | Shapes | Opaque | Foliage | Grass | Outlines | Glass | DoF | Bloom | Composite | Total | CPU step | Slowest | Save |
    |---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
    | plant shop | 0.41 | 0.42 | 1.64 | 0.19 | | 0.45 | 0.16 | | 0.19 | 0.12 | 3.64 ms | 0.05 ms | 0.23 ms | 1.22 ms |
    | glade | 0.23 | | 0.54 | 0.91 | 0.85 | | 0.33 | 1.16 | 0.20 | 0.12 | 4.39 ms | 0.11 ms | 0.27 ms | 0.53 ms |
    | template | 0.03 | | 0.38 | | | | | 1.05 | 0.18 | 0.11 | 1.77 ms | under 0.01 ms | 0.04 ms | 0.02 ms |

  - Looking: the mouse changes two angles, one around the vertical axis and one up and down. The second stops before 90 degrees, or the view would tip over.
  - Sliding along a wall: what is left of a step is the part of the movement along the wall. For a wall with the direction `n` that is `v - (v . n) n`.
  - Field of view: the setting is the width of the view. The camera needs the height: `2 atan(tan(width / 2) * 9 / 16)`.
  - Finding what the dot is on: a ray is first tested against a box around each object, then against boxes around groups of 24 triangles. Only where it hits
    a box do the triangles count. It stops when the next box is further away than the best hit. That made it about 15 times faster.
  - A rotation can be written in two ways, `q` and `-q`. A saved game changed by being loaded, until people who don't turn kept their numbers.
  - Screenshots: `docs/shots/shop_l1_shop.png`, `docs/shots/shop_l1_sale.png`.
- 23 Dec 2026: **Plant shop, stage 2 of the places: day and night, done.**
  - A clock, a sign that opens and closes the shop, free evenings, and a bunk that leads to the next morning. The sky, the sun and all colours change with the hour.
  - Checked: fmt, clippy, 200 tests, no wgpu errors. A script played 112 cosy and 400 classic days, each from the sign to the bunk. Everybody was
    helped within 7.8 s (limit 20 s) and no day got stuck. Three real saved games of older versions load and go on.
  - The template's picture is identical, and the glade differs in as few pixels as after stage 1.
  - The frame rate in a window is still open: the computer was locked, and then Windows draws only 3 pictures per second. One picture takes the
    graphics card 3.7 ms at the most, and 16.6 ms would be enough for 60 per second.
  - Times at 1080p, release build. "Dusk" is the shop with every upgrade, 8 customers and all lamps on:

    | Game | Shadow | Shapes | Opaque | Sky | Foliage | Grass | Outlines | Glass | DoF | Bloom | Composite | Total | CPU step | Slowest | Save |
    |---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
    | plant shop, morning | 0.29 | 0.42 | 1.62 | 0.03 | 0.16 | | 0.45 | 0.16 | | 0.19 | 0.12 | 3.51 ms | 0.04 ms | 0.19 ms | 0.98 ms |
    | plant shop, dusk | 0.19 | 0.42 | 1.84 | 0.04 | 0.18 | | 0.46 | 0.17 | | 0.19 | 0.12 | 3.67 ms | 0.07 ms | 0.23 ms | 1.94 ms |
    | glade | 0.23 | | 0.54 | | 0.90 | 0.85 | | 0.33 | 1.15 | 0.20 | 0.12 | 4.36 ms | 0.08 ms | 0.32 ms | 0.39 ms |
    | template | 0.03 | | 0.38 | | | | | | 1.04 | 0.17 | 0.11 | 1.76 ms | under 0.01 ms | 0.01 ms | 0.02 ms |

  - Blending two looks: `t = (now - earlier) / (later - earlier)`, and each number becomes `a + (b - a) t`. After the last look of the day comes the first one
    again, so 24 hours are added to it. Angles go the short way round.
  - The sky's colour depends on how high you look: `1 - (1 - height)^curve`. With a large curve it changes quickly at the horizon and hardly above.
  - Stars: a cube around the viewer has a grid on each side. A formula makes a number that looks random out of each cell, and only cells above 0.72 get a star.
  - Clouds are drawn on a flat ceiling far up: `direction.xz / direction.y` is the point where you look through it. That is why they get smaller and closer
    together towards the horizon.
  - Screenshots: `docs/shots/shop_l2_golden.png`, `docs/shots/shop_l2_night.png`.
- 23 Dec 2026: **Plant shop, part A of FEEDBACK.md: real plants, and a roof to walk on, done.**
  - All 48 potted plants of the shop can be carried and sold. A lift takes the player to a deck with beds, where everything is done by hand.
  - The engine got `Lifts`, solid shapes that move, and a fix in `pick`: a click shape larger than its model did nothing where it stuck out.
  - Checked: fmt, clippy, 206 tests (108 engine, 30 glade, 68 shop), no wgpu errors. All three samples ran in a window, and the packaged shop too (15.1 MB). The
    template's picture is identical, and the glade differs in as few pixels as after stage 1.
  - Played by script with keys and mouse movement, 112 cosy and 400 classic days. Nobody gave up. "Longest" is until somebody had what they wanted:

    | Case | Asked | Longest | With the lift | Income per day |
    |---|---|---|---|---|
    | cosy, pots and farm | 1250 | 5.0 s | 27.2 s | 757 |
    | cosy, farm alone | 1089 | 6.1 s | 27.1 s | 341 |
    | classic, pots and farm | 3584 | 6.6 s | 28.0 s | 456 |
    | classic, farm alone | 2338 | 6.4 s | 27.1 s | 204 |

  - The frame rate in a window is still open, as in stage 2: the computer was locked during both.
  - Times at 1080p, release build, the shop with every upgrade and 8 customers. "Roof" looks from the lift over the glass roof:

    | Game | Shadow | Shapes | Opaque | Sky | Foliage | Grass | Outlines | Glass | DoF | Bloom | Composite | Total | CPU step | Slowest | Save |
    |---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
    | plant shop, morning | 0.32 | 0.43 | 1.67 | 0.03 | 0.18 | | 0.45 | 0.16 | | 0.19 | 0.12 | 3.63 ms | 0.12 ms | 0.33 ms | 2.10 ms |
    | plant shop, dusk | 0.23 | 0.44 | 2.01 | 0.04 | 0.19 | | 0.45 | 0.17 | | 0.20 | 0.12 | 3.90 ms | 0.12 ms | 0.61 ms | 2.05 ms |
    | plant shop, roof | 0.33 | 0.26 | 0.84 | 0.05 | 0.12 | | 0.46 | 0.19 | | 0.20 | 0.12 | 2.64 ms | 0.07 ms | 0.29 ms | 1.27 ms |
    | glade | 0.23 | | 0.54 | | 0.90 | 0.85 | | 0.33 | 1.15 | 0.20 | 0.12 | 4.37 ms | 0.12 ms | 0.33 ms | 0.58 ms |
    | template | 0.03 | | 0.38 | | | | | | 1.04 | 0.17 | 0.11 | 1.76 ms | under 0.01 ms | 0.01 ms | 0.02 ms |

  - The ride: `t` goes evenly from 0 to 1, and the height follows `t * t * (3 - 2t)`. That curve is flat at both ends, so the lift starts and stops gently.
  - Whoever stands inside gets the same small step as the floor in every update. Putting them on the floor instead would take away their own walking.
  - Screenshots: `docs/shots/shop_lA_roof.png`, `docs/shots/shop_lA_shelf.png`.
- 23 Dec 2026: **Plant shop, part B of FEEDBACK.md: sky, weather and a first simple city, done.**
  - Clouds that cast shadows, five kinds of weather, rain that runs down the glass and waters the roof farm, and a city, a giant tree and the ocean around
    the shop. Settings turn clouds and weather down.
  - The engine got the plugin `ShowWeather`, `Glow` that vanishes when it is off, loops that a game turns up and down, and a settings page that scrolls.
  - Checked: fmt, clippy, 215 tests (113 engine, 30 glade, 72 shop), no wgpu errors. All three samples ran in a window, and the packaged shop too (18.4 MB).
    In the template 6 pixels out of 2 million differ, in the glade 3, 8 and 20, by 1 or 2 of 255 at most, because fog is
    calculated in another place now.
  - An old saved game from part A loads in a window and goes on.
  - Played by script with keys and mouse movement, 112 cosy and 400 classic days with changing weather:

    | Case | Asked | Longest | With the lift | Gave up | Income per day |
    |---|---|---|---|---|---|
    | cosy, pots and farm | 1249 | 5.0 s | 27.2 s | 0 | 755 |
    | cosy, farm alone | 1104 | 6.4 s | 26.6 s | 0 | 348 |
    | classic, pots and farm | 3599 | 6.6 s | 27.9 s | 0 | 460 |
    | classic, farm alone | 2336 | 6.4 s | 27.1 s | 0 | 206 |

  - In a window of 1902 x 1033 with fine weather: 60 pictures per second with the automatic limit, the longest wait 17.3 ms. Without a limit 120, which is
    what the screen can show. That also closes the open point of stage 2 and part A.
  - Times at 1080p, release build, the shop with every upgrade and 8 customers:

    | Game | Shadow | Cover | Shapes | Opaque | Sky | Foliage | Grass | Outlines | Glass | Rain | DoF | Bloom | Composite | Total | CPU step | Slowest | Save |
    |---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
    | plant shop, morning | 0.33 | | 0.47 | 2.02 | 0.04 | 0.19 | | 0.49 | 0.07 | 0.12 | | 0.19 | 0.11 | 4.11 ms | 0.07 ms | 0.23 ms | 1.32 ms |
    | plant shop, rain | 0.33 | 0.12 | 0.46 | 3.12 | 0.04 | 0.22 | | 0.49 | 0.08 | 0.14 | | 0.19 | 0.11 | 5.85 ms | 0.08 ms | 0.29 ms | 1.75 ms |
    | plant shop, dusk | 0.24 | | 0.47 | 2.47 | 0.05 | 0.22 | | 0.49 | 0.07 | 0.12 | | 0.19 | 0.11 | 4.52 ms | 0.07 ms | 0.25 ms | 1.38 ms |
    | plant shop, roof | 0.33 | | 0.30 | 1.03 | 0.06 | 0.12 | | 0.47 | 0.09 | 0.11 | | 0.19 | 0.11 | 2.89 ms | 0.06 ms | 0.19 ms | 1.35 ms |
    | plant shop, roof in the rain | 0.33 | 0.12 | 0.30 | 1.43 | 0.06 | 0.15 | | 0.47 | 0.09 | 0.18 | | 0.19 | 0.11 | 3.51 ms | 0.06 ms | 0.23 ms | 1.50 ms |
    | glade | 0.22 | | | 0.54 | | 0.90 | 0.85 | | 0.33 | | 1.14 | 0.19 | 0.12 | 4.36 ms | 0.07 ms | 0.28 ms | 0.35 ms |
    | template | 0.03 | | | 0.38 | | | | | | | 1.04 | 0.18 | 0.11 | 1.77 ms | under 0.01 ms | 0.01 ms | 0.02 ms |

  - Shadow of a cloud: from a point on the ground, walk along the sun's direction `s` until the height of the clouds `h`. That is at
    `p + s (h - p.y) / s.y`. If a cloud is drawn there, the point is in its shade.
  - Rain without a list of drops: each drop has a place in a box around the camera, and `fract(place - camera)` puts it back in on the other side when it
    leaves the box. So a few thousand drops look like rain everywhere.
  - What the rain reaches: one picture of the distances seen from straight above. A point that is deeper than the picture says has something over it.
  - Drops on glass: `floor` cuts the pane into cells, a formula makes a number that looks random out of each cell, and that says if and where there is one.
  - Mist: the share of light that comes through is `exp(-thickness * distance)`. Twice as far away, that share is squared.
  - Screenshots: `docs/shots/shop_lB_city.png`, `docs/shots/shop_lB_rain.png`, `docs/shots/shop_lB_night.png`.
