# Glade

Small Rust 3D engine plus one demo scene. PLAN.md holds the design, milestones and style targets.
`docs/reference.png` is the look to match in mood and style, never to copy.

## Commands
The project lives at `C:\dev\glade` and builds with the Windows toolchain. From WSL, call
`/mnt/c/Users/Rohit/.cargo/bin/cargo.exe` with the repo as the working directory.

- `cargo run`
- `cargo fmt --check`
- `cargo clippy --all-targets -- -D warnings`
- `cargo test`

## Rules
- Build only what the demo scene uses. No editor, no backend abstraction, no custom physics.
- wgpu stays at 30 (egui-wgpu needs it), kira at exactly 0.12.5 (0.12.6 uses glam 0.34).
- Read the pinned crate's source or docs.rs before using an API. Do not trust memory.
- Style values live in `assets/style.ron`, never in code. Hex colours convert to linear on load.
- Lighting is linear HDR. Tonemap once, at the end.
- Any wgpu error is a bug. They are logged and make the program exit with a failure code.
- 1 unit = one creature length, +Y up, right-handed.

## Finishing a milestone
fmt, clippy and tests pass, no wgpu errors, screenshot opened and compared with the reference
(3 biggest gaps listed), GPU time per pass from milestone 4 on, PLAN.md updated, commit, then stop
for review.
