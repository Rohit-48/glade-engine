"""The deck above the shop with everything on it, and the lift that goes there. Origins are on the floor, in the
middle. All of them face -Y."""
import math
import random

from furniture import CREAM, DARK, GREEN_LIGHT, METAL, ORANGE, SOIL, TERRACOTTA, WARM_LIGHT, WOOD
from ship import GROUND, LIFT_X, LIFT_Y
from shapes import TAU, Model

# How high the deck is above the floor of the shop, and its edges.
DECK = 3.5
LEFT, RIGHT, FRONT, BACK = -4.65, 4.65, 1.35, 5.7
# The way for the cabin through the deck, seen from its middle: half the width, and how far it goes to the front and back.
HOLE_X, HOLE_FRONT, HOLE_BACK = 0.87, 0.66, 0.66
# Heights of the two boards in the cabin, where pots stand.
SPOTS = (0.45, 1.12)
# From one plant in a bed to the next.
STEP = 0.52
DARK_WOOD, PALE_WOOD = ("wood_dark", "#8a5f3b"), ("wood_pale", "#c79a68")


def solid(name, boxes):
    """What people bump into, in place of what they see."""
    m = Model()
    white = m.mat("solid", "#ffffff")
    for at, size in boxes:
        m.box(at, size, white, 0)
    m.build("col_" + name)


def deck():
    """Planks on pillars behind the ship, with a railing. The lift comes through a hole in it."""
    m = Model()
    rng = random.Random(4)
    planks = [m.mat("plank" + str(i), c) for i, c in enumerate(("#b98a5c", "#ad7f53", "#c29566"))]
    beam, rail, metal = m.mat(*DARK_WOOD), m.mat(*PALE_WOOD), m.mat(*METAL)
    hole = (LIFT_X - HOLE_X, LIFT_X + HOLE_X, LIFT_Y - HOLE_FRONT, LIFT_Y + HOLE_BACK)
    rows = 15
    wide = (BACK - FRONT) / rows
    for row in range(rows):
        y = FRONT + wide * (row + 0.5)
        spans = [(LEFT, RIGHT)]
        if y + wide / 2 > hole[2] + 0.02 and y - wide / 2 < hole[3] - 0.02:
            spans = [(LEFT, hole[0]), (hole[1], RIGHT)]
        for start, end in spans:
            # Two planks after each other, and never the same joint twice in a row.
            joint = start + (end - start) * rng.uniform(0.3, 0.7)
            for a, b in ((start, joint), (joint, end)):
                m.box(((a + b) / 2, y, -0.06), (b - a - 0.012, wide - 0.014, 0.06), planks[rng.randrange(3)], 0.006, segments=1)
    for y in (FRONT + 0.12, BACK - 0.12):
        m.box((0, y, -0.2), (RIGHT - LEFT, 0.12, 0.14), beam, 0.01)
    for x in (LEFT + 0.1, -2.4, hole[0] - 0.08, hole[1] + 0.08, 3.0, RIGHT - 0.1):
        m.box((x, (FRONT + BACK) / 2, -0.2), (0.1, BACK - FRONT, 0.14), beam, 0.01)
    for x in (LEFT + 0.15, -1.7, 2.9, RIGHT - 0.15):
        m.box((x, BACK - 0.12, GROUND - DECK), (0.14, 0.14, DECK - GROUND - 0.2), beam, 0.015)
        m.box((x, BACK - 0.12, GROUND - DECK), (0.26, 0.26, 0.2), metal, 0.03)
    # In front it rests on the hull.
    for x in (-4.0, -2.0, 0.0, 2.0, 4.0):
        m.tube([(x, FRONT + 0.12, -0.5), (x, FRONT + 0.12, -0.15)], 0.05, metal, 10)

    # The railing: posts, a broad rail to lean on, and ropes below it.
    corners = [(LEFT, FRONT), (RIGHT, FRONT), (RIGHT, BACK), (LEFT, BACK)]
    for i, (x0, y0) in enumerate(corners):
        x1, y1 = corners[(i + 1) % 4]
        long = math.hypot(x1 - x0, y1 - y0)
        count = round(long / 1.16)
        turn = 0 if i % 2 == 0 else 90
        for k in range(count):
            m.box((x0 + (x1 - x0) * k / count, y0 + (y1 - y0) * k / count, -0.1), (0.07, 0.07, 1.1), beam, 0.012)
        m.box(((x0 + x1) / 2, (y0 + y1) / 2, 1.0), (long + 0.12, 0.13, 0.045), rail, 0.012, (0, 0, turn))
        for z in (0.12, 0.34, 0.56, 0.78):
            m.tube([(x0, y0, z), (x1, y1, z)], 0.012, m.mat("rope", "#c9b58a"), 6)
    m.build("deck")

    middle, deep = (FRONT + BACK) / 2, BACK - FRONT
    boxes = [(((LEFT + hole[0]) / 2, middle, -0.1), (hole[0] - LEFT, deep, 0.1)), (((hole[1] + RIGHT) / 2, middle, -0.1), (RIGHT - hole[1], deep, 0.1))]
    for a, b in ((FRONT, hole[2]), (hole[3], BACK)):
        boxes.append(((LIFT_X, (a + b) / 2, -0.1), (2 * HOLE_X, b - a, 0.1)))
    for y in (FRONT, BACK):
        boxes.append(((0, y, -0.1), (RIGHT - LEFT, 0.1, 1.8)))
    for x in (LEFT, RIGHT):
        boxes.append(((x, middle, -0.1), (0.1, deep, 1.8)))
    solid("deck", boxes)


def lift_portal():
    """The way from the shop into the lift, through both walls of the hull. The origin is that of the cabin."""
    m = Model()
    frame, dark, orange = m.mat("rib", "#9aabb8"), m.mat(*DARK), m.mat(*ORANGE)
    for side in (-1, 1):
        m.box((side * 0.66, -0.91, -0.2), (0.2, 0.56, 2.42), frame, 0.03)
        m.box((side * 0.555, -0.91, 0.02), (0.02, 0.4, 2.0), orange, 0)
    m.box((0, -0.91, 2.08), (1.52, 0.56, 0.24), frame, 0.03)
    m.box((0, -0.9, -0.24), (1.2, 0.6, 0.244), m.mat("floor_plate", "#aeb0ae"), 0)
    # An arrow that points up, on a small sign with a light below it.
    m.box((0, -1.205, 2.105), (0.44, 0.02, 0.17), m.mat(*CREAM), 0.008)
    for i in range(5):
        m.box((0, -1.218, 2.215 - 0.018 * i), (0.03 + 0.04 * i, 0.01, 0.015), orange, 0)
    m.box((0, -1.218, 2.125), (0.045, 0.01, 0.03), orange, 0)
    m.box((0, -1.19, 2.07), (0.8, 0.02, 0.02), m.mat(*GREEN_LIGHT), 0)
    m.build("lift_portal")
    solid("lift_portal", [((side * 0.66, -0.91, -0.2), (0.2, 0.56, 2.42)) for side in (-1, 1)]
          + [((0, -0.9, -0.24), (1.4, 0.6, 0.244)), ((0, -0.91, 2.08), (1.52, 0.56, 0.24))])


def lift_cabin():
    """Wood and open sides, so that whoever rides can look out. Two boards on the right carry pots."""
    m = Model()
    wood, dark_wood, cream, metal = m.mat(*WOOD), m.mat(*DARK_WOOD), m.mat(*CREAM), m.mat(*METAL)
    for i in range(6):
        m.box((-0.685 + 0.274 * i, 0, -0.05), (0.268, 1.2, 0.05), wood if i % 2 else m.mat(*PALE_WOOD), 0.004, segments=1)
    m.box((0, 0, -0.12), (1.66, 1.2, 0.07), metal, 0.01)
    # Corner posts, and slats up to the hips.
    for x in (-0.8, 0.8):
        for y in (-0.51, 0.57):
            m.box((x, y, 0), (0.06, 0.06, 2.2), dark_wood, 0.008)
        for z in (0.04, 0.24, 0.44, 0.64, 0.84):
            m.box((x * 1.01, 0.03, z), (0.025, 1.04, 0.17), wood, 0.006, segments=1)
        m.box((x, 0.03, 1.02), (0.055, 1.08, 0.04), cream, 0.01)
    for z in (0.04, 0.24, 0.44, 0.64, 0.84):
        m.box((0, 0.585, z), (1.56, 0.025, 0.17), wood, 0.006, segments=1)
    m.box((0, 0.575, 1.02), (1.6, 0.055, 0.04), cream, 0.01)
    # Next to the doors.
    for side in (-1, 1):
        m.box((side * 0.69, -0.525, 0), (0.24, 0.025, 2.2), cream, 0.008)
    m.box((0, -0.525, 2.08), (1.6, 0.03, 0.12), cream, 0.008)
    # The ceiling with a lamp in it.
    m.box((0, 0.02, 2.2), (1.68, 1.18, 0.07), cream, 0.02)
    m.lathe([(0.15, 2.17), (0.17, 2.19), (0.17, 2.21)], m.mat(*ORANGE), 24)
    m.lathe([(0.12, 2.155), (0.14, 2.17), (0.14, 2.175)], m.mat(*WARM_LIGHT), 24)
    for z in SPOTS:
        m.box((0.64, 0.02, z - 0.035), (0.31, 1.03, 0.035), m.mat(*PALE_WOOD), 0.008)
        m.box((0.485, 0.02, z - 0.02), (0.015, 1.03, 0.05), m.mat(*ORANGE), 0.004)
    # What the button stands on.
    m.box((-0.12, 0.52, 0.0), (0.1, 0.07, 1.0), metal, 0.01)
    m.build("lift_cabin")
    solid("lift_cabin", [((0, 0, -0.12), (1.66, 1.2, 0.12)), ((-0.8, 0.02, 0), (0.06, 1.16, 2.2)), ((0.8, 0.02, 0), (0.06, 1.16, 2.2)),
                         ((0, 0.58, 0), (1.66, 0.06, 2.2)), ((0.64, 0.02, 0), (0.31, 1.08, 1.2)), ((-0.12, 0.52, 0), (0.24, 0.12, 1.2)),
                         ((-0.69, -0.525, 0), (0.24, 0.03, 2.2)), ((0.69, -0.525, 0), (0.24, 0.03, 2.2))])


def lift_door():
    """One half. The upper part is open, so the world goes by behind it."""
    m = Model()
    frame, slat = m.mat(*CREAM), m.mat(*ORANGE)
    for x in (-0.255, 0.255):
        m.box((x, 0, 0.02), (0.05, 0.05, 2.04), frame, 0.008)
    for z, high in ((0.02, 0.1), (1.0, 0.07), (1.96, 0.1)):
        m.box((0, 0, z), (0.5, 0.045, high), frame, 0.006)
    for i in range(5):
        m.box((-0.19 + 0.095 * i, 0, 0.1), (0.085, 0.025, 0.92), slat, 0.005, segments=1)
    for x in (-0.085, 0.085):
        m.box((x, 0, 1.05), (0.016, 0.016, 0.93), m.mat(*METAL), 0)
    m.build("lift_door")
    solid("lift_door", [((0, 0, 0), (0.56, 0.05, 2.1))])


def lift_button():
    """A box with one large button, on the wall opposite the doors."""
    m = Model()
    m.box((0, 0, 0), (0.24, 0.1, 0.2), m.mat(*CREAM), 0.02, (-25, 0, 0))
    m.ball((0, -0.05, 0.125), (0.062, 0.032, 0.062), m.mat("glow.button", "#ffb35c"), 18, 10, (-25, 0, 0))
    m.build("lift_button")
    solid("lift_button", [((0, -0.01, -0.02), (0.3, 0.16, 0.28))])


def lift_shaft():
    """Four posts from the ground to the roof of the lift, with struts at the back and the sides."""
    m = Model()
    metal, dark = m.mat(*METAL), m.mat(*DARK)
    m.box((0, 0.05, GROUND), (2.2, 1.6, 1.05), m.mat("planter", "#b9b1a2"), 0.05)
    top = DECK + 2.4
    for x in (-0.96, 0.96):
        for y in (-0.47, 0.72):
            m.box((x, y, GROUND + 1.0), (0.07, 0.07, top - GROUND - 1.0), metal, 0.008)
    for z in (-0.3, 0.95, 2.35, DECK - 0.22):
        m.box((0, 0.72, z), (1.92, 0.05, 0.05), metal, 0)
        for x in (-0.96, 0.96):
            m.box((x, 0.12, z), (0.05, 1.2, 0.05), metal, 0)
    for a, b in ((-0.28, 0.97), (0.98, 2.36), (2.38, DECK - 0.2)):
        for x in (-0.96, 0.96):
            m.tube([(x, -0.44, a), (x, 0.69, b)], 0.014, dark, 6)
    # The rails that the cabin holds on to.
    for x in (-0.89, 0.89):
        m.box((x, 0.12, -0.3), (0.04, 0.05, top + 0.3), dark, 0)
    m.build("lift_shaft")


def lift_house():
    """Where the lift arrives on the roof. Its front hides the doors when they are open, and plants grow on top."""
    m = Model()
    rng = random.Random(9)
    cream, wood, orange = m.mat(*CREAM), m.mat(*WOOD), m.mat(*ORANGE)
    for side in (-1, 1):
        for i in range(4):
            m.box((side * (0.64 + 0.155 * i), -0.7, 0), (0.15, 0.05, 2.34), wood if i % 2 else m.mat(*PALE_WOOD), 0.006, segments=1)
        m.box((side * 0.575, -0.7, 0), (0.05, 0.09, 2.2), cream, 0.01)
    m.box((0, -0.7, 2.12), (1.2, 0.08, 0.22), cream, 0.015)
    m.box((0, -0.745, 2.2), (0.42, 0.015, 0.1), orange, 0.005)
    # Slats at the sides and the back, with gaps to look through.
    for z in (0.1, 0.42, 0.74, 1.06, 1.5, 1.94):
        for x in (-1.0, 1.0):
            m.box((x, 0.1, z), (0.03, 1.5, 0.14), wood, 0.006, segments=1)
        m.box((0, 0.79, z), (2.0, 0.03, 0.14), wood, 0.006, segments=1)
    # A green roof with a solar panel.
    m.box((0, 0.02, 2.34), (2.5, 1.75, 0.09), cream, 0.02)
    m.box((0, 0.02, 2.43), (2.36, 1.6, 0.05), m.mat(*SOIL), 0.01)
    greens = [m.mat("foliage.shrub_a", "#6d9348"), m.mat("foliage.shrub_b", "#557c42"), m.mat("foliage.shrub_c", "#86a856")]
    for i in range(150):
        x, y = rng.uniform(-1.14, 1.14), rng.uniform(-0.74, 0.78)
        if abs(x - 0.45) < 0.55 and abs(y) < 0.45:
            continue
        for _ in range(2):
            m.leaf((x, y, 2.47), rng.uniform(0, TAU), rng.uniform(0.5, 1.3), rng.uniform(0.1, 0.22), 0.06, 0.9, greens[rng.randrange(3)], steps=3, stiff=0.5)
    m.box((0.45, 0.0, 2.52), (0.95, 0.75, 0.03), m.mat("solar", "#2f4a78"), 0.006, (22, 0, 0))
    for x in (0.14, 0.45, 0.76):
        m.box((x, 0.0, 2.545), (0.012, 0.75, 0.01), m.mat(*METAL), 0, (22, 0, 0))
    for x in (0.1, 0.8):
        m.tube([(x, 0.3, 2.45), (x, 0.3, 2.66)], 0.015, m.mat(*DARK), 6)
    m.build("lift_house")
    solid("lift_house", [((side * 0.88, -0.7, 0), (0.64, 0.09, 2.4)) for side in (-1, 1)]
          + [((side * 1.0, 0.05, 0), (0.06, 1.55, 2.4)) for side in (-1, 1)] + [((0, 0.79, 0), (2.06, 0.06, 2.4))])


def farm_bed():
    """A raised bed for three plants in a row. The soil is at 0.4."""
    m = Model()
    wood, pale, dark = m.mat(*WOOD), m.mat(*PALE_WOOD), m.mat(*DARK_WOOD)
    for y in (-0.33, 0.33):
        for i in range(3):
            m.box((0, y, 0.02 + 0.138 * i), (1.66, 0.04, 0.132), pale if i % 2 else wood, 0.008)
    for x in (-0.81, 0.81):
        for i in range(3):
            m.box((x, 0, 0.02 + 0.138 * i), (0.04, 0.64, 0.132), pale if i % 2 else wood, 0.008)
        for y in (-0.31, 0.31):
            m.box((x * 0.985, y, 0), (0.07, 0.07, 0.46), dark, 0.01)
    m.box((0, 0, 0.1), (1.58, 0.62, 0.28), m.mat(*SOIL), 0.02)
    m.build("farm_bed")


def plot_soil():
    """The soil around one plant in a bed, a bit higher than the rest. It can be clicked in a wider circle."""
    m = Model()
    m.lathe([(0.24, -0.025), (0.19, -0.005), (0.1, 0.006), (0.01, 0.01)], m.mat(*SOIL), 20)
    m.build("plot_soil")
    m = Model()
    m.box((0, 0, -0.03), (STEP - 0.01, 0.6, 0.05), m.mat("solid", "#ffffff"), 0)
    m.build("col_plot_soil")


def bed_boards():
    """Boards that wait to become a bed. They lie on the deck."""
    m = Model()
    pale, wood = m.mat(*PALE_WOOD), m.mat(*WOOD)
    for i, (x, turn) in enumerate(((0.02, 2), (-0.03, -1), (0.04, 1))):
        m.box((x, -0.2 + 0.17 * i, 0), (1.55, 0.14, 0.035), wood if i % 2 else pale, 0.006, (0, 0, turn))
    for i, turn in enumerate((-4, 5)):
        m.box((-0.05 + 0.1 * i, -0.12 + 0.17 * i, 0.036), (1.3, 0.14, 0.035), pale if i % 2 else wood, 0.006, (0, 0, turn))
    m.ball((0.5, 0.22, 0.1), (0.27, 0.16, 0.13), m.mat("sack", "#d8c39a"), 14, 10, (0, 0, 12))
    m.build("bed_boards")
    solid("bed_boards", [((0, 0, 0), (1.7, 0.7, 0.16))])


def roof_table():
    """For potting. Four pots stand on it, at 0.83."""
    m = Model()
    wood, dark = m.mat(*PALE_WOOD), m.mat(*DARK_WOOD)
    for i in range(3):
        m.box((0, -0.17 + 0.17 * i, 0.79), (1.6, 0.163, 0.04), wood if i % 2 else m.mat(*WOOD), 0.006)
    for x in (-0.7, 0.7):
        for y in (-0.19, 0.19):
            m.box((x, y, 0), (0.06, 0.06, 0.79), dark, 0.008)
    m.box((0, 0, 0.2), (1.44, 0.42, 0.03), wood, 0.008)
    # Empty pots that wait below.
    for i in range(3):
        m.lathe([(0.085, 0.23), (0.11, 0.38), (0.125, 0.385), (0.125, 0.43), (0.1, 0.43), (0.08, 0.26)], m.mat(*TERRACOTTA), 16, (-0.45 + 0.3 * i, 0, 0))
    m.build("roof_table")


def seed_box():
    """The seeds of the roof: an old ship's chest on legs, with its lid open."""
    m = Model()
    wood, dark = m.mat(*WOOD), m.mat(*DARK_WOOD)
    for x in (-0.36, 0.36):
        for y in (-0.16, 0.16):
            m.box((x, y, 0), (0.05, 0.05, 0.62), dark, 0.008)
    m.box((0, 0, 0.6), (0.86, 0.46, 0.24), wood, 0.02)
    for x in (-0.3, 0.3):
        m.box((x, 0, 0.595), (0.05, 0.475, 0.25), m.mat(*METAL), 0.006)
    m.box((0, 0, 0.835), (0.78, 0.38, 0.01), dark, 0)
    m.box((0, 0.225, 0.84), (0.86, 0.03, 0.4), wood, 0.01, (-14, 0, 0))
    m.box((0, 0.2, 0.92), (0.5, 0.02, 0.2), m.mat(*CREAM), 0.005, (-14, 0, 0))
    m.ball((0, 0.17, 1.02), (0.05, 0.012, 0.07), m.mat("seed_label", "#7fa650"), 14, 8, (-14, 0, 0))
    for i in range(8):
        color = ("#d9803c", "#7fa650", "#c65b5b", "#e2b84a", "#5b7fb8", "#8d6bb0")[i % 6]
        m.box((-0.3 + 0.2 * (i % 4), -0.09 + 0.17 * (i // 4), 0.83), (0.13, 0.025, 0.14), m.mat("paper", "#e9d9b4"), 0.004, (8, 0, 0))
        m.box((-0.3 + 0.2 * (i % 4), -0.105 + 0.17 * (i // 4), 0.88), (0.07, 0.008, 0.05), m.mat("label" + color, color), 0, (8, 0, 0))
    m.build("seed_box")


def rain_barrel():
    """Collects the rain. The can stands next to it, on a box at 0.32."""
    m = Model()
    wood, metal = m.mat("barrel", "#96653f"), m.mat(*METAL)
    m.lathe([(0.27, 0), (0.33, 0.25), (0.345, 0.45), (0.33, 0.65), (0.28, 0.9), (0.25, 0.9), (0.25, 0.72)], wood, 26)
    for z, radius in ((0.12, 0.312), (0.7, 0.33)):
        m.lathe([(radius - 0.01, z), (radius + 0.012, z), (radius + 0.004, z + 0.05), (radius - 0.02, z + 0.05)], metal, 26, closed=False)
    m.lathe([(0.255, 0.76), (0.255, 0.8), (0.01, 0.8)], m.mat("rain", "#6d9fc0"), 26)
    m.tube([(0.3, 0, 0.3), (0.42, 0, 0.3), (0.45, 0, 0.25)], 0.022, metal)
    m.box((0.39, 0, 0.33), (0.03, 0.1, 0.03), m.mat(*ORANGE), 0.008)
    m.box((0.63, 0.02, 0), (0.44, 0.4, 0.32), m.mat(*PALE_WOOD), 0.015)
    m.box((0.63, 0.02, 0.1), (0.45, 0.41, 0.03), metal, 0.005)
    m.build("rain_barrel")


def roof_bench():
    m = Model()
    wood, dark = m.mat(*WOOD), m.mat(*DARK_WOOD)
    for i in range(3):
        m.box((0, -0.14 + 0.14 * i, 0.42), (1.5, 0.13, 0.035), wood, 0.008)
    for z in (0.62, 0.78):
        m.box((0, 0.235, z), (1.5, 0.03, 0.12), wood, 0.008, (-8, 0, 0))
    for x in (-0.62, 0.62):
        for y in (-0.16, 0.2):
            m.box((x, y, 0), (0.06, 0.06, 0.42 if y < 0 else 0.9), dark, 0.008)
    m.rounded((-0.35, -0.0, 0.455), (0.42, 0.38, 0.09), 0.08, m.mat("blanket", "#4d918a"), 0.03)
    m.build("roof_bench")


def light_post():
    """Holds one end of a string of lights, which hangs over from +Y."""
    m = Model()
    dark, orange = m.mat(*DARK_WOOD), m.mat(*ORANGE)
    m.box((0, 0, 0), (0.09, 0.09, 2.78), dark, 0.012)
    m.box((0, 0, 0), (0.18, 0.18, 0.1), dark, 0.015)
    m.lathe([(0.06, 2.78), (0.06, 2.8), (0.01, 2.86)], orange, 12)
    m.build("light_post")


ROOF = {f.__name__: f for f in (deck, lift_portal, lift_cabin, lift_door, lift_button, lift_shaft, lift_house, farm_bed, plot_soil, bed_boards, roof_table, seed_box, rain_barrel, roof_bench, light_post)}
