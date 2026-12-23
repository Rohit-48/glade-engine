# Glade Engine

A small 3D game engine in Rust for making many small and medium games, with two sample games that use it.
Every game chooses its own look, and switches on only the parts that it needs.

![A walk through the plant shop](docs/media/walk.webp)

*The plant shop, one of the sample games, drawn live by the engine. [Watch in full quality](docs/media/walk.mp4)*

## The plant shop

A calm game about a plant shop in a parked spacecraft. You grow plants with your own hands, find out what
your customers want, and look after a small farm on the roof. It is still being made.

**Fill a pot, plant a seed, water it**

![Planting a seed and watering it](docs/media/work.webp)

**A whole day, from morning to night**

![The light in the shop changes from morning to night](docs/media/day.webp)

**Rain on the roof farm**

![Rain falls on the roof farm](docs/media/rain.webp)

| | |
|---|---|
| ![Two customers at the counter](docs/media/customers.jpg) | ![The city in the evening sun](docs/media/city.jpg) |
| Customers wait at the counter | The city in the evening |
| ![Plants on a shelf](docs/media/shelf.jpg) | ![The city at night](docs/media/night.jpg) |
| Plants that are ready to sell | The same city at night |

## The glade

The first sample is a small, quiet scene with a very different look: soft painted light, thick grass and glass.
A little creature walks to a lantern and wakes it.

![The creature wakes the lantern](docs/media/glade.webp)

The clips in full quality: [shop](docs/media/walk.mp4), [planting](docs/media/work.mp4), [day](docs/media/day.mp4),
[rain](docs/media/rain.mp4), [glade](docs/media/glade.mp4).

## What the engine can do

- **Looks:** painted light with colour ramps, ink outlines, shadows, fog, glow, blur, lamps, glass and grass that moves in the wind
- **Day and weather:** a sun, moon and stars that follow the clock, clouds with shadows, rain, wet ground and mist
- **Movement:** first person walking, physics, lifts, characters with skeletons and blended animations
- **Games:** scenes in text files, saved games, menus, settings, sounds and music
- **Making things:** models come from Blender. Models, scenes, shaders and colours reload while the game runs
- **Testing:** games can run without a window, play themselves, and take pictures that are the same every time

It is built on [wgpu](https://wgpu.rs), [Rapier](https://rapier.rs), [kira](https://github.com/tesselode/kira),
[egui](https://github.com/emilk/egui) and [hecs](https://github.com/Ralith/hecs).

## Try it

You need Windows 10 or 11, a graphics card with Vulkan, and [Rust](https://rustup.rs). The first build takes a few minutes.

```bash
git clone https://github.com/Rohit-48/glade-engine.git
cd glade-engine
cargo run --release -p plant_shop
```

| Command | What it starts |
|---|---|
| `cargo run --release -p plant_shop` | The plant shop |
| `cargo run --release -p glade` | The glade |
| `cargo run --release -p my_game` | The template: a turning cube, the smallest game |

**Keys in the plant shop**

| Key | What it does |
|---|---|
| Mouse, W A S D | Look around and walk |
| E or click | Use what the dot is on |
| Q | Put away what you hold, or close a list |
| T | Skip the tutorial |
| Esc | Menu and settings |

**Keys in the glade:** W A S D walks, E wakes the lantern, the right mouse button turns the view, and the wheel zooms.

In every game, F1 opens a panel where you can change the look while it runs, and F2 lets you fly around.

## Start your own game

Copy the [`template`](template) folder and follow its [short guide](template/README.md). A whole game can be this small:

```rust
use engine::prelude::*;

struct MyGame;

#[derive(Clone, Default, Serialize, Deserialize)]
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

## How fast it is

Time that the graphics card needs for one picture at 1920 × 1080, on a laptop with an RTX 3050. For 60 pictures per second,
it may take up to 16.6 ms.

| Scene | Time |
|---|---|
| Plant shop, morning | 4.1 ms |
| Plant shop in the rain | 5.9 ms |
| Glade | 4.4 ms |
| Template | 1.8 ms |

## What is where

| Folder | What is in it |
|---|---|
| [`crates/engine`](crates/engine) | The engine and its shaders |
| [`samples/plant_shop`](samples/plant_shop) | The plant shop |
| [`samples/glade`](samples/glade) | The glade |
| [`template`](template) | The start of a new game |
| [`docs/ENGINE_PLAN.md`](docs/ENGINE_PLAN.md) | How the engine is designed, and what comes next |
| [`PLAN.md`](PLAN.md) | The diary: what was built, measured and learned |
