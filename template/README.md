# Start a new game

1. Copy this folder to a place of its own, for example `C:\dev\my_game`.
2. In `Cargo.toml`, change `name`, write the full path to the engine, and remove the `#` signs at the
   end of the file.
3. Copy the engine's `Cargo.lock` next to your `Cargo.toml`. It pins every library to the version the
   engine was tested with.
4. `cargo run`

You should see a turning cube. Then change things while it runs:

- `assets/scenes/start.ron` says what the things in the scene are. Saving it reloads the scene.
- `assets/models/` has the models. `layout.glb` says where things are: one empty per object, named
  like its prefab. `blender/start.py` makes the placeholders.
- F1 opens a panel with the look of the game. Its "Save style" button writes `assets/style.ron`.
- F2 flies around: WASD, Q and E, right mouse button to look.

`src/main.rs` is the whole game. `step` runs 60 times per second. Add your own components next to
`Spin`, register them in `main`, and give them to things in the scene file.

For tests without a window: `cargo run -- --shot out.png --frame 60` and `cargo run -- --timings`.

To give the game to others: `powershell -ExecutionPolicy Bypass -File <engine>\tools\package.ps1 .`
