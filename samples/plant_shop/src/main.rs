//! A plant shop inside a parked spacecraft: grow plants, and sell them to whoever comes in.

// The packaged game opens no console next to its window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod camera;
mod customers;
mod data;
mod day;
mod farm;
mod hands;
mod lessons;
mod panels;
mod people;
#[cfg(test)]
mod pictures;
#[cfg(test)]
mod play;
mod pots;
mod ui;

use anyhow::Context as _;
use engine::{Hidden, Start, paths::Paths, pick::pick, prelude::*};

use camera::{ShopCamera, View};
use customers::{Browse, Customer, Entrance, Inside, Line, Queue, Today};
use data::{Adds, Data, Mode};
use day::{Books, ForSale, Phase};
use farm::{BedPlace, Platform};
use hands::{Hands, Plan, Usable, What};
use panels::Open;
use people::{BODY, Person, Slide};
use pots::{GrowLamp, Held, Pot, Spot, Sprinkler};

const SCENE: &str = "shop";
const HELP: &str = "Your shop is always saved.
You can leave at any time.

Click or E   use things
Q   put away
WASD   walk
Right mouse   turn the view
Wheel   zoom";
/// Opposite corners of the floor that people can walk on.
const FLOOR: (Vec3, Vec3) = (Vec3::new(-5.4, 0.0, -2.8), Vec3::new(5.4, 0.0, 2.8));
/// How far away things can be for the E key.
const REACH: f32 = 1.5;
/// How long a message stays, in seconds.
const NOTICE: f32 = 2.5;

/// What can be chosen in the settings.
const MODE: &str = "Mode";
const FRAMES: &str = "Frames per second";
const AUTOMATIC: &str = "Automatic";
const RESOLUTION: &str = "Resolution";
const ON_TOP: &str = "Keep on top";

/// Marks the shopkeeper.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Keeper {}

struct PlantShop {
    data: Data,
    view: View,
    paths: Paths,
    keeper: Entity,
    books: Books,
    /// Something happened that should not get lost.
    changed: bool,
    /// Seconds since the game was saved.
    unsaved: f32,
    /// Something new stands in the shop since the last step.
    rebuilt: bool,
    hands: Hands,
    /// What the keeper is on the way to.
    plan: Option<Plan>,
    /// The plant that they will ask for at the lift.
    order: Option<String>,
    /// The last plant that came out of the lift. In the step in which it does, it is nowhere else.
    arriving: Option<String>,
    line: Line,
    /// Who the open list is about, if they don't have to be first in the queue.
    served: Option<Entity>,
    /// Whoever was at the counter in the last step.
    welcomed: Option<Entity>,
    /// Seconds since the last lesson.
    goodbye: f32,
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
    /// `mode` is for a new game. A saved one knows its own.
    fn new(world: &mut World, ctx: &mut Context, mode: Mode) -> Result<Self> {
        let (keeper, place) = {
            let mut keepers = world.query::<(Entity, &Keeper, &Transform)>();
            let keeper = keepers.iter().next().context("the layout has no keeper")?;
            (keeper.0, *keeper.2)
        };
        let paths = paths(ctx, place.position);
        let limits = world.query::<&ShopCamera>().iter().next().cloned();
        let counter = world
            .query::<(&Usable, &Transform)>()
            .iter()
            .find(|(usable, _)| usable.what == What::Counter)
            .map(|(_, place)| place.position);
        let mut books = Books::clone(&*world.get::<&Books>(keeper)?);
        let is_new = books.day == 0;
        let data = Data::load(if is_new { mode } else { books.mode })?;
        if is_new {
            books = Books::new(mode, &data);
        }
        // It was saved before there was a farm.
        if books.beds.is_empty() {
            books.beds = data.farm.beds.clone();
        }
        // Whatever was in the hands when the game was saved is back in its place. Pots follow in `tidy`.
        for (usable, place, Start(start)) in world.query_mut::<(&Usable, &mut Transform, &Start)>()
        {
            if usable.what == What::Can {
                *place = *start;
            }
        }
        let mut shop = Self {
            view: View::new(ctx.camera, ctx.focus, limits.unwrap_or_default()),
            line: Line::new(world, counter.unwrap_or_default())?,
            served: None,
            changed: false,
            unsaved: 0.0,
            rebuilt: false,
            welcomed: None,
            goodbye: 0.0,
            paths,
            keeper,
            hands: Hands::Empty,
            plan: None,
            order: None,
            arriving: None,
            hovered: None,
            open: None,
            selected: 0,
            clicked: None,
            notice: None,
            data,
            books,
        };
        // Bought things are not in the layout.
        for id in shop.books.owned.clone() {
            shop.build(world, ctx, &id);
        }
        shop.rebuilt = true;
        Ok(shop)
    }

    fn say(&mut self, notice: String) {
        if !notice.is_empty() {
            self.notice = Some((notice, NOTICE));
        }
    }

    fn step(&mut self, world: &mut World, ctx: &mut Context) {
        if ctx.asset_changed("data") {
            match Data::load(self.books.mode) {
                Ok(data) => self.data = data,
                Err(error) => log::error!("{error:#}"),
            }
        }
        if std::mem::take(&mut self.rebuilt) {
            if let Ok(start) = world.get::<&Start>(self.keeper) {
                self.paths = paths(ctx, start.0.position);
            }
            pots::tidy(world);
        }
        self.choose(world, ctx);
        match self.books.phase {
            Phase::Open => self.run(world, ctx),
            // The evening stands still.
            _ => {
                self.hovered = None;
                ctx.input.take_click();
            }
        }
        people::step(world, ctx);
        if self.books.phase == Phase::Open {
            self.change_minds(world, &mut ctx.random);
        }
        people::open_doors(world, ctx);
        pots::show(world, ctx);
        self.show_farm(world, ctx);
        self.mark(world);
        if let Some((_, left)) = &mut self.notice {
            *left -= ctx.dt();
            if *left <= 0.0 {
                self.notice = None;
            }
        }
        ctx.camera = self.view.step(&mut ctx.input);
        self.unsaved += ctx.dt();
        if let Ok(mut copy) = world.get::<&mut Books>(self.keeper) {
            copy.clone_from(&self.books);
            // The hands are not saved, so a seed in them counts as put back.
            if let Hands::Seed(id, _) = &self.hands {
                *copy.seeds.entry(id.clone()).or_default() += 1;
            }
            if let Some(plant) = self.just_fetched(world) {
                farm::give_back(&mut copy.beds, plant);
            }
        }
    }

    fn today(&self) -> Today {
        Today {
            day: self.books.day,
            is_open: self.is_open(),
            is_closing: self.left() == 0.0,
            fame: self.books.stars / self.data.rules.goal,
            liked: self.books.liked.clone(),
            is_help_coming: self.is_lift_moving(),
        }
    }

    /// One step of a day.
    fn run(&mut self, world: &mut World, ctx: &mut Context) {
        self.step_lessons(ctx);
        self.control(world, ctx);
        self.work(world, ctx);
        self.run_farm(ctx);
        let today = self.today();
        let gone = self.line.step(world, ctx, &self.data, &self.paths, &today);
        self.open_door(world, ctx);
        if gone > 0 {
            self.books.ledger.lost += gone;
            self.add_stars(self.data.rules.reputation.left * gone as f32);
            ctx.play("refuse", None);
        }
        let first = self.line.first(world);
        if first.is_some() && first != self.welcomed {
            ctx.play("welcome", None);
            self.welcomed = first;
        }
        pots::grow(world, &self.data, ctx.dt());
        self.books.time += ctx.dt();
        let is_empty = world.query_mut::<&Customer>().into_iter().next().is_none();
        if !today.is_open && is_empty {
            self.end_day(world, ctx);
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
                Ok(_) => {
                    self.order = None;
                    self.go_and_use(world, target);
                }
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
        (self.plan, self.order) = (None, None);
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
        let advised = match self.books.phase {
            Phase::Open => self.advice(world).and_then(|advice| advice.target),
            _ => None,
        };
        for target in [self.hovered, advised].into_iter().flatten() {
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

/// The first thing of a kind.
fn find(world: &World, what: What) -> Option<Entity> {
    let mut all = world.query::<(Entity, &Usable)>();
    let found = all.iter().find(|(_, usable)| usable.what == what);
    found.map(|(entity, _)| entity)
}

/// Where people can walk. It has to be found again when something new stands in the way.
fn paths(ctx: &Context, inside: Vec3) -> Paths {
    Paths::new(ctx.physics(), &BODY, FLOOR, 0.1, inside)
}

/// The shop, once its scene has loaded.
#[derive(Default)]
struct Shop {
    shop: Option<PlantShop>,
    mode: Mode,
    /// There is a game to go back to.
    has_game: bool,
    /// Started with an option for measuring or trying something, which must not touch the saved game.
    is_trial: bool,
}

/// Each mode has its own saved game. The older one keeps its name.
fn slot(mode: Mode) -> &'static str {
    match mode {
        Mode::Cosy => "cosy",
        Mode::Classic => "shop",
    }
}

fn chosen_mode(ctx: &Context) -> Mode {
    match ctx.settings.choice(MODE) {
        _ if ctx.flag("classic") => Mode::Classic,
        "Classic" => Mode::Classic,
        _ => Mode::Cosy,
    }
}

impl Shop {
    /// Goes on with the saved game of a mode, or prepares a new one.
    fn enter(&mut self, ctx: &mut Context, mode: Mode) {
        self.mode = mode;
        self.has_game = self.is_trial || ctx.load(slot(mode));
        if self.is_trial || !self.has_game {
            ctx.load_scene(SCENE);
        }
    }

    fn save(&mut self, ctx: &mut Context) {
        if self.has_game && !self.is_trial {
            ctx.save(slot(self.mode));
        }
        if let Some(shop) = &mut self.shop {
            (shop.changed, shop.unsaved) = (false, 0.0);
        }
    }

    /// Does what the player has chosen in the settings.
    fn follow_settings(&mut self, ctx: &mut Context) {
        let mode = chosen_mode(ctx);
        if mode != self.mode {
            self.save(ctx);
            self.enter(ctx, mode);
        }
        let Some(shop) = &self.shop else {
            return;
        };
        ctx.screen.frame_limit = match ctx.settings.choice(FRAMES) {
            AUTOMATIC => Some(shop.data.rules.mode.frames),
            // "No limit" is no number.
            other => other.parse().ok(),
        };
        let percent = ctx.settings.choice(RESOLUTION).trim_end_matches(" %");
        ctx.screen.resolution = percent.parse().map_or(1.0, |percent: f32| percent / 100.0);
        ctx.screen.on_top = ctx.settings.choice(ON_TOP) == "Yes";
    }
}

impl Game for Shop {
    fn start(&mut self, _: &mut World, ctx: &mut Context) {
        self.is_trial = TRIALS.iter().any(|flag| ctx.flag(flag));
        self.enter(ctx, chosen_mode(ctx));
        if !self.is_trial {
            ctx.open_menu();
        }
        ctx.play("music", None);
    }

    fn loaded(&mut self, world: &mut World, ctx: &mut Context) -> Result<()> {
        let mut shop = PlantShop::new(world, ctx, self.mode)?;
        if ctx.flag("busy") {
            // For measuring: as many customers as there are places, all at once, and everything that can
            // be bought.
            let rules = &mut shop.data.rules;
            rules.most_customers = usize::MAX;
            rules.customer_every = (0.4, 0.5);
            rules.looks_around = (0.0, 0.0);
            shop.books.door.next = 0.0;
            // More people than on any cosy day, so the clock closes the shop.
            shop.data.rules.mode.customers = None;
            shop.data.farm.slips = usize::MAX;
            shop.skip_lessons();
            for upgrade in shop.data.upgrades.clone() {
                if upgrade.adds == Adds::Things {
                    shop.build(world, ctx, &upgrade.id);
                }
            }
        }
        if ctx.flag("evening") {
            shop.end_day(world, ctx);
        }
        self.shop = Some(shop);
        Ok(())
    }

    fn step(&mut self, world: &mut World, ctx: &mut Context) {
        let Some(shop) = &mut self.shop else {
            return;
        };
        shop.step(world, ctx);
        // The evening stands still, so there is only something to save when something was bought.
        let is_due = shop.books.phase == Phase::Open && shop.unsaved >= shop.data.rules.save_every;
        if shop.changed || is_due {
            self.save(ctx);
        }
    }

    fn resting(&mut self, _: &mut World, ctx: &mut Context) {
        self.save(ctx);
    }

    fn closing(&mut self, _: &World, ctx: &mut Context) {
        self.save(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, world: &World, ctx: &mut Context) {
        self.follow_settings(ctx);
        if let Some(shop) = &mut self.shop {
            shop.draw(ui, world, ctx);
        }
        let menu = Menu {
            title: "Plant shop",
            entries: match self.has_game {
                true => &["New game"],
                false => &["Start"],
            },
            can_continue: self.has_game,
            pauses: true,
            help: HELP,
        };
        if let Some(MenuEvent::Chosen(_)) = ctx.menu(ui, &menu) {
            // Before the first game, a fresh shop is waiting behind the menu already.
            if std::mem::replace(&mut self.has_game, true) {
                ctx.load_scene(SCENE);
            }
        }
    }
}

const TRIALS: [&str; 3] = ["busy", "evening", "play"];

fn app() -> App {
    App::new("Plant shop")
        .plugins((
            Audio, Bloom, Foliage, Glass, Lamps, Outlines, Panels, Physics,
        ))
        .component::<ShopCamera>("shop_camera")
        .component::<Person>("person")
        .component::<Keeper>("keeper")
        .component::<Books>("books")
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
        .component::<Customer>("customer")
        .component::<Held>("held")
        .component::<BedPlace>("bed_place")
        .component::<Platform>("platform")
        .saves::<Transform>()
        .saves::<Books>()
        .saves::<Pot>()
        .saves::<Customer>()
        .saves::<Held>()
        .choice(MODE, &["Cosy", "Classic"])
        .choice(FRAMES, &[AUTOMATIC, "30", "60", "No limit"])
        .choice(RESOLUTION, &["100 %", "75 %", "50 %"])
        .choice(ON_TOP, &["No", "Yes"])
        .rest_without_focus()
        // Eight customers and every upgrade, for measuring.
        .flag("busy")
        // Starts after the first day.
        .flag("evening")
        // Starts without the menu.
        .flag("play")
        // Plays the classic mode, whatever the settings say.
        .flag("classic")
}

fn main() -> ExitCode {
    app().run(Shop::default())
}
