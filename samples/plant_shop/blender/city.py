"""The land around the shop: meadow, hills, the sea, and a first simple city. It is only there to be looked at.
Origins are on the ground, in the middle, and fronts face -Y."""
import math
import random

from mathutils import Vector

from shapes import TAU, Model

CREAM, SAND, TERRACOTTA = ("city_cream", "#fff3dc"), ("city_sand", "#f2cd95"), ("city_terracotta", "#dd8258")
BLUE, GLASS, WOOD = ("city_blue", "#5f93c4"), ("city_glass", "#6fb0c4"), ("city_wood", "#b07a4c")
LEAF, LEAF_2, LEAF_3 = ("city_leaf", "#76b84e"), ("city_leaf_2", "#98cb5a"), ("city_leaf_3", "#57a052")
LIGHT = ("glow.city", "#ffc672")
# Directions are angles from +X. The window looks to -90, and there +X is on the left.
SEA_AT, SEA_LEVEL = math.radians(-124), -4.0
# What stands where: angle in degrees, distance from the shop, size.
BUILDINGS = [
    ("giant_tree", -71, 290, 1.0),
    ("tower_a", -94, 180, 1.0), ("tower_b", -86, 235, 1.2), ("tower_a", -49, 180, 1.2), ("tower_b", -38, 150, 0.95),
    ("tower_a", 12, 160, 1.0), ("tower_b", 58, 150, 1.1), ("tower_a", 74, 185, 1.25), ("tower_b", 103, 170, 1.0),
    ("tower_a", 133, 150, 0.95), ("tower_b", 168, 180, 1.1),
    ("house_a", -112, 33, 1.0), ("house_b", -99, 47, 1.0), ("house_a", -83, 38, 0.95), ("house_b", -68, 31, 0.95),
    ("house_a", -55, 45, 1.05), ("house_b", -38, 36, 1.0), ("house_a", -15, 31, 1.0), ("house_b", 14, 38, 1.05),
    ("house_a", 41, 32, 1.0), ("house_b", 63, 42, 1.0), ("house_a", 84, 35, 1.05), ("house_b", 106, 31, 0.95),
    ("house_a", 124, 44, 1.0), ("house_b", 147, 33, 1.0), ("house_a", 176, 38, 1.0), ("house_b", 205, 34, 1.0),
    # The second row.
    ("house_b", -92, 72, 1.1), ("house_a", -74, 66, 1.1), ("house_b", -58, 78, 1.15), ("house_a", -28, 70, 1.1),
    ("house_a", 28, 68, 1.1), ("house_b", 78, 70, 1.15), ("house_a", 96, 64, 1.1), ("house_b", 117, 76, 1.1),
]


def smooth(t):
    t = max(0.0, min(1.0, t))
    return t * t * (3 - 2 * t)


def land(angle):
    """1 where there is land up to the horizon, 0 where the sea is."""
    away = abs((angle - SEA_AT + math.pi) % TAU - math.pi)
    return smooth((math.degrees(away) - 24) / 16)


SWELLS = [(random.Random(12 + i).uniform(0, TAU), random.Random(40 + i).uniform(0.6, 1.0)) for i in range(5)]


def height(radius, angle):
    """How high the ground is, seen from the paving around the shop."""
    wave = sum(size * math.sin((i + 2) * angle + turn) for i, (turn, size) in enumerate(SWELLS)) / 5
    far = min(1.0, max(0.0, (radius - 24) / 130))
    beach = -9.0 * smooth((radius - 45) / 75)
    dry = land(angle)
    return -0.06 + far * (5.0 + 9.0 * wave) * dry + beach * (1 - dry)


def meadow():
    """Grass from the paving to the hills, the hills themselves, and trees."""
    m = Model()
    rng = random.Random(12)
    green = m.mat("meadow", "#a3bf68")
    rings = [13.0 * 1.17 ** i for i in range(18)]
    around = 96
    points = [(r * math.cos(TAU * k / around), r * math.sin(TAU * k / around), height(r, TAU * k / around)) for r in rings for k in range(around)]
    # Soft patches instead of lines between colours.
    patches = [(0.86 + 0.14 * math.sin(p[0] * 0.05 + 2 * math.sin(p[1] * 0.03)),) * 3 for p in points]
    faces = []
    for i in range(len(rings) - 1):
        for k in range(around):
            j = (k + 1) % around
            faces.append((i * around + k, (i + 1) * around + k, (i + 1) * around + j, i * around + j))
    m.add(points, faces, green, smooth_paint=patches)
    # Farther hills stand behind each other, and the haze makes each row paler. They end at the sea.
    for distance, top, color in ((235, 24, "#6f9a68"), (330, 44, "#6b9484"), (450, 72, "#7c9ca6")):
        mat = m.mat("hill" + str(distance), color)
        waves = [(rng.randint(2, 11), rng.uniform(0, TAU), rng.uniform(0.3, 1)) for _ in range(7)]
        total = sum(w[2] for w in waves)
        crest = []
        for k in range(144):
            wave = sum(s * math.sin(n * TAU * k / 144 + t) for n, t, s in waves) / total
            dry = land(TAU * k / 144)
            crest.append(top * (0.62 + 0.68 * wave) * dry - 14 * (1 - dry))
        ring = []
        for scale, lift in ((0.86, 0.0), (0.93, 0.7), (1.0, 1.0), (1.05, 0.8)):
            ring += [(distance * scale * math.cos(TAU * k / 144), distance * scale * math.sin(TAU * k / 144), crest[k] * lift - (10 if lift == 0 else 0)) for k in range(144)]
        m.add(ring, [(r * 144 + k, (r + 1) * 144 + k, (r + 1) * 144 + (k + 1) % 144, r * 144 + (k + 1) % 144) for r in range(3) for k in range(144)], mat)
    # Round trees in small groups, never inside a house and not in the water.
    trunk = m.mat("trunk", "#7a5a42")
    crowns = [m.mat("crown" + str(i), c) for i, c in enumerate(("#5f8f4a", "#74a052", "#8aae58"))]
    homes = [(r * math.cos(math.radians(a)), r * math.sin(math.radians(a))) for _, a, r, _ in BUILDINGS]
    for _ in range(46):
        angle, radius = rng.uniform(0, TAU), rng.uniform(24, 110)
        for _ in range(rng.randint(1, 4)):
            a, r = angle + rng.uniform(-0.1, 0.1), radius + rng.uniform(-4, 4)
            size, z = rng.uniform(1.5, 2.9), height(r, a)
            x, y = r * math.cos(a), r * math.sin(a)
            if z < -2 or any(math.hypot(x - hx, y - hy) < 7.5 for hx, hy in homes):
                continue
            m.tube([(x, y, z - 0.4), (x, y, z + size * 1.2)], size * 0.09, trunk, 6)
            mat = crowns[rng.randrange(3)]
            m.ball((x, y, z + size * 1.75), (size * 0.95, size * 0.95, size * 0.85), mat, 12, 8)
            m.ball((x + size * 0.6, y + size * 0.2, z + size * 1.35), (size * 0.6, size * 0.6, size * 0.5), mat, 10, 7)
    m.build("meadow", sharp=180)


def sea():
    """Water up to the horizon, with a few bright strokes for waves."""
    m = Model()
    rng = random.Random(8)
    rings = [45, 80, 130, 200, 300, 450, 700, 1000]
    steps = 40
    wide = math.radians(58)
    points = [(r * math.cos(SEA_AT + wide * (2 * k / steps - 1)), r * math.sin(SEA_AT + wide * (2 * k / steps - 1)), SEA_LEVEL) for r in rings for k in range(steps + 1)]
    n = steps + 1
    faces = [(i * n + k, (i + 1) * n + k, (i + 1) * n + k + 1, i * n + k + 1) for i in range(len(rings) - 1) for k in range(steps)]
    # Darker far out.
    paint = [(1 - 0.22 * i / len(rings),) * 3 for i in range(len(rings)) for _ in range(n)]
    m.add(points, faces, m.mat("sea", "#6fa9bd"), smooth_paint=paint)
    foam = m.mat("foam", "#cfe6e6")
    for _ in range(70):
        r = 95 * 4.2 ** rng.random()
        a = SEA_AT + math.radians(rng.uniform(-30, 30))
        length, thick = rng.uniform(4, 13) * r / 160, 0.5 * r / 100
        line = []
        for i in range(7):
            t = i / 6
            b = a + (t - 0.5) * length / r
            half = thick * math.sin(math.pi * t) + 0.02
            bend = 0.6 * math.sin(t * 6)
            line += [((r + bend + s * half) * math.cos(b), (r + bend + s * half) * math.sin(b), SEA_LEVEL + 0.12 + r * 0.0012) for s in (-1, 1)]
        m.add(line, [(2 * i, 2 * i + 1, 2 * i + 3, 2 * i + 2) for i in range(6)], foam)
    m.build("sea", sharp=180)


def bushes(m, rng, points, size, mats):
    for x, y, z in points:
        s = size * rng.uniform(0.7, 1.25)
        m.ball((x, y, z + s * 0.35), (s, s, s * 0.8), mats[rng.randrange(len(mats))], 9, 6)


def greens(m):
    return [m.mat(*LEAF), m.mat(*LEAF_2), m.mat(*LEAF_3)]


def solar(m, at, size, turn=0):
    m.box(at, (size[0], size[1], 0.08), m.mat("city_solar", "#3f5f8a"), 0, (28, 0, turn))


# Windows of the small houses: x, y, z, width, height, and the direction they look to.
WINDOWS_A = [(-1.7, -2.36, 0.95, 1.3, 1.15, 0), (1.75, -2.36, 0.95, 1.0, 1.15, 0), (3.06, 0.2, 0.95, 1.4, 1.15, 90), (-3.06, 0.2, 0.95, 1.4, 1.15, -90)]
WINDOWS_B = [(-1.35, -2.16, 0.9, 1.5, 1.2, 0), (-1.35, -2.16, 3.75, 1.5, 1.1, 0), (-3.06, 0.0, 3.75, 1.3, 1.1, -90), (-3.06, 0.0, 0.9, 1.3, 1.2, -90)]


def windows(m, all_of_them, frame, pane):
    for x, y, z, wide, high, turn in all_of_them:
        a = math.radians(turn)
        out = Vector((math.sin(a), -math.cos(a), 0))
        if frame is not None:
            m.box((x, y, z - 0.1), (wide + 0.24, 0.1, high + 0.22), frame, 0.0, (0, 0, turn))
        p = Vector((x, y, z)) + out * 0.04
        m.box(p, (wide, 0.1, high), pane, 0.0, (0, 0, turn))


def house_a():
    """One floor under a roof of grass."""
    m = Model()
    rng = random.Random(1)
    wall, trim, wood = m.mat(*CREAM), m.mat(*TERRACOTTA), m.mat(*WOOD)
    m.rounded((0, 0, -0.5), (6.0, 4.6, 3.4), 0.7, wall, 0)
    m.rounded((0, 0, -0.5), (6.3, 4.9, 0.75), 0.75, trim, 0)
    m.rounded((0, 0, 2.85), (7.0, 5.6, 0.28), 1.1, wood, 0.05)
    m.rounded((0, 0, 3.08), (6.6, 5.2, 0.22), 1.0, m.mat(*LEAF_2), 0.1)
    edge = [(rng.uniform(-3.1, 3.1), side * rng.uniform(2.1, 2.5), 3.1) for side in (-1, 1) for _ in range(4)]
    bushes(m, rng, edge, 0.5, greens(m))
    solar(m, (1.2, 0.2, 3.7), (2.2, 1.4))
    m.box((1.2, 0.5, 3.2), (0.1, 0.1, 0.7), wood, 0)
    # Door, and a bed in front of the wall.
    m.rounded((0.2, -2.3, 1.1), (1.05, 2.1, 0.12), 0.45, m.mat(*BLUE), 0.02, (90, 0, 0))
    m.box((-1.7, -2.75, 0), (1.9, 0.6, 0.45), wood, 0)
    bushes(m, rng, [(-2.3, -2.75, 0.4), (-1.7, -2.75, 0.4), (-1.1, -2.75, 0.4)], 0.36, greens(m))
    m.lathe([(0.42, 0), (0.45, 0.5), (0.42, 1.05), (0.05, 1.1)], wood, 12, (2.75, -2.7, 0))
    windows(m, WINDOWS_A, wood, m.mat(*GLASS))
    m.build("house_a")


def house_b():
    """Two floors, and a round part with a glass dome."""
    m = Model()
    rng = random.Random(2)
    wall, trim, wood = m.mat(*SAND), m.mat(*CREAM), m.mat(*WOOD)
    m.rounded((-1.2, 0, -0.5), (3.7, 4.2, 6.2), 0.5, wall, 0)
    m.rounded((-1.2, 0, 2.75), (4.1, 4.6, 0.22), 0.7, trim, 0)
    m.rounded((-1.2, 0, 5.6), (4.5, 5.0, 0.28), 0.8, trim, 0.05)
    m.rounded((-1.2, 0, 5.82), (4.1, 4.6, 0.2), 0.7, m.mat(*LEAF), 0.08)
    m.lathe([(2.0, -0.5), (2.0, 2.9), (2.2, 2.9), (2.2, 3.15), (1.85, 3.15)], m.mat(*CREAM), 24, (1.9, -0.3, 0))
    m.lathe([(1.8, 3.1), (1.75, 3.8), (1.35, 4.6), (0.7, 5.05), (0.08, 5.2)], m.mat(*GLASS), 16, (1.9, -0.3, 0))
    for i in range(6):
        a = TAU * i / 6
        path = [(1.9 + r * math.cos(a), -0.3 + r * math.sin(a), z) for r, z in ((1.84, 3.1), (1.79, 3.8), (1.39, 4.62), (0.72, 5.08), (0.06, 5.24))]
        m.tube(path, 0.05, trim, 5)
    m.rounded((1.9, -2.3, 1.1), (1.0, 2.1, 0.14), 0.45, m.mat(*TERRACOTTA), 0.02, (90, 0, 0))
    edge = [(-1.2 + rng.uniform(-2, 2), side * rng.uniform(1.8, 2.2), 5.85) for side in (-1, 1) for _ in range(3)]
    bushes(m, rng, edge, 0.5, greens(m))
    # Ivy that climbs up one corner.
    bushes(m, rng, [(-3.0, -1.7, 0.2 + 0.62 * i) for i in range(8)], 0.42, greens(m))
    solar(m, (-1.2, 0.3, 6.5), (2.4, 1.5))
    m.box((-1.2, 0.6, 6.0), (0.1, 0.1, 0.7), wood, 0)
    windows(m, WINDOWS_B, wood, m.mat(*GLASS))
    m.build("house_b")


def lights(name, all_of_them):
    m = Model()
    windows(m, [(x + 0.02 * math.sin(math.radians(turn)), y - 0.02 * math.cos(math.radians(turn)), z + 0.06, wide - 0.12, high - 0.12, turn) for x, y, z, wide, high, turn in all_of_them], None, m.mat(*LIGHT))
    m.build(name)


STOREY = 7.0
FLOORS = {"a": 8, "b": 6}


def tower_radius(kind, floor, floors):
    t = floor / floors
    if kind == "a":
        # Slim at the top, like a cone with a belly.
        return 9.5 * (1 - 0.62 * t ** 1.6)
    return 7.0 + 2.2 * math.sin(t * math.pi * 1.5 + 0.6)


def tower(kind):
    """Round floors with a garden on each terrace."""
    m = Model()
    rng = random.Random(ord(kind))
    floors = FLOORS[kind]
    wall, slab, glass = m.mat(*(CREAM if kind == "a" else SAND)), m.mat(*CREAM), m.mat(*GLASS)
    green = greens(m)
    for floor in range(floors):
        z, r = floor * STOREY, tower_radius(kind, floor, floors)
        bottom = -6 if floor == 0 else z
        rim, up = r + 2.0, z + STOREY
        m.lathe([(r, bottom), (r, z + 2.0)], wall, 24, closed=False)
        m.lathe([(r - 0.1, z + 2.0), (r - 0.1, z + 5.6)], glass, 24, closed=False)
        m.lathe([(r, z + 5.6), (rim, up - 0.7), (rim, up)], slab, 24, closed=False)
        # A garden all around, which hangs over the rim here and there.
        m.lathe([(rim + 0.1, up - 0.5), (rim + 0.5, up + 0.3), (rim - 0.2, up + 1.3), (r - 1.0, up + 1.2)], green[floor % 3], 24, closed=False)
        for i in range(5):
            a, s = TAU * (i + rng.random()) / 5, rng.uniform(1.4, 2.3)
            m.ball(((rim - 0.3) * math.cos(a), (rim - 0.3) * math.sin(a), up + 0.9), (s, s, s), green[(floor + i % 2) % 3], 10, 7)
    top, r = floors * STOREY, tower_radius(kind, floors, floors)
    if kind == "a":
        m.lathe([(r, top), (r * 0.9, top + 2.5), (r * 0.5, top + 4.2), (0.2, top + 4.9)], glass, 20, closed=False)
        m.tube([(0, 0, top + 4), (0, 0, top + 13)], [0.35, 0.15], slab, 6)
        for i in range(3):
            a = TAU * i / 3 + 0.3
            m.tube([(0, -0.4, top + 12.6), (5.2 * math.cos(a), -0.4, top + 12.6 + 5.2 * math.sin(a))], [0.4, 0.08], slab, 5)
    else:
        for i in range(9):
            a, d = TAU * i / 9, rng.uniform(1.5, r - 0.5)
            s = rng.uniform(1.6, 2.8)
            m.ball((d * math.cos(a), d * math.sin(a), top + s * 0.7), (s, s, s), green[rng.randrange(3)], 10, 7)
    m.build("tower_" + kind)


def tower_lights(kind):
    m = Model()
    rng = random.Random(ord(kind) + 7)
    light = m.mat(*LIGHT)
    floors = FLOORS[kind]
    for floor in range(floors):
        z, r = floor * STOREY, tower_radius(kind, floor, floors) + 0.08
        for i in range(12):
            if rng.random() < 0.42:
                a, b = TAU * i / 12, TAU * (i + 0.8) / 12
                m.add([(r * math.cos(a), r * math.sin(a), z + 2.4), (r * math.cos(b), r * math.sin(b), z + 2.4),
                       (r * math.cos(b), r * math.sin(b), z + 5.2), (r * math.cos(a), r * math.sin(a), z + 5.2)], [(0, 1, 2, 3)], light)
    m.build(f"tower_{kind}_lights")


# Where the large branches of the tree end, and how large the leaves are around each of them.
BOUGHS = [((44, 6, 92), 25), ((-42, -10, 96), 26), ((18, -34, 104), 25), ((-14, 36, 100), 25), ((30, 30, 112), 23), ((-32, 24, 116), 23),
          ((-24, -30, 122), 22), ((26, -14, 128), 23), ((0, 4, 138), 25), ((62, -14, 76), 15), ((-62, 8, 78), 16)]
PLATFORMS = [(17.5, 40), (15.0, 56), (20.0, 72)]


def giant_tree():
    """The trunk of the tree that the city has grown around, with platforms. Its leaves are a model of their own, so
    that they can change later."""
    m = Model()
    bark, dark, slab = m.mat("giant_bark", "#b08058"), m.mat("giant_bark_dark", "#96694a"), m.mat(*CREAM)
    m.lathe([(30, -10), (22, 0), (15.5, 10), (12.5, 25), (11.2, 45), (11.0, 62), (12, 76), (9, 90)], bark, 18, closed=False)
    for i in range(9):
        a = TAU * i / 9
        c, s = math.cos(a), math.sin(a)
        m.tube([(38 * c, 38 * s, -9), (25 * c, 25 * s, 2), (16 * c, 16 * s, 14), (11.6 * c, 11.6 * s, 34), (11 * c, 11 * s, 58)], [4.5, 4.2, 3.2, 2.0, 1.2], bark if i % 2 else dark, 8)
    for (x, y, z), size in BOUGHS:
        m.tube([(x * 0.12, y * 0.12, 60), (x * 0.38, y * 0.38, z * 0.55 + 28), (x * 0.95, y * 0.95, z - size * 0.2)], [6, 4.4, 1.6], bark, 8)
    for r, z in PLATFORMS:
        m.lathe([(10, z - 1.5), (r, z - 0.4), (r, z + 0.9), (10, z + 0.9)], slab, 28, closed=False)
        for i in range(5):
            a = TAU * i / 5 + z
            m.lathe([(2.6, z + 0.9), (2.6, z + 4.4), (0.1, z + 6.6)], m.mat(*SAND), 10, ((r - 3.2) * math.cos(a), (r - 3.2) * math.sin(a), 0))
    m.build("giant_tree")


def giant_crown():
    m = Model()
    rng = random.Random(5)
    green = [m.mat("giant_leaf", "#72b04c"), m.mat("giant_leaf_2", "#8fc458"), m.mat("giant_leaf_3", "#559a4e")]
    for n, ((x, y, z), size) in enumerate(BOUGHS):
        m.ball((x, y, z), (size, size, size * 0.72), green[n % 3], 20, 12)
        for i in range(7):
            a = TAU * i / 7 + n
            s = size * rng.uniform(0.38, 0.55)
            up = rng.uniform(-0.25, 0.5) * size
            m.ball((x + size * 0.8 * math.cos(a), y + size * 0.8 * math.sin(a), z + up), (s, s, s * 0.78), green[rng.randrange(3)], 14, 9)
    m.build("giant_crown", sharp=180)


def giant_tree_lights():
    m = Model()
    light = m.mat(*LIGHT)
    rng = random.Random(6)
    for r, z in PLATFORMS:
        for i in range(5):
            a = TAU * i / 5 + z
            x, y = (r - 3.2) * math.cos(a), (r - 3.2) * math.sin(a)
            m.lathe([(2.68, z + 1.9), (2.68, z + 3.5)], light, 10, (x, y, 0), closed=False)
        for i in range(16):
            a = TAU * i / 16
            m.ball((r * math.cos(a), r * math.sin(a), z + 1.7), (0.45,) * 3, light, 6, 4)
    # Lanterns that hang below the leaves.
    for (x, y, z), size in BOUGHS:
        for _ in range(4):
            a = rng.uniform(0, TAU)
            m.ball((x + size * 0.7 * math.cos(a), y + size * 0.7 * math.sin(a), z - size * rng.uniform(0.75, 0.95)), (0.7,) * 3, light, 6, 4)
    m.build("giant_tree_lights")


CITY = {
    "meadow": meadow, "sea": sea, "house_a": house_a, "house_b": house_b,
    "house_a_lights": lambda: lights("house_a_lights", WINDOWS_A), "house_b_lights": lambda: lights("house_b_lights", WINDOWS_B),
    "tower_a": lambda: tower("a"), "tower_b": lambda: tower("b"),
    "tower_a_lights": lambda: tower_lights("a"), "tower_b_lights": lambda: tower_lights("b"),
    "giant_tree": giant_tree, "giant_crown": giant_crown, "giant_tree_lights": giant_tree_lights,
}
