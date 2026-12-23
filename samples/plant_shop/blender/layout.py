"""Where everything is. Each empty places the prefab with its name."""
import math
import random

import bpy

from furniture import LAMPS, POTS, cable
from ship import AROUND, DOOR_X, GROUND, WINDOW_TO, floor_edge, inside, surface

LIGHT_PLANTS = ("star_cactus", "comet_lily", "ribbon_palm")
# How far back the string of lights hangs.
STRING = 0.0
SHADE_PLANTS = ("moon_fern", "star_ivy", "cloud_leaf")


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


def potted(pot, plant, stage, x, y, z, rng, scale=1.0):
    turn = rng.uniform(0, 360)
    put(pot, x, y, z, turn, scale)
    put(f"{plant}_{stage}", x, y, z + POTS[pot][2] * scale, turn, scale)


def layout():
    rng = random.Random(21)
    for name in ("ship", "ship_window", "room"):
        put(name, 0, 0)
    put("ground", 0, 0, GROUND)
    put("meadow", 0, 0, GROUND)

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
    put("crate", 2.0, wall(2.0, 0.3) - 0.42, 0, 6)
    put("crate", 2.03, wall(2.0, 0.3) - 0.44, 0.34, -9)

    # The back wall.
    door = wall(DOOR_X, 0.3) - 0.16
    put("door", DOOR_X, door)
    for side in (-1, 1):
        put("door_panel", DOOR_X + side * 0.305, door + 0.03)
    # The lift stands free of the wall, which leans inwards at the top.
    lift = min(wall(0.72, z) for z in (0.1, 1.0, 1.9)) - 0.3
    put("farm_lift", 0.72, lift)
    put("farm_lift_platform", 0.72, lift, 0.7)
    put("pipes", 1.95, wall(1.95, 1.4) - 0.0, 1.45, 0, 0.8)
    for x in (-2.18, -0.72):
        y = wall(x, 1.1)
        put("wall_shelf", x, y, 1.05)
        for i in range(5):
            plant = SHADE_PLANTS[(i + (x > -1)) % 2] if i % 2 else "star_cactus"
            potted("pot_small", plant, 2 + (i * 2 + 1) % 3, x - 0.5 + 0.25 * i, y - 0.15, 1.085, rng)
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

    # The left end, above the soil and the water. Its own dice, so that everything else stays as it was.
    ends = random.Random(5)
    put("wall_shelf", -5.36, 0.12, 1.42, 90)
    for i, plant in enumerate(("moon_fern", "star_cactus", "comet_lily", "moon_fern", "star_cactus")):
        potted("pot_small", plant, 2 + i % 3, -5.21, -0.38 + 0.25 * i, 1.455, ends)
    put("strip_light", -5.4, 0.12, 2.0, 90)

    # Shelves at the right end.
    for y in (-0.72, 0.86):
        put("shelf", 4.72, y, 0, -90)
        for board, z in enumerate((0.35, 0.85, 1.35)):
            for i in range(4):
                plant = (LIGHT_PLANTS + SHADE_PLANTS)[(board * 4 + i + (y > 0) * 2) % 5]
                stage = 1 + rng.randrange(4)
                size = "pot_medium" if board == 0 and i % 2 else "pot_small"
                potted(size, plant, stage, 4.72, y - 0.54 + 0.36 * i, z, rng, 0.92)

    # Light above them.
    for y in (-0.72, 0.86):
        put("strip_light", 5.05, y, 1.95, -90)

    # Two rows of plants along the window.
    for x in (-1.95, 1.95):
        put("window_bench", x, -1.98)
        for i in range(9):
            plant = LIGHT_PLANTS[i % 3] if i % 4 else "moon_fern"
            stage = (4, 3, 4, 2, 4, 3, 1, 4)[(i + (x > 0) * 3) % 8]
            large = 1.2 if stage == 4 else 1.05
            if x < 0 < i:
                # Low ones, because the sunny stands are behind them.
                plant, stage, large = ("star_cactus", "moon_fern")[i % 2], (3, 1, 4, 2)[i % 4], 0.9
            size = "pot_medium" if stage > 2 else "pot_small"
            potted(size, plant, stage, x - 1.6 + 0.4 * i, -1.98 + (0.13 if i % 2 else -0.12), 0.48, rng, large)

    # On the counter and the bench.
    potted("pot_small", "comet_lily", 4, 0.0, 0.34, 0.96, rng)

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

    # Large ones on the floor.
    # Two more stood where the bunk is now. The dice still count them, so that all others stay as they were.
    for _ in range(2):
        rng.uniform(0, 360)
    potted("pot_large", "cloud_leaf", 4, 4.05, 1.72, 0, rng, 1.1)
    potted("pot_large", "ribbon_palm", 3, 1.35, floor_edge(1.3) - 0.35, 0, rng)
    potted("pot_medium", "moon_fern", 4, -3.45, -1.3, 0, rng, 1.1)
    potted("pot_large", "cloud_leaf", 3, 4.2, -1.75, 0, rng)

    for x, stage in ((-2.95, 4), (-0.1, 3), (1.7, 4), (3.9, 4)):
        p = inside(x, WINDOW_TO + 0.42)
        put("pot_hanging", x, p.y, p.z, rng.uniform(0, 360))
        put(f"star_ivy_{stage}", x, p.y, p.z - 0.62, rng.uniform(0, 360))

    # On the roof and around the ship.
    def roof(name, x, t, turn=0.0, scale=1.0, sink=0.05):
        p, _ = surface(x, t)
        put(name, x, p.y, p.z - sink, turn, scale)
        return p
    back = WINDOW_TO + 1.05
    roof("roof_unit", -2.5, back + 0.3, 2, 0.95, 0.2)
    roof("antenna", -0.3, back + 0.6)
    # Keeps the turns of everything below as they were.
    for _ in range(3):
        rng.uniform(0, 360)
    # The farm. The scene file numbers the beds.
    front = WINDOW_TO + 0.5
    for x, t in ((-0.62, front), (0.5, front), (1.62, front), (2.74, front), (3.8, front), (1.06, front + 0.75)):
        roof("farm_bed", x, t, 0, 1.0, -0.1)
    for x, y, turn in ((4.4, -5.0, 8), (-7.6, -2.6, 75), (-0.6, -5.7, -3), (7.8, 1.4, 80), (4.6, 5.0, -5), (1.0, 5.6, 4), (8.4, -3.0, 60)):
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
