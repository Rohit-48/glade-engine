//! A plant shop inside a parked spacecraft: grow plants, and sell them to whoever comes in.

// The packaged game opens no console next to its window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cabin;
mod clock;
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
mod view;
mod weather;

use anyhow::Context as _;
use engine::{
    Hidden, Start,
    egui::{InputState, Key, Modifiers},
    paths::Paths,
    pick::{Ray, pick},
    prelude::*,
};

use cabin::{Cabin, LiftDoor};
use clock::{ClockHand, Sign, Wake};
use customers::{Browse, Customer, Entrance, Inside, Line, Queue, Today};
use data::{Adds, Data, Mode};
use day::{Books, ForSale, Phase};
use farm::{BedSite, Plot};
use hands::{Hands, Plan, REACH, Usable, What};
use panels::Open;
use people::{BODY, Person, Slide};
use pots::{GrowLamp, Held, Pot, Shape, Spot, Sprinkler};
use view::View;
use weather::Taste;

const SCENE: &str = "shop";
const HELP: &str = "Your shop is always saved.
You can leave at any time.
The clock waits until you open.

WASD   walk
Mouse   look around
E or click   use what the dot is on
Q   put away
Esc   this menu, and a free mouse";
/// Opposite corners of the floor that people can walk on.
const FLOOR: (Vec3, Vec3) = (Vec3::new(-5.4, 0.0, -2.8), Vec3::new(5.4, 0.0, 2.8));
/// The same on the roof.
const DECK: (Vec3, Vec3) = (Vec3::new(-4.7, 3.5, -5.7), Vec3::new(4.7, 3.5, -1.3));
/// How long a message stays, in seconds.
const NOTICE: f32 = 2.5;

/// What can be chosen in the settings.
const MODE: &str = "Mode";
const FRAMES: &str = "Frames per second";
const AUTOMATIC: &str = "Automatic";
const RESOLUTION: &str = "Resolution";
const ON_TOP: &str = "Keep on top";
const DAY_LENGTH: &str = "Length of a day";
/// See `day_lengths` in `shop.ron`.
const DAY_LENGTHS: [&str; 3] = ["Normal", "Calm", "Short"];
const CLOUDS: &str = "Clouds";
const WEATHER: &str = "Weather";

/// Marks the shopkeeper.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Keeper {}

struct PlantShop {
    data: Data,
    /// What the player sees of their own hands.
    view: View,
    paths: Paths,
    /// Where the keeper can walk on the roof.
    deck: Option<Paths>,
    cabin: Cabin,
    keeper: Entity,
    books: Books,
    /// Something happened that should not get lost.
    changed: bool,
    /// Seconds since the game was saved.
    unsaved: f32,
    /// Something new stands in the shop since the last step.
    rebuilt: bool,
    hands: Hands,
    /// What the keeper is doing right now.
    plan: Option<Plan>,
    /// The last plant that was cut on the roof. In the step in which that happens, it is nowhere else.
    arriving: Option<String>,
    line: Line,
    /// Who the open list is about, if they don't have to be first in the queue.
    served: Option<Entity>,
    /// Whoever was at the counter in the last step.
    welcomed: Option<Entity>,
    /// Seconds since the last lesson.
    goodbye: f32,
    /// What the player looks at and could reach.
    hovered: Option<Entity>,
    open: Option<Open>,
    /// The entry of the open list that Enter chooses.
    selected: usize,
    /// The one that was clicked in the last picture.
    clicked: Option<usize>,
    /// How long a day takes, one of `DAY_LENGTHS`.
    day_length: &'static str,
    /// What the player wants to see of clouds and weather.
    taste: Taste,
    /// Seconds since the keeper has gone to sleep.
    asleep: Option<f32>,
    /// Seconds since the shop was loaded.
    age: f32,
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
        farm::lay_out(world, ctx, &data, &mut books);
        books.add_clock(&data.rules);
        books.sky.begin(&data.weather, books.hour, &mut ctx.random);
        ctx.style.set_hour(books.hour);
        // Whatever was in the hands when the game was saved is back in its place. Pots follow in `tidy`.
        for (usable, place, Start(start)) in world.query_mut::<(&Usable, &mut Transform, &Start)>()
        {
            if usable.what == What::Can {
                *place = *start;
            }
        }
        let mut shop = Self {
            view: View::new(world, ctx),
            line: Line::new(world, counter.unwrap_or_default())?,
            served: None,
            changed: false,
            unsaved: 0.0,
            rebuilt: false,
            welcomed: None,
            goodbye: 0.0,
            paths,
            deck: None,
            cabin: Cabin::of_saved(world),
            keeper,
            hands: Hands::Empty,
            plan: None,
            arriving: None,
            hovered: None,
            open: None,
            selected: 0,
            clicked: None,
            day_length: DAY_LENGTHS[0],
            taste: Taste::default(),
            asleep: None,
            age: 0.0,
            notice: None,
            data,
            books,
        };
        // Bought things are not in the layout.
        for id in shop.books.owned.clone() {
            shop.build(world, ctx, &id);
        }
        shop.rebuilt = true;
        shop.show_weather(world, ctx);
        Ok(shop)
    }

    fn say(&mut self, notice: String) {
        if !notice.is_empty() {
            self.notice = Some((notice, NOTICE));
        }
    }

    fn say_for(&mut self, notice: &str, seconds: f32) {
        self.notice = Some((notice.to_owned(), seconds));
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
            let landing = cabin::landing(world);
            self.deck = landing.map(|landing| Paths::new(ctx.physics(), &BODY, DECK, 0.1, landing));
            self.make_room(world);
            pots::tidy(world);
        }
        pots::settle(world);
        self.choose(world, ctx);
        self.age += ctx.dt();
        if self.books.phase.is_page() || self.asleep.is_some() {
            self.hovered = None;
            ctx.input.take_click();
            self.sleep(world, ctx.dt());
        } else {
            self.run(world, ctx);
        }
        self.show_weather(world, ctx);
        ctx.style.set_hour(self.books.hour);
        self.show_clock(world);
        people::step(world, ctx);
        if self.books.phase == Phase::Open {
            self.change_minds(world, &mut ctx.random);
        }
        people::open_doors(world, ctx);
        pots::show(world, ctx);
        self.mark(world);
        if let Some((_, left)) = &mut self.notice {
            *left -= ctx.dt();
            if *left <= 0.0 {
                self.notice = None;
            }
        }
        // Whoever reads a list needs the mouse.
        let is_reading = self.list(world).is_some() || self.asleep.is_some();
        if let Ok(mut eyes) = world.get::<&mut Eyes>(self.keeper) {
            eyes.busy = is_reading;
        }
        self.view
            .step(world, ctx, self.keeper, &self.hands, self.plan.as_ref());
        self.unsaved += ctx.dt();
        if let Ok(mut copy) = world.get::<&mut Books>(self.keeper) {
            copy.clone_from(&self.books);
            // The hands are not saved, so a seed in them counts as put back.
            if let Hands::Seed(id, _) = &self.hands {
                *copy.seeds.entry(id.clone()).or_default() += 1;
            }
        }
    }

    fn today(&self) -> Today {
        Today {
            day: self.books.day,
            is_open: self.is_open(),
            fame: self.books.stars / self.data.rules.goal,
            liked: self.books.liked.clone(),
            is_help_coming: self.cabin.is_away,
        }
    }

    /// One step in which the keeper can move.
    fn run(&mut self, world: &mut World, ctx: &mut Context) {
        self.step_lessons(ctx);
        self.control(world, ctx);
        self.work(world, ctx);
        self.run_lift(world, ctx);
        match self.books.phase {
            Phase::Open => self.run_shop(world, ctx),
            Phase::Evening => self.grow_at_night(world, ctx.dt()),
            _ => {}
        }
        self.run_clock(ctx.dt());
        self.run_weather(world, ctx.dt());
    }

    /// Customers, and everything that grows meanwhile.
    fn run_shop(&mut self, world: &mut World, ctx: &mut Context) {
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
            self.end_day(ctx);
        }
    }

    /// Mouse and keys. An open list has them first, see `choose`.
    fn control(&mut self, world: &mut World, ctx: &mut Context) {
        // Both, so that neither is left over for later.
        let wants = ctx.input.take_click() | ctx.input.take_press(KeyCode::KeyE);
        let puts_away = ctx.input.take_press(KeyCode::KeyQ);
        self.hovered = None;
        if self.open.is_some() {
            return;
        }
        self.hovered = ctx.pointer_ray().and_then(|ray| self.look(world, &ray));
        if self.plan.is_some() {
            return;
        }
        if puts_away {
            self.put_away(world, ctx);
        }
        if let Some(target) = self.hovered.filter(|_| wants) {
            match self.action(world, target) {
                Ok(action) => self.begin(world, ctx, action, target),
                Err(reason) => self.say(reason),
            }
        }
    }

    /// What somebody sees along this line, if it is near enough and good for something.
    fn look(&self, world: &World, ray: &Ray) -> Option<Entity> {
        let is_there = |entity| {
            let hidden = world.get::<&Hidden>(entity).is_ok_and(|hidden| hidden.0);
            !hidden && !self.is_own(world, entity)
        };
        let (entity, distance) = pick(world, ray, is_there)?;
        let target = self.target(world, entity)?;
        (distance < REACH).then_some(target)
    }

    /// Whether this is the keeper, their hands or what is in them.
    fn is_own(&self, world: &World, mut entity: Entity) -> bool {
        while let Ok(child) = world.get::<&ChildOf>(entity) {
            entity = child.parent;
        }
        entity == self.keeper || entity == self.view.grip
    }

    /// Something that was built may stand where the keeper is.
    fn make_room(&self, world: &mut World) {
        if self.is_in_lift(world) {
            return;
        }
        let keeper = world.query_one_mut::<(&mut Transform, &mut Eyes)>(self.keeper);
        if let Ok((place, eyes)) = keeper
            && let Some(paths) = match cabin::is_up(place.position) {
                true => self.deck.as_ref(),
                false => Some(&self.paths),
            }
            && !paths.is_free(place.position)
            && let Some(free) = paths.nearest(place.position)
        {
            place.position = free;
            eyes.arrive();
        }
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

    /// Shows what the player looks at, and where a carried pot can go.
    fn mark(&self, world: &mut World) {
        for highlight in world.query_mut::<&mut Highlight>() {
            highlight.0 = false;
        }
        let advised = match self.books.phase {
            phase if phase.is_page() => None,
            _ => self.advice(world).and_then(|advice| advice.target),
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

/// The first thing of a kind. Some are on the roof too, but the one in the shop is meant.
fn find(world: &World, what: What) -> Option<Entity> {
    let mut all = world.query::<(Entity, &Usable, &Start)>();
    let all = all.iter().filter(|(_, usable, _)| usable.what == what);
    let lowest = all.min_by(|a, b| a.2.0.position.y.total_cmp(&b.2.0.position.y));
    lowest.map(|(entity, ..)| entity)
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
        let Some(shop) = &mut self.shop else {
            return;
        };
        shop.day_length = ctx.settings.choice(DAY_LENGTH);
        shop.taste = Taste::chosen(ctx.settings.choice(CLOUDS), ctx.settings.choice(WEATHER));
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
        // Silent until there is some.
        for sound in [weather::RAIN, weather::WIND] {
            ctx.set_loudness(sound, 0.0);
            ctx.play(sound, None);
        }
    }

    fn loaded(&mut self, world: &mut World, ctx: &mut Context) -> Result<()> {
        let mut shop = PlantShop::new(world, ctx, self.mode)?;
        if ctx.flag("busy") {
            // For measuring: as many customers as there are places, all at once, and everything that can
            // be bought.
            let rules = &mut shop.data.rules;
            rules.most_customers = usize::MAX;
            rules.mode.customer_every = (0.4, 0.5);
            rules.looks_around = (0.0, 0.0);
            shop.books.door.next = 0.0;
            shop.data.farm.slips = usize::MAX;
            shop.skip_lessons();
            for upgrade in shop.data.upgrades.clone() {
                if upgrade.adds == Adds::Things {
                    shop.build(world, ctx, &upgrade.id);
                }
            }
        }
        if ctx.flag("busy") {
            shop.open_shop(ctx);
        }
        if ctx.flag("roof")
            && let Some(landing) = cabin::landing(world)
        {
            // Also for measuring. From there, both the farm and the shop can be seen.
            let keeper = world.query_one_mut::<(&mut Transform, &mut Eyes)>(shop.keeper);
            if let Ok((place, eyes)) = keeper {
                *place = Transform::at(landing);
                eyes.arrive();
            }
        }
        if ctx.flag("rain") {
            shop.set_weather("Rain");
        }
        if ctx.flag("evening") {
            let closes = shop.data.rules.closes;
            // Together with "busy" the shop is still open, with all lamps on.
            match ctx.flag("busy") {
                true => shop.books.hour = closes - 0.6,
                false => {
                    shop.books.hour = closes;
                    shop.end_day(ctx);
                }
            }
        }
        self.shop = Some(shop);
        Ok(())
    }

    fn step(&mut self, world: &mut World, ctx: &mut Context) {
        let Some(shop) = &mut self.shop else {
            return;
        };
        shop.step(world, ctx);
        // Nothing changes while there is something to read.
        let is_due = !shop.books.phase.is_page() && shop.unsaved >= shop.data.rules.save_every;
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
            // Escape leaves an open list first, and only then opens the menu.
            let escape = |input: &mut InputState| input.consume_key(Modifiers::NONE, Key::Escape);
            if shop.open.is_some() && !ctx.is_menu_open() && ui.input_mut(escape) {
                shop.close();
            }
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

const TRIALS: [&str; 5] = ["busy", "evening", "play", "roof", "rain"];

fn app() -> App {
    App::new("Plant shop")
        .plugins((
            Audio,
            Bloom,
            // Before `Outlines`, whose lines stay as they are.
            ContactShade,
            Daytime,
            Dust,
            Foliage,
            Glass,
            Lamps,
            Lifts,
            Outlines,
            Panels,
            Physics,
            ShowWeather,
            Streams,
            // Last, so that the eyes come along with the lift.
            FirstPerson,
        ))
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
        .component::<Shape>("shape")
        .component::<BedSite>("bed_site")
        .component::<Plot>("plot")
        .component::<LiftDoor>("lift_door")
        .component::<ClockHand>("clock_hand")
        .component::<Sign>("sign")
        .component::<Wake>("wake")
        .saves::<Transform>()
        .saves::<Books>()
        .saves::<Pot>()
        .saves::<Customer>()
        .saves::<Held>()
        .choice(MODE, &["Cosy", "Classic"])
        .choice(DAY_LENGTH, &DAY_LENGTHS)
        .choice(WEATHER, &weather::STRENGTHS)
        .choice(CLOUDS, &weather::CLOUD_CHOICES)
        .choice(FRAMES, &[AUTOMATIC, "30", "60", "No limit"])
        .choice(RESOLUTION, &["100 %", "75 %", "50 %"])
        .choice(ON_TOP, &["No", "Yes"])
        .rest_without_focus()
        // Eight customers and every upgrade, for measuring.
        .flag("busy")
        // Starts when the first day is over, or with "busy" shortly before.
        .flag("evening")
        // Starts without the menu.
        .flag("play")
        // Starts on the roof, for measuring.
        .flag("roof")
        // Starts in heavy rain, for measuring.
        .flag("rain")
        // Plays the classic mode, whatever the settings say.
        .flag("classic")
}

fn main() -> ExitCode {
    app().run(Shop::default())
}
