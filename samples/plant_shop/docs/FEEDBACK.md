# Feedback and decisions from the user, 23 Dec 2026

Written in the user's planning chat, for the session that builds the game. The user played the unfinished first person build and asked for the changes
below. **Where this file and LIFE_PLAN.md or COSY_PLAN.md disagree, this file wins.** Move each point into LIFE_PLAN.md when you start on it, and tick it
here when it is done and committed.

"Proposal" marks details that the planning chat suggested. The user can still change them.

## Decided

- We stay with our own engine. No Unreal, no Godot. General things go in `crates/engine`, game things in `samples/plant_shop`.
- All places are built first. The full story and the dialogue come after.
- First person only. The view from above goes away completely.
- The shop is a short walk from the house (about 30 seconds).
- The giant tree can change slowly from ill to healthy. The story will use that later.

## Order of the stages

| Stage | What |
|---|---|
| 1 | First person, **plus part A below** |
| 2 | Day and night, **plus part B: sky, weather, first simple city** |
| 3 | **New, part C: looks and movement** |
| 4 | House (was 3) |
| 5 | Street (was 4) |
| 6 | Farm (was 5) |
| 7 | Market (was 6) |
| 8 | City background in detail (was 7) |
| later | Story, friends, dialogue, the dog, bills, chemistry, the in-game internet, 3 more shops |

If stage 1 is already committed when you read this, do part A first, as its own small stage, before stage 2.

## A. Before stage 2

- [x] **Sell the plants that stand in the shop.** Today many of them are only decoration. Every potted plant in the shop becomes real: look at it, see its
  name and price, pick it up, put it down, sell it. An empty place stays empty until the player puts a plant there.
  - Proposal: big plants that grow in the ground stay decoration, but the difference is easy to see.
  - Proposal: keep the balance fair, so that these plants do not make growing useless.
  - Check too that customers take plants the player grew. The user wrote "I can't sell these plants that are there in the shop", which most likely means the
    decoration, but it could be a mistake in selling.
- [x] **A lift the player rides up to the roof farm.** Step in, press a button, doors close, it goes up, walk out onto the roof.
  - The roof becomes a place to walk on: railings, the beds, a view. Planting, care and harvest happen there by hand, and plants are carried down.
  - Proposal: this replaces the roof farm menu. The small plant lift may stay if it is still useful.
  - This changes the section of LIFE_PLAN.md where the roof farm is used through the plant lift.

## B. Stage 2: day and night, sky and weather

- [x] Day and night by the clock, as LIFE_PLAN.md describes it. The user missed this most.
- [x] Moving clouds with shadows on the ground.
- [x] Weather. Proposal: sunny, cloudy, windy, rain, fog in the morning, changing slowly. Rain runs down the glass, makes the ground wet and waters the
  roof farm. Wind moves the plants more.
- [x] Buildings outside the windows and around the roof. Proposal: simple green solarpunk towers and houses, the giant tree and the ocean far away, lights
  at night, in the drawn style. Stage 8 brings the detailed version.
- [x] Clouds and weather can be turned down in the settings.

## C. Stage 3: looks and movement

- [ ] **Graphics.** Better models and materials for what is seen from close up, softer and warmer light, better shadows, small details such as dust in the sun
  and water drops. Keep the drawn ink look and the shop's colours. Not realistic.
- [ ] **Animation.** Customers walk, turn, look at plants, wait, point, pay and react naturally. The hands show picking up, watering, planting, cutting and
  giving. Doors, lift and plants move softly.
- [ ] Before starting: show the user screenshots of the 5 weakest looking things, with a proposal for each, and let them choose.

## How to work

- One stage at a time. At the end of each: test, screenshots from eye height looked at critically, measured frame rate, commit, the command to run it, 3 to
  5 lines on what to try. Then stop and wait for the user's OK.
- It has to run smoothly on the user's laptop: RTX 3050 with 6 GB, 16 GB of memory.
- Old saved games still load, or the user is told clearly before that breaks.
- If something is unclear, ask one short question with a proposal. Simple words: the user is not a programmer.
