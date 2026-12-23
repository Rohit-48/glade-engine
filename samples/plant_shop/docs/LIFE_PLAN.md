# Life plan: a solarpunk plant shop with days, a house, a farm and a city

**Status: rewritten on 23 Dec 2026 after the user's message "build all the places first". C0 and stage 1 are approved. Stage 2 is finished and waits for the user's OK.**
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
| **3 House** | Bed, table with the daily paper and all old papers, solarpunk PC (seeds, decorations), a corner for a small dog (the dog comes later), placing furniture freely | Going between places, a user interface shown on an object | Every paper adds up to the money in the till. Nothing bought gets lost, also when the program is killed |
| **4 Street** | 30 seconds between house and shop: plants, neighbours' houses, view of the ocean | Shadows that follow the camera, water, drawing many equal things at once | Walked both ways by script. Smooth everywhere on the RTX 3050 |
| **5 Farm** | Soil beds, planting and harvesting by hand, a water tank, pipes that the player lays | Placing on a grid, if stage 3 has not brought it | Pots, roof farm and farm are each best at something, proven by a test. Water reaches exactly what is connected |
| **6 Market** | A few stalls with other seeds on other days | Probably nothing | Every seed can be bought within a week. A list says who sells what when |
| **7 City background** | A giant tree, green towers, ocean, boats and flying vehicles far away, sounds of people, water and wind | Moving things far away, sounds that belong to an area | The tree goes from ill to healthy by one number between 0 and 1 |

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
- Asking for a plant from the roof while talking to a customer starts the lift at once. The player walks there and takes it.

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

## 5. Stage 3: house

- **Paper of the day** on the table: what was sold, to whom, for how much, what was spent. Old papers go into a folder. All days are kept: under 1 KB each.
- **Computer:** a round screen in wood and brass, moss at the edge, leaves as keys. Pages: seeds (arrive next morning), decorations, papers.
- **Placing:** on a grid of 25 cm, turning in steps of 15 degrees, undo, red where it would block the way. Decoration never gives numbers, only looks.
- **Dog corner:** a basket, a bowl and a place for toys, which can be moved like furniture.

## 6. Stages 5 and 6: farm and market

| | Good for | Not good for |
|---|---|---|
| **Pots in the shop** | Best price and most stars. What a customer wants right now, raised by hand | Few places |
| **Roof farm** | Always something ready when nothing else is. No work | 60% of the price, half the stars in classic, few plants |
| **Farm** | Many plants at once, twice as many per seed | A walk away, 80% of the price, work in the soil |

- Plot by plot: loosen, plant, water, harvest, each by hand. Starts with 6 plots, up to 24.
- **Tank:** collects rain and dew overnight. **Pipes:** laid from tile to tile, water flows only when there is a connection to the tank.
- **Market:** 3 of the 6 kinds of seed each day, cheaper than on the computer and in your hands at once. Sometimes a rare one.

## 7. Risks

| Risk | Answer |
|---|---|
| **Size.** This is several times the shop of today | Every stage makes a better game by itself |
| Models look plain from close up | Stage 1 shows it early and lists the models that need work most |
| Too much to do at once | The farm, pipes and decorating are there, but nothing asks for them in the first days |
| Outside costs too much GPU time | Measured in stage 4, before the farm and the city are built on top |
| Leaving in the middle of anything | Every new thing goes into the tests that save at random moments |
