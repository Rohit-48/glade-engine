//! Plays the game without a window, only with the mouse and keys.

use engine::{Runner, prelude::*};

use crate::{
    PlantShop, Shop, app,
    customers::Customer,
    hands::{Hands, Usable, What},
    people::Person,
    pots::Pot,
};

struct Player(Runner<Shop>);

impl Player {
    fn new() -> Self {
        let mut player = Self(app().headless(Shop::default(), &[]).unwrap());
        player.wait(0.1);
        player
    }

    fn shop(&self) -> &PlantShop {
        self.0.game.0.as_ref().unwrap()
    }

    fn wait(&mut self, seconds: f32) {
        for _ in 0..(seconds * 60.0) as u32 {
            self.0.step().unwrap();
        }
    }

    /// Waits until something is true. Fails if that takes too long.
    fn wait_for(&mut self, what: &str, seconds: f32, is_true: impl Fn(&Self) -> bool) {
        for _ in 0..(seconds * 10.0) as u32 {
            if is_true(self) {
                return;
            }
            self.wait(0.1);
        }
        panic!("{what} did not happen within {seconds} s");
    }

    fn place(&self, entity: Entity) -> Vec3 {
        self.0.world.get::<&Transform>(entity).unwrap().position
    }

    fn press(&mut self, key: KeyCode) {
        self.0.ctx.input.press(key);
        self.wait(0.05);
        self.0.ctx.input.release(key);
    }

    fn point_at(&mut self, place: Vec3) {
        let pointer = self.0.ctx.on_screen(place);
        self.0.ctx.input.point_at(pointer);
        self.wait(0.05);
    }

    fn click(&mut self) {
        self.0.ctx.input.click();
        self.wait(0.05);
    }

    /// Clicks on something and waits until the keeper is done with it.
    #[track_caller]
    fn use_thing(&mut self, thing: Entity) {
        let height = match self.0.world.get::<&Usable>(thing).unwrap().what {
            What::Pot => 0.1,
            What::Spot => 0.005,
            What::Can => 0.08,
            What::Customer => 1.4,
            _ => 0.6,
        };
        self.point_at(self.place(thing) + Vec3::Y * height);
        let hit = self
            .shop()
            .hovered
            .map(|e| self.0.world.get::<&Usable>(e).unwrap().what);
        assert_eq!(self.shop().hovered, Some(thing), "{hit:?} is in the way");
        self.click();
        self.wait_for("using it", 12.0, |p| {
            let keeper = p.0.world.get::<&Person>(p.shop().keeper).unwrap();
            p.shop().plan.is_none() && keeper.is_idle()
        });
    }

    fn find(&self, what: What) -> Entity {
        let mut all = self.0.world.query::<(Entity, &Usable)>();
        all.iter()
            .find(|(_, usable)| usable.what == what)
            .unwrap()
            .0
    }

    fn pots(&self) -> Vec<(Entity, Pot)> {
        let mut pots: Vec<_> = self
            .0
            .world
            .query::<(Entity, &Pot)>()
            .iter()
            .map(|(entity, pot)| (entity, pot.clone()))
            .collect();
        pots.sort_by(|a, b| self.place(a.0).x.total_cmp(&self.place(b.0).x));
        pots
    }

    fn pot(&self, entity: Entity) -> Pot {
        Pot::clone(&self.0.world.get::<&Pot>(entity).unwrap())
    }

    fn water(&mut self, pot: Entity) {
        let can = self.find(What::Can);
        if self.shop().hands != Hands::Can(can) {
            self.use_thing(can);
        }
        let before = self.pot(pot).water;
        self.use_thing(pot);
        assert!(self.pot(pot).water > before + 0.2);
    }

    /// Makes everybody who comes want the same plant.
    fn everybody_wants(&mut self, plant: &str) {
        for customer in self.0.world.query_mut::<&mut Customer>() {
            customer.wants = plant.into();
        }
    }
}

#[test]
fn plant_grow_and_sell_a_fern() {
    let mut player = Player::new();
    let money = player.shop().money;
    let (pot, before) = player.pots().pop().unwrap();
    assert_eq!(before, Pot::default(), "the last pot should be empty");

    let soil = player.find(What::Soil);
    player.use_thing(soil);
    assert!(matches!(player.shop().hands, Hands::Soil(_)));
    player.use_thing(pot);
    assert!(player.pot(pot).soil);
    assert_eq!(player.shop().hands, Hands::Empty);

    let cabinet = player.find(What::Seeds);
    player.use_thing(cabinet);
    assert!(player.shop().choosing);
    player.press(KeyCode::Digit1);
    assert_eq!(player.shop().money, money - 4);
    player.use_thing(pot);
    assert_eq!(player.pot(pot).plant.as_deref(), Some("moon_fern"));

    let mut waited = 0.0;
    while !player.pot(pot).is_ready() {
        if player.pot(pot).water < 0.3 {
            player.water(pot);
        }
        player.wait(1.0);
        waited += 1.0;
        assert!(waited < 130.0, "{:?}", player.pot(pot));
    }
    // The model of the last stage stands in the pot.
    player.wait(0.1);
    let children = player.0.world.query_mut::<&ChildOf>().into_iter();
    assert_eq!(children.filter(|child| child.parent == pot).count(), 2);

    player.everybody_wants("moon_fern");
    player.wait_for("a customer", 60.0, |p| {
        p.shop().line.first(&p.0.world).is_some()
    });
    player.everybody_wants("moon_fern");
    player.press(KeyCode::KeyQ);
    player.use_thing(pot);
    assert_eq!(player.shop().hands, Hands::Pot(pot));
    let pots = player.pots().len();
    let customer = player.shop().line.first(&player.0.world).unwrap();
    player.use_thing(customer);
    assert_eq!(player.shop().money, money - 4 + 14);
    assert_eq!(player.shop().hands, Hands::Empty);

    // The customer carries it out, and there is a new empty pot.
    player.wait_for("leaving", 20.0, |p| !p.0.world.contains(customer));
    assert!(!player.0.world.contains(pot), "it went with the customer");
    assert_eq!(player.pots().len(), pots);
}

#[test]
fn wrong_uses_change_nothing_and_say_why() {
    let mut player = Player::new();
    let pots = player.pots();
    let (cactus, fern, empty) = (pots[0].0, pots[1].0, pots[4].0);
    // Seeds and water need soil.
    let can = player.find(What::Can);
    player.use_thing(can);
    player.use_thing(empty);
    assert_eq!(player.pot(empty), Pot::default());
    assert!(player.shop().notice.is_some());
    // A pot can be put anywhere that is free, and not into full hands.
    player.press(KeyCode::KeyQ);
    let back = player.place(can);
    assert_eq!(player.shop().hands, Hands::Empty);
    player.use_thing(cactus);
    player.use_thing(fern);
    assert_eq!(player.shop().hands, Hands::Pot(cactus));
    assert_eq!(player.place(can), back);
    let free = crate::pots::free_spots(&player.0.world);
    assert_eq!(free.len(), 3);
    let (spot, place) = free
        .into_iter()
        .max_by(|a, b| a.1.x.total_cmp(&b.1.x))
        .unwrap();
    player.use_thing(spot);
    assert_eq!(player.place(cactus), place);

    // The compost empties a pot.
    player.use_thing(fern);
    let compost = player.find(What::Compost);
    player.use_thing(compost);
    assert_eq!(player.pot(fern), Pot::default());
}

#[test]
fn the_keeper_walks_with_keys_and_clicks_but_not_through_things() {
    let mut player = Player::new();
    let keeper = player.shop().keeper;
    let floor = Vec3::new(2.4, 0.0, 0.4);
    player.point_at(floor);
    player.click();
    player.wait(6.0);
    assert!(
        player.place(keeper).distance(floor) < 0.1,
        "{}",
        player.place(keeper)
    );

    // Straight ahead is the back wall.
    player.0.ctx.input.press(KeyCode::KeyW);
    player.wait(4.0);
    let there = player.place(keeper);
    assert!(there.z < -1.0 && there.z > -2.6, "{there}");
    player.0.ctx.input.release(KeyCode::KeyW);
    player.wait(0.5);
    assert!(player.place(keeper).distance(there) < 0.05);
}

#[test]
fn customers_queue_and_move_up() {
    let mut player = Player(app().headless(Shop::default(), &["busy"]).unwrap());
    let everybody = |p: &Player| {
        let mut all = p.0.world.query::<(&Customer, &Person)>();
        all.iter().filter(|(_, person)| person.is_idle()).count()
    };
    player.wait_for("a full queue", 25.0, |p| everybody(p) == 8);
    let mut places: Vec<_> = player
        .0
        .world
        .query_mut::<(&Customer, &Transform)>()
        .into_iter()
        .map(|(customer, place)| (customer.place.unwrap(), place.position))
        .collect();
    places.sort_by_key(|(place, _)| *place);
    for pair in places.windows(2) {
        assert_eq!(pair[0].0 + 1, pair[1].0);
        assert!(pair[0].1.distance(pair[1].1) > 0.4, "{pair:?}");
    }
}
