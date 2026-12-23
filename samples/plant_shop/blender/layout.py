"""Where everything is. Each empty places the prefab with its name."""
import math
import random

import bpy

from city import BUILDINGS, height
from furniture import LAMPS, cable
from roof import DECK, SPOTS, STEP
from ship import AROUND, DOOR_X, GROUND, LIFT_X, LIFT_Y, WINDOW_TO, inside

# The plants that came with the shop, one letter for each. A place without one is free for the player's own.
KINDS = {"f": "moon_fern", "c": "star_cactus", "i": "creeping_ivy", "l": "comet_lily", "b": "cloud_leaf", "p": "ribbon_palm"}
# How far back the string of lights hangs.
STRING = 0.0


def put(name, x, y, z=0.0, turn=0.0, scale=1.0):
    # Blender adds .001 and so on to repeated names. The engine ignores that.
    empty = bpy.data.objects.new(name, None)
    bpy.context.collection.objects.link(empty)
    empty.location, empty.rotation_euler = (x, y, z), (0, 0, math.radians(turn))
    empty.scale = (scale,) * 3


def wall(x, z):
    """How far back the inside of the back wall is at this height."""
    steps = [inside(x, t / 100) for t in range(round(WINDOW_TO * 100) + 40, round(AROUND * 100) - 100, 4)]
    return min(steps, key=lambda p: abs(p.z - z) + (0 if p.y > 0 else 9)).y


def stock(kind, spot, x, y, z, turn):
    """A place for a pot, and what stands there on the first day."""
    put(spot, x, y, z)
    if kind in KINDS:
        put("stock_" + KINDS[kind], x, y, z, turn)


def lift():
    """The lift behind the hull: what stands still, the cabin, and what goes up and down with it."""
    put("lift_portal", LIFT_X, LIFT_Y)
    put("lift_shaft", LIFT_X, LIFT_Y)
    put("lift_house", LIFT_X, LIFT_Y, DECK)
    put("lift_cabin", LIFT_X, LIFT_Y)
    for side in (-1, 1):
        put("lift_door", LIFT_X + side * 0.28, LIFT_Y - 0.585)
    put("lift_button", LIFT_X - 0.12, LIFT_Y + 0.5, 1.0)
    for z in SPOTS:
        for i in range(3):
            put("cabin_spot", LIFT_X + 0.64, LIFT_Y - 0.36 + 0.37 * i, z)


def roof():
    """Everything on the deck above the shop."""
    put("deck", 0, 0, DECK)
    for x, y in ((-1.98, 3.3), (-3.7, 3.3), (3.45, 3.3), (-1.98, 4.95), (-3.7, 4.95), (3.45, 4.95)):
        put("bed_site", x, y, DECK)
        for i in (-1, 0, 1):
            put("plot", x + i * STEP, y, DECK + 0.4)
    put("roof_table", 2.5, 1.78, DECK)
    for i in range(4):
        put("roof_spot", 1.96 + 0.36 * i, 1.78, DECK + 0.83)
    put("seed_box", 3.85, 1.75, DECK, 180)
    put("rain_barrel", -1.05, 1.78, DECK)
    put("watering_can", -0.42, 1.76, DECK + 0.32, 200)
    put("roof_bench", -3.3, 1.75, DECK, 180)
    # Light for the evening, between two posts.
    for side in (-1, 1):
        put("light_post", side * 4.42, 2.45, DECK, 90 * side)
    put("light_string", 0, 2.45, DECK)
    for x in (-3.0, 3.0):
        put("hanging_lamp", x, 2.45, DECK + cable(x))


def outside():
    """What can be seen from the shop and the roof. Nobody can go there yet."""
    for name in ("meadow", "sea"):
        put(name, 0, 0, GROUND)
    for i, (name, angle, radius, scale) in enumerate(BUILDINGS):
        a = math.radians(angle)
        x, y, z = radius * math.cos(a), radius * math.sin(a), GROUND + height(radius, a)
        # The front looks towards the shop, or a little past it.
        turn = angle - 90 + (i * 47 % 50 - 25)
        put(name, x, y, z, turn, scale)
        if name == "giant_tree":
            put("giant_crown", x, y, z, turn, scale)
        # Lights are models of their own. Some people go to bed later than others.
        put(name + "_lights" + ("", "_late", "_night")[i % 3], x, y, z, turn, scale)


def layout():
    rng = random.Random(21)
    for name in ("ship", "ship_window", "room"):
        put(name, 0, 0)
    put("ground", 0, 0, GROUND)
    outside()

    # Where the work is done.
    put("workbench", -1.65, 0.2)
    put("counter", 0.6, 0.2)
    put("register", 1.12, 0.26, 0.96, 12)
    put("keeper", -1.75, 0.98)
    put("watering_can", -2.55, -0.04, 0.87, 20)
    put("seed_cabinet", -3.65, wall(-3.65, 1.0) - 0.42)
    put("water_tank", -4.68, 0.95, 0, 60)
    put("soil_bin", -3.75, 0.1, 0, 78)
    put("compost_bin", -2.55, wall(-2.5, 0.5) - 0.4)
    put("crate", 1.98, wall(2.0, 0.3) - 0.42, 0, 6)
    put("crate", 2.0, wall(2.0, 0.3) - 0.44, 0.34, -9)

    # The back wall.
    door = wall(DOOR_X, 0.3) - 0.16
    put("door", DOOR_X, door)
    for side in (-1, 1):
        put("door_panel", DOOR_X + side * 0.305, door + 0.03)
    lift()
    put("pipes", 2.1, wall(2.1, 1.4) - 0.0, 1.45, 0, 0.8)
    for x, kinds in ((-2.18, "fcif"), (-0.72, "cf-c")):
        y = wall(x, 1.1)
        put("wall_shelf", x, y, 1.05)
        # One more number than plants: there once were five.
        turns = [rng.uniform(0, 360) for _ in range(5)]
        for i, kind in enumerate(kinds):
            stock(kind, "shady_place", x - 0.48 + 0.32 * i, y - 0.16, 1.07, turns[i])
    for x, z in ((-2.18, 1.72), (-0.72, 1.72), (-0.72, 0.42), (-3.65, 1.78)):
        put("strip_light", x, wall(x, z) - 0.01, z)

    put("mat", 3.05, wall(3.05, 0.3) - 0.95)
    put("rug", 2.75, -0.15)

    for x in (-2.18, -0.72, -3.55, 4.6):
        put("wall_parts", x, wall(x, 0.5) + 0.01, 0.12)

    # The clock, and the sign that opens the shop.
    clock = min(wall(2.02, z) for z in (1.65, 1.9, 2.15))
    for name in ("wall_clock", "clock_hour", "clock_minute"):
        put(name, 2.02, clock, 1.9)
    bracket = wall(4.02, 1.86)
    put("sign_bracket", 4.02, bracket, 1.86)
    put("sign", 4.02, bracket - 0.27, 1.86)

    # Light for the evening.
    put("light_string", 0, STRING)
    for x in LAMPS:
        put("hanging_lamp", x, STRING, cable(x))

    # Where the keeper sleeps until there is a house, and where they get up.
    put("bunk", -4.84, -0.8)
    put("bed_lamp", -5.1, -1.66, 0.7)
    put("wake", -4.05, -0.75, 0, 90)

    # The left end, above the soil and the water.
    put("wall_shelf", -5.36, 0.12, 1.42, 90)
    for i, kind in enumerate("fci-"):
        stock(kind, "place", -5.21, -0.36 + 0.32 * i, 1.44, 100 * i)
    put("strip_light", -5.4, 0.12, 2.0, 90)

    # Shelves at the right end. The tall ones are at the top.
    for y, boards in ((-0.72, ("ifcf", "cfic", "lb-l")), (0.86, ("fc-i", "icff", "p-cf"))):
        put("shelf", 4.72, y, 0, -90)
        for z, kinds in zip((0.35, 0.85, 1.35), boards):
            for i, kind in enumerate(kinds):
                rng.randrange(4)
                stock(kind, "place", 4.72, y - 0.54 + 0.36 * i, z, rng.uniform(0, 360))

    # Light above them.
    for y in (-0.72, 0.86):
        put("strip_light", 5.05, y, 1.95, -90)

    # Two rows of plants along the window. Those on the left are low, because the sunny stands are behind them.
    for x, kinds in ((-1.95, "fcfc-cfcf"), (1.95, "bfclf-clf")):
        put("window_bench", x, -1.98)
        for i, kind in enumerate(kinds):
            stock(kind, "sunny_place", x - 1.6 + 0.4 * i, -1.98 + (0.13 if i % 2 else -0.12), 0.48, rng.uniform(0, 360))

    # On the counter.
    stock("l", "counter_spot", 0.0, 0.34, 0.96, rng.uniform(0, 360))

    # Pots that the player works with, and the places where they can stand.
    for x in (-2.49, -2.07, -1.65, -1.23, -0.81):
        put("spot", x, 0.4, 0.87)
        put("grow_pot", x, 0.4, 0.87)
    for x in (0.5, 0.84):
        put("spot", x, 0.36, 0.96)

    # Where customers come in, where they enter the room, and where they queue. The scene file numbers them.
    put("entrance", DOOR_X, door + 0.2)
    put("inside", DOOR_X, door - 0.75)
    for x, y in ((0.55, -0.72), (1.25, -0.82), (1.95, -0.72), (2.5, -0.3), (2.35, 0.35), (2.95, 0.75), (3.6, 0.45), (3.55, -0.3)):
        put("queue", x, y)

    # Where customers look around first. Each empty looks at what they look at.
    for x, y, turn in ((4.0, -0.95, 90), (4.0, 0.75, 90), (2.3, -1.3, 0), (3.15, -1.3, 0), (1.35, 1.25, 180)):
        put("browse", x, y, 0, turn)

    # Things that can be bought. They only appear then, and so do the places for pots on them.
    for name, x, y in (("sunny_stand_a", -2.4, -1.15), ("sunny_stand_b", -0.7, -1.15), ("shady_shelf", -1.1, wall(-1.1, 0.3) - 0.24)):
        put(name, x, y)
        for i in range(4):
            put(name + "_spot", x - 0.555 + 0.37 * i, y, 0.45)
    put("grow_lamp", -1.65, 0.56, 0.87)
    put("sprinkler_bench", -1.62, 0.1, 0.87)
    put("sprinkler_window", -1.55, -1.15)

    # Large ones that grow in the floor and the ceiling. They belong to the ship, so nobody can buy them.
    for _ in range(6):
        rng.uniform(0, 360)
    for plant, x, y, turn, scale in (("cloud_leaf", 4.05, 1.72, 40, 1.15), ("ribbon_palm", -3.45, -1.3, 0, 1.0), ("cloud_leaf", 4.2, -1.7, 200, 1.0)):
        put("floor_bed", x, y)
        put("rooted_" + plant, x, y, 0.12, turn, scale)
    for x in (-2.95, -0.1, 1.7, 3.9):
        p = inside(x, WINDOW_TO + 0.42)
        put("ceiling_bed", x, p.y, p.z, rng.uniform(0, 360))
        put("rooted_ivy", x, p.y, p.z - 0.1, rng.uniform(0, 360))

    roof()
    # Keeps the turns of everything below as they were.
    for _ in range(3):
        rng.uniform(0, 360)
    for x, y, turn in ((4.4, -5.0, 8), (-7.6, -2.6, 75), (-0.6, -5.7, -3), (7.8, 1.4, 80), (5.4, 7.6, -5), (-2.4, 7.9, 4), (8.4, -3.0, 60)):
        put("planter", x, y, GROUND, turn, 1.25)
        c, s = math.cos(math.radians(turn)), math.sin(math.radians(turn))
        for i, plant in enumerate(("shrub", "cloud_leaf_4", "shrub", "moon_fern_4")):
            d = -1.05 + 0.7 * i
            size = {"shrub": 1.0, "cloud_leaf_4": 2.0, "moon_fern_4": 2.0}[plant] * rng.uniform(0.85, 1.15)
            put(plant, x + d * c * 1.2, y + d * s * 1.2, GROUND + 0.5, rng.uniform(0, 360), size)
    for i in range(16):
        a = math.radians(-20 + i * 14 + rng.uniform(-5, 5))
        r = rng.uniform(10, 14)
        put("shrub", r * math.cos(a) + 1, r * math.sin(a) * 0.8, GROUND - 0.05, rng.uniform(0, 360), rng.uniform(1.4, 2.6))
