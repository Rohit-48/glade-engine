# Start a new game

1. Copy this folder to a place of its own, for example `C:\dev\my_game`.
2. In `Cargo.toml`, change `name`, write the full path to the engine, and remove the `#` signs at the
   end of the file.
3. Copy the engine's `Cargo.lock` next to your `Cargo.toml`. It pins every library to the version the
   engine was tested with.
4. `cargo run`

You should see a turning cube. Space turns it the other way, and Esc opens the menu. Then change
things while it runs:

- `assets/scenes/start.ron` says what the things in the scene are. Saving it reloads the scene.
- `assets/models/` has the models. `layout.glb` says where things are: one empty per object, named
  like its prefab. `blender/start.py` makes the placeholders.
- `assets/audio.ron` lists the sounds. The game plays one with `ctx.play("turn", place)`, or with
  `None` as the place for music. Each channel in the list gets a slider in the menu's settings.
- F1 opens a panel with the look of the game. Its "Save style" button writes `assets/style.ron`.
- F2 flies around: WASD, Q and E, right mouse button to look.

`src/main.rs` is the whole game. `step` runs 60 times per second. Add your own components next to
`Spin`, register them in `main`, and give them to things in the scene file.

The game is saved when you close it. `main` marks what belongs in a saved game with `.saves::<Spin>()`,
and only what differs from the scene file is written. Saved games, settings and the log are in
`%APPDATA%\<name of your game>`; the name is the one in `App::new`.

For tests without a window: `cargo run -- --shot out.png --frame 60` and `cargo run -- --timings`.

To give the game to others: `powershell -ExecutionPolicy Bypass -File <engine>\tools\package.ps1 .`
