//! A plant shop inside a parked spacecraft: grow plants, and sell them to whoever comes in.

// The packaged game opens no console next to its window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod camera;
mod customers;
mod data;
mod day;
mod hands;
mod panels;
mod people;
#[cfg(test)]
mod pictures;
#[cfg(test)]
mod play;
mod pots;
mod ui;

use std::collections::{BTreeMap, BTreeSet};

use anyhow::Context as _;
use engine::{Hidden, Start, paths::Paths, pick::pick, prelude::*};

use camera::{ShopCamera, View};
use customers::{Browse, Customer, Entrance, Inside, Line, Queue, Today};
use data::{Adds, Data};
use day::{ForSale, Ledger, Phase};
use hands::{Hands, Plan, Usable, What};
use panels::Open;
use people::{BODY, Person, Slide};
use pots::{GrowLamp, Pot, Spot, Sprinkler};

const SCENE: &str = "shop";
/// Opposite corners of the floor that people can walk on.
const FLOOR: (Vec3, Vec3) = (Vec3::new(-5.4, 0.0, -2.8), Vec3::new(5.4, 0.0, 2.8));
/// How far away things can be for the E key.
const REACH: f32 = 1.5;
/// How long a message stays, in seconds.
const NOTICE: f32 = 2.5;

/// Marks the shopkeeper.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Keeper {}

struct PlantShop {
    data: Data,
    view: View,
    paths: Paths,
    keeper: Entity,
    day: u32,
    /// Seconds since the shop has opened.
    time: f32,
    phase: Phase,
    ledger: Ledger,
    money: i32,
    /// Reputation.
    stars: f32,
    /// They had all the stars once.
    reached_goal: bool,
    has_won: bool,
    /// Seeds in the cabinet, by `Plant::id`.
    seeds: BTreeMap<String, u32>,
    /// Upgrades that were bought, by their id.
    owned: BTreeSet<String>,
    /// Something new stands in the shop since the last step.
    rebuilt: bool,
    hands: Hands,
    /// What the keeper is on the way to.
    plan: Option<Plan>,
    line: Line,
    /// What the mouse is on.
    hovered: Option<Entity>,
    open: Option<Open>,
    /// The entry of the open list that Enter chooses.
    selected: usize,
    /// The one that was clicked in the last picture.
    clicked: Option<usize>,
    /// A message and the seconds left to read it.
    notice: Option<(String, f32)>,
}

impl PlantShop {
    fn new(world: &mut World, ctx: &mut Context) -> Result<Self> {
        let keeper = world.query::<(Entity, &Keeper, &Transform)>();
        let mut keeper = keeper;
        let (keeper, _, place) = keeper.iter().next().context("the layout has no keeper")?;
        let paths = paths(ctx, place.position);
        let limits = world.query::<&ShopCamera>().iter().next().cloned();
        let counter = world
            .query::<(&Usable, &Transform)>()
            .iter()
            .find(|(usable, _)| usable.what == What::Counter)
            .map(|(_, place)| place.position);
        let data = Data::load()?;
        Ok(Self {
            view: View::new(ctx.camera, ctx.focus, limits.unwrap_or_default()),
            line: Line::new(
                world,
                counter.unwrap_or_default(),
                data.rules.first_customer,
            )?,
            day: 1,
            time: 0.0,
            phase: Phase::Open,
            ledger: Ledger {
                stars_before: data.rules.start_reputation,
                ..Default::default()
            },
            money: data.rules.start_money,
            stars: data.rules.start_reputation,
            reached_goal: false,
            has_won: false,
            seeds: data.rules.start_seeds.clone(),
            owned: BTreeSet::new(),
            rebuilt: false,
            paths,
            keeper,
            hands: Hands::Empty,
            plan: None,
            hovered: None,
            open: None,
            selected: 0,
            clicked: None,
            notice: None,
            data,
        })
    }

    fn say(&mut self, notice: String) {
        if !notice.is_empty() {
            self.notice = Some((notice, NOTICE));
        }
    }

    fn step(&mut self, world: &mut World, ctx: &mut Context) {
        if ctx.asset_changed("data") {
            match Data::load() {
                Ok(data) => self.data = data,
                Err(error) => log::error!("{error:#}"),
            }
        }
        if std::mem::take(&mut self.rebuilt)
            && let Ok(start) = world.get::<&Start>(self.keeper)
        {
            self.paths = paths(ctx, start.0.position);
        }
        self.choose(world, ctx);
        match self.phase {
            Phase::Open => self.run(world, ctx),
            // The evening stands still.
            _ => {
                self.hovered = None;
                ctx.input.take_click();
            }
        }
        people::step(world, ctx.dt());
        people::open_doors(world);
        pots::show(world, ctx);
        self.mark(world);
        if let Some((_, left)) = &mut self.notice {
            *left -= ctx.dt();
            if *left <= 0.0 {
                self.notice = None;
            }
        }
        ctx.camera = self.view.step(&mut ctx.input);
    }

    /// One step of a day.
    fn run(&mut self, world: &mut World, ctx: &mut Context) {
        self.control(world, ctx);
        self.work(world, ctx);
        let today = Today {
            day: self.day,
            is_open: self.left() > 0.0,
            fame: self.stars / self.data.rules.goal,
        };
        let gone = self.line.step(world, ctx, &self.data, &self.paths, &today);
        if gone > 0 {
            self.ledger.lost += gone;
            self.add_stars(self.data.rules.reputation.left * gone as f32);
        }
        pots::grow(world, &self.data, ctx.dt());
        self.time += ctx.dt();
        let is_empty = world.query_mut::<&Customer>().into_iter().next().is_none();
        if !today.is_open && is_empty {
            self.end_day();
        }
    }

    /// Mouse and keys.
    fn control(&mut self, world: &mut World, ctx: &mut Context) {
        if ctx.input.take_press(KeyCode::KeyQ) {
            self.put_away(world, ctx);
        }

        let ray = ctx.pointer_ray();
        self.hovered = ray.and_then(|ray| {
            let hit = pick(world, &ray, |entity| self.target(world, entity).is_some());
            self.target(world, hit?.0)
        });
        let click = ctx.input.take_click();
        let use_key = ctx.input.take_press(KeyCode::KeyE);
        let target = match self.hovered {
            None if use_key => self.nearest(world),
            hovered => hovered,
        };
        if let Some(target) = target.filter(|_| click || use_key) {
            self.close();
            match self.action(world, target) {
                Ok(_) => self.go_and_use(world, target),
                Err(reason) => self.say(reason),
            }
        } else if let Some(floor) = ray.and_then(|ray| ray.at_height(0.0))
            && click
            && self
                .paths
                .nearest(floor)
                .is_some_and(|p| p.distance(floor) < 1.0)
        {
            self.stop();
            if let Ok((person, place)) =
                world.query_one_mut::<(&mut Person, &Transform)>(self.keeper)
            {
                person.go(&self.paths, place.position, floor);
            }
        }
        self.steer(world, ctx);
    }

    fn stop(&mut self) {
        self.plan = None;
        self.close();
    }

    /// Walks with the keys, seen from the camera.
    fn steer(&mut self, world: &mut World, ctx: &Context) {
        let sideways = ctx.input.axis(KeyCode::KeyA, KeyCode::KeyD);
        let onwards = ctx.input.axis(KeyCode::KeyS, KeyCode::KeyW);
        let ahead = ctx.camera.forward().with_y(0.0).normalize_or_zero();
        let wanted = ahead * onwards + ahead.cross(Vec3::Y) * sideways;
        if wanted == Vec3::ZERO {
            return;
        }
        self.stop();
        let Ok((person, place)) = world.query_one_mut::<(&mut Person, &mut Transform)>(self.keeper)
        else {
            return;
        };
        person.stop();
        let movement = wanted.normalize() * person.speed * ctx.dt();
        // The floor is level, so there is no need to fall.
        let walked = ctx.physics().walk(&BODY, place.position, movement);
        let feet = walked.feet.with_y(place.position.y);
        person.steered = feet - place.position;
        place.position = feet;
    }

    /// The thing that somebody means who points at `entity`: a plant stands for its pot. None if it
    /// can't be used at all, such as what is in the keeper's hands.
    fn target(&self, world: &World, entity: Entity) -> Option<Entity> {
        let parent = world.get::<&ChildOf>(entity).ok().map(|child| child.parent);
        let target = match parent {
            Some(parent) if world.satisfies::<&Pot>(parent) => parent,
            Some(_) => return None,
            None => entity,
        };
        // Only those in the queue want something.
        if let Ok(customer) = world.get::<&Customer>(target) {
            customer.place()?;
        }
        // A hidden spot is only a place on the table.
        let hidden = world.get::<&Hidden>(target).is_ok_and(|hidden| hidden.0);
        let usable = world.satisfies::<&Usable>(target) && !world.satisfies::<&ChildOf>(target);
        (usable && !hidden).then_some(target)
    }

    /// The nearest thing that can be used right now.
    fn nearest(&self, world: &World) -> Option<Entity> {
        let keeper = world.get::<&Transform>(self.keeper).ok()?.position;
        world
            .query::<(Entity, &Usable, &Transform)>()
            .iter()
            .map(|(entity, _, place)| (entity, place.position.with_y(0.0).distance(keeper)))
            .filter(|(entity, distance)| {
                *distance < REACH
                    && self.target(world, *entity).is_some()
                    && self.action(world, *entity).is_ok()
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(entity, _)| entity)
    }

    /// Shows what the mouse is on, and where a carried pot can go.
    fn mark(&self, world: &mut World) {
        for highlight in world.query_mut::<&mut Highlight>() {
            highlight.0 = false;
        }
        if let Some(target) = self.hovered {
            let mut all = vec![target];
            for (entity, child) in world.query_mut::<(Entity, &ChildOf)>() {
                if child.parent == target {
                    all.push(entity);
                }
            }
            for entity in all {
                let _ = world.insert_one(entity, Highlight(true));
            }
        }
        let free: Vec<_> = match self.hands {
            Hands::Pot(_) => pots::free_spots(world)
                .into_iter()
                .map(|(e, _)| e)
                .collect(),
            _ => Vec::new(),
        };
        for (entity, _, hidden) in world.query_mut::<(Entity, &Spot, &mut Hidden)>() {
            hidden.0 = !free.contains(&entity);
        }
    }
}

/// Where people can walk. It has to be found again when something new stands in the way.
fn paths(ctx: &Context, inside: Vec3) -> Paths {
    Paths::new(ctx.physics(), &BODY, FLOOR, 0.1, inside)
}

/// The shop, once its scene has loaded.
#[derive(Default)]
struct Shop(Option<PlantShop>);

impl Game for Shop {
    fn start(&mut self, _: &mut World, ctx: &mut Context) {
        ctx.load_scene(SCENE);
    }

    fn loaded(&mut self, world: &mut World, ctx: &mut Context) -> Result<()> {
        let mut shop = PlantShop::new(world, ctx)?;
        if ctx.flag("busy") {
            // For measuring: as many customers as there are places, all at once, and everything that can
            // be bought.
            let rules = &mut shop.data.rules;
            rules.most_customers = usize::MAX;
            rules.customer_every = (0.4, 0.5);
            rules.looks_around = (0.0, 0.0);
            shop.line.next = 0.0;
            for upgrade in shop.data.upgrades.clone() {
                if upgrade.adds == Adds::Things {
                    shop.build(world, ctx, &upgrade.id);
                }
            }
        }
        if ctx.flag("evening") {
            shop.end_day();
        }
        self.0 = Some(shop);
        Ok(())
    }

    fn step(&mut self, world: &mut World, ctx: &mut Context) {
        if let Some(shop) = &mut self.0 {
            shop.step(world, ctx);
        }
    }

    fn ui(&mut self, ui: &mut Ui, world: &World, ctx: &mut Context) {
        if let Some(shop) = &mut self.0 {
            shop.draw(ui, world, ctx);
        }
    }
}

fn app() -> App {
    App::new("Plant shop")
        .plugins((Bloom, Foliage, Glass, Lamps, Outlines, Panels, Physics))
        .component::<ShopCamera>("shop_camera")
        .component::<Person>("person")
        .component::<Keeper>("keeper")
        .component::<Usable>("usable")
        .component::<Pot>("pot")
        .component::<Spot>("spot")
        .component::<Slide>("slide")
        .component::<Queue>("queue")
        .component::<Entrance>("entrance")
        .component::<Inside>("inside")
        .component::<Browse>("browse")
        .component::<ForSale>("for_sale")
        .component::<GrowLamp>("grow_lamp")
        .component::<Sprinkler>("sprinkler")
        .flag("busy")
        .flag("evening")
}

fn main() -> ExitCode {
    app().run(Shop::default())
}
