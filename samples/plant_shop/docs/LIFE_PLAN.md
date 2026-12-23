# Life plan: a solarpunk plant shop with days, a house, a farm and a city

**Read [FEEDBACK.md](FEEDBACK.md) too: newer wishes from the user, 23 Dec 2026. It wins where the two disagree.**

**Status, 23 Dec 2026: C0, stage 1, stage 2 and parts A and B of FEEDBACK.md are finished. Part B waits for the user's review. Next is part C.**
This file wins over `COSY_PLAN.md`. Numbers are first guesses, live in RON files, and get tuned by playing.

## 1. Decided by the user

| Question | Answer |
|---|---|
| Camera | **First person only.** The view from above and its controls are removed. No V |
| Engine | We keep our own. General things (walking in first person, light of day and night, going between places, footsteps) go into `crates/engine`. Things of this game stay in the sample |
| House | **There from the first day**, almost empty. The player improves and decorates it |
| Way to work | The shop is about 30 seconds on foot from the house |
| Time | A day runs by a clock. The shop closes in the evening, then there is free time at home. The player sleeps when they want |
| Work | **Done by the player's own hands.** That is the fun, so no robot does it for them |
| Cosy | No game over, nothing is lost by leaving, saving at any moment |
| Look | The drawn ink look and the colours of the shop. Solarpunk: green, warm, repaired things, plants on buildings, sun and water power |
| Order | All places first. Story and dialogue after that |
| Plants in the shop | **Every potted plant is real.** It has a name and a price, and can be carried and sold. An empty place stays empty until the player puts something there |
| Roof farm | **A place to walk on.** The player rides up in a lift, works there by hand and carries plants down |

**Not now, but don't block it:** story, dialogue, named friends, bills, chemistry, the in-game internet, the 3 other shops. So: people keep a stable
identity (`kind` and `look`), money goes through one place (`Books`), the computer has pages, and the street has room for 3 more doors.

**What this changes in the old plan**
- No V switch, so nothing has to work with two cameras.
- The house is no longer earned in 5 steps from a bare field. It stands from day 1, and improving it is part of stage 3.
- No folding bed in the ship.
- Watering pipes are placed by the player and are part of the farm. They take over dull work only after the player has built them by hand. The drone that
  packs and flies orders is dropped, and so are online orders: that is the in-game internet, which is "not now".
- The market comes after the farm, the city background last.

## 2. Stages

One at a time. Each place must really work before the next one starts: no empty buildings. Each ends with the usual checks, screenshots from eye height
looked at critically, the measured frame rate, a commit, and a **STOP for the user's OK**.

| Stage | The game gets | The engine gets | Done when |
|---|---|---|---|
| **1 First person** | Walking, looking, using, seeing what is in the hands. Everything of today's shop, also the roof farm. A shop that looks right from eye height | Plugin `FirstPerson`, catching the mouse, sliders in the settings, a body that only casts a shadow | A script plays whole days in both modes with nothing but keys and mouse movement, 20-second rule included |
| **2 Day and night** | A clock, opening and closing by hand, lamps in the evening, sleeping | Sun, sky and colours by time of day, blended between styles in the style file | 100 pretended days. Each hour has a picture. No day can get stuck |
| **A Real plants, a roof to walk on** | Every potted plant in the shop can be sold. A lift that the player rides to the roof farm, and work in the beds by hand | Lifts that carry whoever stands in them, solid things that move | Whole days by script, up and down the lift, in both modes. Old saves keep every plant and bed |
| **B Sky, weather, first simple city** | Moving clouds with shadows, weather that changes slowly, simple green towers and the giant tree around the roof | Clouds, rain, wetness, wind | Each weather has a picture. A setting turns it down |
| **C Looks and movement** | The weakest looking things made better, chosen by the user from pictures. Hands, customers, doors and plants move softly | Depends on what the user chooses | The user likes it |
| **3 House** | Bed, table with the daily paper and all old papers, solarpunk PC (seeds, decorations), a corner for a small dog (the dog comes later), placing furniture freely | Going between places, a user interface shown on an object | Every paper adds up to the money in the till. Nothing bought gets lost, also when the program is killed |
| **4 Street** | 30 seconds between house and shop: plants, neighbours' houses, view of the ocean | Shadows that follow the camera, water, drawing many equal things at once | Walked both ways by script. Smooth everywhere on the RTX 3050 |
| **5 Farm** | Soil beds, planting and harvesting by hand, a water tank, pipes that the player lays | Placing on a grid, if stage 3 has not brought it | Pots, roof farm and farm are each best at something, proven by a test. Water reaches exactly what is connected |
| **6 Market** | A few stalls with other seeds on other days | Probably nothing | Every seed can be bought within a week. A list says who sells what when |
| **7 City background, in detail** | A giant tree, green towers, ocean, boats and flying vehicles far away, sounds of people, water and wind | Moving things far away, sounds that belong to an area | The tree goes from ill to healthy by one number between 0 and 1 |

**Later:** the dog, story, dialogue, friends, and what is still good from the cosy plan (wishes, plant book, regulars, radio).

## 3. Stage 1: first person

- Eyes at 1.6 m. WASD and mouse. **E or click** uses what the dot in the middle points at, within arm's reach (2.4 m). Q puts away.
- What you hold is visible in front of you, with hands. Pouring, filling and planting move it.
- The mouse is caught while walking. It is **free at once** in every list and menu, and whenever the window loses the focus.
- A list closes with E, Q or Esc. While it is open, you stand still.
- Settings: mouse speed, field of view, head movement on or off (off at first).
- The keeper's own body is not drawn, but casts a shadow.
- An arrow for the tutorial that points to the edge of the picture when its goal is out of sight.
- "Automatic" frames are 60 in both modes. 30 is not enough when the whole picture turns.
- Asking for a plant from the roof while talking to a customer starts the lift at once. (Until part A. Now the player goes and gets it.)

**Old saved games** still load. The keeper stands where they stood and looks the way they looked.

**Result:** all of it holds. New in the shop: bars under the glass roof, a landscape with hills and trees outside (until the street and the city come), a
shelf at the bare end, and a grow lamp that hangs above eye height. Whoever comes very close to somebody steps back a little.

## 4. Stage 2: day and night

| Game time | Real time | What happens |
|---|---|---|
| morning | until the player opens | Water, plan. **The clock waits** until the sign says Open |
| 08:00 to 20:00 | 12 min (1 hour = 60 s) | Customers, growing. Golden light and lamps from 18:00 |
| 20:00 | | The shop closes. Whoever is in the queue is still served |
| 20:00 to 24:00 | 4 min, then the clock stands still | Free time |
| Sleep | a few seconds | The plants grow overnight, and the game saves |

Nobody is forced to bed. A clock hangs on the wall and is shown in a corner. The speed is a setting: calm (18 min), normal (12), short (8). Until the house
exists (stage 3), the player sleeps in a corner of the shop. Growing by real time while the program is closed is dropped.

**Result:** all of it holds.
- The sign by the door opens and closes the shop, also early, and it can be opened again the same day. The register orders seeds and things in the evening. The
  bunk in the left corner ends the day.
- In cosy, a night gives plants with water 6 minutes of growing. It makes no difference whether the player goes to bed early or stays up. Dry plants wait.
- A cosy day brings about 800 coins to somebody who plays without a mistake, in 12 minutes. That is half as much per minute as before there was a clock.
- Classic keeps its short days (4 minutes) and grows nothing at night, so it is as hard as before.
- Ten looks through the day: sunrise, day, golden light from 18:00, sunset at 19:36, stars, a moon that rises at about 20:45.

## 5. Part A: real plants, and a roof to walk on

**Plants in the shop**
- All 48 small pots that were only decoration are ordinary pots now, on 55 places that show themselves while a pot is carried.
- They came with the shop: 60% of the price of a plant that was grown by hand, like plants from the roof, and there is no second one when they are sold.
  So growing stays worth it, and the shop slowly gets the plants that the player has chosen.
- A finished plant on a shelf needs no water. Shelves are for showing, the workbench and the stands are for growing.
- The big ones on the floor and the ones on the ceiling grow in beds that are built in. The dot says "It has its roots here", and they are never for sale.

**The lift**
- A cabin with a window in its back wall, where the small plant lift was. Step in, press the button, the doors close, up it goes, and out onto the roof.
- Two boards in the cabin have places for six plants, so that one ride can bring seven down.
- Nobody loses their patience while it moves or while the player is on the roof.

**The roof**
- A wooden deck with railings behind the glass roof, with room for 6 beds, a table, seeds, a rain barrel with a can of its own, and a bench.
- **By hand:** put a seed in the soil, water the bed, cut the finished plant into a pot, carry it to the lift. Each bed has 3 places.
- A bed is slower than a pot, but it is wide: one pour waters all of it, it dries out slowly, and nothing dies there. Finished plants wait.
- Beds are built on the roof too: look at a free place and pay for the wood.
- The lists of the roof farm and the small lift are gone.

**Result:** all of it holds.
- Selling plants that the player had grown always worked. What could not be sold was the decoration.
- Growing stays worth it: a cosy day brings about 760 coins with pots and roof, and about 340 with the roof alone.
- Helping somebody from the roof takes up to 28 s with both rides, and up to 7 s without the roof. That is more than the 20 s from C0, which counted for a
  lift that brought the plant by itself. The limit for a ride is 45 s now.
- Old saves load. Beds and what grows in them move onto the deck, and the plants of the shop appear on their places.

## 6. Part B: sky, weather and a first simple city

**Clouds**
- They move with the wind. Where one stands between the sun and a place, that place is in shade: the ground, the roof and the light in the shop.

**Weather**
- Sunny, cloudy, windy, rain, and fog that only comes in the morning. One kind lasts some minutes, and the next one comes gradually. A new game starts sunny,
  and it never rains twice in a row.
- Rain falls only where nothing is above it. It runs down the window panes, makes the ground and the deck wet, and is heard louder on the roof.
- **Rain waters the beds on the roof**, never too much. Pots in the shop stay dry.
- Wind moves plants and grass more. On dark days the lamps come on.
- Weather is never bad for the player: nobody stays away, nothing breaks, no plant dies of it.

**First simple city**
- Around the shop, in the drawn style: small houses with green roofs near by, round towers with terraces full of plants behind them, one giant tree, and the
  ocean at the horizon. Windows shine at night, and go out one after the other.
- It is only a background. Stage 4 builds the street, and stage 7 the detailed city with boats and flying vehicles.

**Settings**
- "Clouds": with shadows, without shadows, none. "Weather": normal, gentle (half as strong), always sunny.

**Result**
- All of it is built. Nothing rains through a roof, and what got wet dries slowly afterwards.
- Heavy rain costs the graphics card about 1.7 ms per picture. The shop still draws 60 pictures per second at full HD.
- Houses, towers and trees far away cast no shadows yet, only clouds do. That comes with the street.
- Old saves load. Their weather starts sunny.

## 7. Part C: looks and movement

The user chose all five from pictures. It stays drawn with ink, in the colours of the shop, and never realistic.

1. **Customers.** Soft bodies with real shoulders, sleeves with folds, pockets, better hair. Faces that blink, smile and look at the player. They turn on
   their feet before they walk, start and stop gently, look at plants up and down, wait in different ways, point at what they want, pay with a coin, and
   show whether they are happy.
2. **Hands and water.** A hand with fingers that close around things, a sleeve with folds. Things glide into the hand, onto their place and to the
   customer, instead of jumping. Water is a curved stream from the can into the pot, with small splashes.
3. **Light.** Warmer shadows, above all in the morning, and clean edges without the brown rim. A little shade where things touch. Dust in the sunbeams.
   Water drops on plants that were just watered.
4. **Leafy plants.** Fewer and larger leaves in clear shapes, brighter greens. Plants move aside when somebody walks past.
5. **Plain surfaces.** Drawn wood grain, scratches and panel lines, and real details: screws, repaired patches, small signs, a few climbing plants.

Doors start and stop softly. The empty grass outside waits for the street.

**In the engine**, for every game: shade where things touch, dust, streams of water, drops on leaves, leaves that make room, shadow edges without a rim.
All of them are off unless a game asks for them, so the other samples look the same.

## 8. Stage 3: house

- **Paper of the day** on the table: what was sold, to whom, for how much, what was spent. Old papers go into a folder. All days are kept: under 1 KB each.
- **Computer:** a round screen in wood and brass, moss at the edge, leaves as keys. Pages: seeds (arrive next morning), decorations, papers.
- **Placing:** on a grid of 25 cm, turning in steps of 15 degrees, undo, red where it would block the way. Decoration never gives numbers, only looks.
- **Dog corner:** a basket, a bowl and a place for toys, which can be moved like furniture.

## 9. Stages 5 and 6: farm and market

| | Good for | Not good for |
|---|---|---|
| **Pots in the shop** | Best price and most stars. What a customer wants right now, raised by hand | Few places |
| **Roof farm** | Plants that wait until they are needed. Little water, no pots | 60% of the price, half the stars in classic, slow, few places |
| **Farm** | Many plants at once, twice as many per seed | A walk away, 80% of the price, work in the soil |

- Plot by plot: loosen, plant, water, harvest, each by hand. Starts with 6 plots, up to 24.
- **Tank:** collects rain and dew overnight. **Pipes:** laid from tile to tile, water flows only when there is a connection to the tank.
- **Market:** 3 of the 6 kinds of seed each day, cheaper than on the computer and in your hands at once. Sometimes a rare one.

## 10. Risks

| Risk | Answer |
|---|---|
| **Size.** This is several times the shop of today | Every stage makes a better game by itself |
| Models look plain from close up | Stage 1 shows it early and lists the models that need work most |
| Too much to do at once | The farm, pipes and decorating are there, but nothing asks for them in the first days |
| Outside costs too much GPU time | Measured in stage 4, before the farm and the city are built on top |
| Leaving in the middle of anything | Every new thing goes into the tests that save at random moments |
