# Glade

A reusable 3D engine in Rust for many small and medium games. The glade is its first sample game, marble and
ruins follow. `docs/ENGINE_PLAN.md` holds the rules, design and milestones from 11 on, and wins over `PLAN.md`, which
holds milestones 0 to 10, the glade's style targets and the log.
`docs/reference.png` is the target of the glade sample only: match its mood and style, never copy it.

**Today everything is still one crate written for the glade.** Milestone 11 splits it. The rules under
"Glade and rendering" describe the code as it is now.

## Commands
The project lives at `C:\dev\glade` and builds with the Windows toolchain. From WSL, call
`/mnt/c/Users/Rohit/.cargo/bin/cargo.exe` with the repo as the working directory.

- `cargo run` (WASD walks, E wakes the lantern, right mouse drag turns, wheel zooms, Esc menu, F1 panel, F2 flies
  with WASD and Q/E)
- `cargo run -- --scene demo --frame 120 --shot out.png`
- `--awake` starts with the lantern awake
- `cargo run -- --timings` prints the median GPU time per pass
- `powershell.exe -ExecutionPolicy Bypass -File tools/package.ps1` builds the zip for other computers in `target/dist`
- `cargo fmt --check`
- `cargo clippy --all-targets -- -D warnings`
- `cargo test`
- `python3 tools/compare.py out.png` compares brightness with the reference

Placeholder sounds: `python3 tools/placeholder_sounds.py`. Placeholder models and leaf mask: run Blender with `-b --factory-startup -P blender/placeholders.py`. It never
overwrites a file, because the user replaces placeholders with finished models.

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

## Glade and rendering
- wgpu stays at 30 (egui-wgpu needs it), kira at exactly 0.12.5 (0.12.6 uses glam 0.34).
- wgpu clip space is DirectX-style: use `glam::camera::rh::proj::directx`. Depth is reversed
  (near 1, far 0): clear to 0, compare with `Greater`.
- Read the pinned crate's source or docs.rs before using an API. Do not trust memory.
- Style values live in `assets/style.ron`, never in code. Each one gets a slider in `render/ui.rs`.
  The F1 panel rewrites that file, so document values in `src/style.rs`. Hex colours convert to linear on load.
- Scene shaders start with `#include "common.wgsl"`. Its `Frame` must match `FrameUniform` in
  `src/render/frame.rs`. Where light falls is in the scene file, how it looks is in the style.
- `kept_share` and `SHRINK` in `src/render/grass.rs` must match `grass.wgsl`, and `Blade` in
  `src/grass.rs` must match the shader's `Blade`.
- Material names in the glTF choose the shading: `terrain`, `moss_rock`, `foliage`, `glass`, `liquid`, `glow`, otherwise the
  plain ramp. A suffix after a dot is ignored.
- Models are solid as drawn, unless they contain meshes named `col_...`, which are never drawn. Prefabs with a
  `role` in the scene file are the character and the lantern.
- `MAX_JOINTS` in `src/animation.rs` and `Influence` in `src/assets/gltf.rs` must match `common.wgsl`. The
  character's model needs clips `idle`, `walk` and `interact` if it has a skeleton.
- WGSL entry points can't call each other. Put shared code in a plain function.
- Sounds are cues that `Sim` collects and `src/audio.rs` plays. A computer without a sound device must still work.
- The save, settings and the packaged game's log are in `%APPDATA%\Glade`. Live tests set their own `APPDATA`, so
  they never touch the user's game.
- The packaged game finds `assets/` next to the exe. Never write a path of this computer into the program.
- A new pass also goes into `PASSES` in `src/render/timing.rs`.
- Lighting is linear HDR. Tonemap once, at the end, in `composite.wgsl`. `Post` in `post.wgsl` must
  match `PostUniform` in `src/render/post.rs`.
- Everything in `assets/` reloads while running. A failed reload logs and keeps the old version.
- Test the window as well as headless mode: the panel only exists there.
- Any wgpu error is a bug. They are logged and make the program exit with a failure code.
- 1 unit = one creature length, +Y up, right-handed.

## Finishing a milestone
From 11 on:
- `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass, no wgpu errors.
- Every sample still runs, checked in a window and by screenshot.
- GPU time per pass and CPU time per step for each sample. Each frame stays under 16.6 ms at 1080p.
- List what the samples had to work around. Gaps to the reference only when the glade's look changed.
- Update the plan, commit, then stop for review.
