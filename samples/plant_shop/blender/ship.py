"""The parked spacecraft: hull, window and the empty room inside."""
import math

from mathutils import Vector

from shapes import Model, resample, rounded_rectangle

# Half the size of the hull. Its middle is this far above the shop's floor, which is at height 0.
LENGTH, DEPTH, HEIGHT = 5.8, 2.9, 2.25
MIDDLE = 1.05
WALL = 0.22
GROUND = -1.35
# The window, measured along the hull: half its length, and where it starts and ends. 0 is the front
# at half height, positive goes up and over the roof.
WINDOW_HALF = 4.25
WINDOW_FROM, WINDOW_TO = 0.05, 5.6
WINDOW_CORNER = 1.05


def end_scale(x):
    """How much narrower the hull is towards its ends. A superellipse: a circle with fuller corners."""
    return max(0.0, 1 - abs(x / LENGTH) ** 4) ** 0.25


def profile():
    """The cross-section, from the front over the roof to the back and below, with even steps."""
    points = []
    for i in range(721):
        a = math.tau * i / 720
        c, s = math.cos(a), math.sin(a)
        points.append((0, -DEPTH * math.copysign(abs(c) ** (2 / 3), c), HEIGHT * math.copysign(abs(s) ** (2 / 3), s)))
    return resample(points, 0.02)


PROFILE = profile()
AROUND = 0.02 * (len(PROFILE) - 1)


def surface(x, t):
    """A point on the hull, and the direction that points out of it there."""
    def point(x, t):
        at = (t % AROUND) / AROUND * (len(PROFILE) - 1)
        i = int(at) % (len(PROFILE) - 1)
        p = PROFILE[i].lerp(PROFILE[i + 1], at - int(at)) * end_scale(x)
        return Vector((x, p.y, p.z + MIDDLE))
    d = 0.02
    x_in = max(-LENGTH * 0.999, min(LENGTH * 0.999, x))
    a, b = max(x_in - d, -LENGTH), min(x_in + d, LENGTH)
    along = point(b, t) - point(a, t)
    around = point(x_in, t + d) - point(x_in, t - d)
    normal = along.cross(around)
    if normal.length < 1e-9:
        normal = Vector((math.copysign(1, x), 0, 0))
    return point(x, t), normal.normalized()


def inside(x, t, depth=WALL):
    p, n = surface(x, t)
    return p - n * depth


def in_window(x, t, margin=0.0):
    dx = abs(x) - (WINDOW_HALF - WINDOW_CORNER)
    dt = abs(t - (WINDOW_FROM + WINDOW_TO) / 2) - ((WINDOW_TO - WINDOW_FROM) / 2 - WINDOW_CORNER)
    if dx <= 0 or dt <= 0:
        return max(dx, dt) < WINDOW_CORNER - margin
    return math.hypot(dx, dt) < WINDOW_CORNER - margin


def stations():
    """Places along the ship, closer together where the ends curve."""
    line = [(x / 200 * LENGTH, 0, end_scale(x / 200 * LENGTH) * DEPTH) for x in range(-200, 201)]
    return [p.x for p in resample(line, 0.15)]


def shell(model, depth, color_of, keep, flip):
    xs = stations()
    count = round(AROUND / 0.15)
    points, faces, mats = [], [], []
    for x in xs:
        for k in range(count):
            p, n = surface(x, k * AROUND / count)
            points.append(p - n * depth)
    for i in range(len(xs) - 1):
        for k in range(count):
            t = (k + 0.5) * AROUND / count
            t = t if t < AROUND - 1.5 else t - AROUND
            x = (xs[i] + xs[i + 1]) / 2
            if not keep(x, t):
                continue
            j = (k + 1) % count
            a, b = i * count, (i + 1) * count
            face = (a + k, b + k, b + j, a + j)
            faces.append(tuple(reversed(face)) if flip else face)
            mats.append(color_of(x, t))
    model.add(points, faces, mats)


def around_window(grow):
    """Frames for a sweep along the window's rim: point, direction away from the glass, outwards."""
    middle = (WINDOW_FROM + WINDOW_TO) / 2
    half = (WINDOW_TO - WINDOW_FROM) / 2
    outline = rounded_rectangle(WINDOW_HALF + grow, half + grow, WINDOW_CORNER + grow, steps=10)
    line = resample([(x, t, 0) for x, t in outline] + [(*outline[0], 0)], 0.16)[:-1]
    places = [surface(p.x, p.y + middle) for p in line]
    frames = []
    for i, (p, n) in enumerate(places):
        along = (places[(i + 1) % len(places)][0] - places[i - 1][0]).normalized()
        away = along.cross(n).normalized()
        frames.append((p, away, n))
    return frames


def ship():
    m = Model()
    cream, cream2 = m.mat("cream", "#e8e2da"), m.mat("cream_panel", "#dad3ca")
    blue, blue2 = m.mat("hull_blue", "#5b7fb8"), m.mat("hull_blue_panel", "#4c6da5")
    orange, dark = m.mat("orange", "#d9803c"), m.mat("seal", "#3d4450")
    metal = m.mat("metal", "#8d97a3")

    def color(x, t):
        if x > 4.85 or t < -0.3 or t > AROUND / 2 + 1.1:
            return blue2 if (math.floor((x + 9) / 2.3) + (t < -1.4)) % 2 else blue
        if x < -4.9:
            return cream2 if t > 2 else cream
        return cream2 if t > WINDOW_TO and math.floor((x + 9) / 1.9) % 2 else cream

    shell(m, 0, color, lambda x, t: not in_window(x, t, -0.1) and not in_liftway(surface(x, t)[0]), False)
    m.sweep(around_window(0.02), [(-0.02, -0.26), (0.24, -0.1), (0.3, 0.02), (0.26, 0.07), (0.04, 0.09), (-0.03, 0.05)],
            cream, closed=True)
    m.sweep(around_window(0.0), [(-0.035, 0.03), (0.02, 0.03), (0.02, 0.095), (-0.02, 0.095), (-0.035, 0.08)], dark, closed=True)
    # Covers the gap between the outer and the inner wall.
    m.sweep(around_window(0.0), [(-0.03, -0.27), (0.4, -0.27), (0.4, -0.2), (0.0, 0.03), (-0.03, 0.03)], m.mat("inner_rim", "#a9b4bb"), closed=True)
    m.sweep(around_window(0.29), [(0, -0.03), (0.075, -0.03), (0.075, 0.05), (0, 0.075)], orange, closed=True)

    # Clips that hold the window.
    frames = around_window(0.16)
    for i in range(4, len(frames), 11):
        p, away, n = frames[i]
        along = away.cross(n)
        ends = [(p + along * s, away, n) for s in (-0.09, 0.09)]
        m.sweep(ends, [(-0.05, 0.05), (0.05, 0.05), (0.04, 0.12), (-0.04, 0.12)], metal)
    # Two rails along the hull below the window, and a ring where the blue nose begins.
    for t, size, mat in ((-0.75, 0.045, cream), (-1.5, 0.03, metal)):
        line = [surface(x, t) for x in stations() if abs(x) < 5.6]
        frames = [(p, Vector((1, 0, 0)).cross(n), n) for p, n in line]
        m.sweep(frames, [(-size, -0.03), (size, -0.03), (size, 0.05), (-size, 0.05)], mat)
    for x, mat in ((4.85, orange), (-4.9, metal)):
        places = [surface(x, k * AROUND / 90) for k in range(90)]
        m.sweep([(p, Vector((1, 0, 0)), n) for p, n in places],
                [(-0.05, -0.03), (0.05, -0.03), (0.05, 0.05), (-0.05, 0.05)], mat, closed=True)
    # Hatches on the outside.
    for x, t, size in ((-2.4, -1.12, (1.5, 0.42)), (1.6, -1.12, (1.0, 0.42)), (3.6, -1.12, (0.42, 0.36))):
        p, n = surface(x, t)
        m.rounded(p - n * 0.02, (*size, 0.06), 0.1, cream2 if x < 3 else dark, turn=(90 + math.degrees(math.asin(n.z)) * -1, 0, 0))
    # Landing legs.
    for x in (-3.6, 3.6):
        for y in (-1.5, 1.5):
            m.tube([(x, y, -0.9), (x * 1.05, y * 1.25, GROUND + 0.1)], 0.13, metal, 10)
            m.lathe([(0.42, 0), (0.42, 0.06), (0.3, 0.14)], dark, 18, (x * 1.05, y * 1.25, GROUND))
    m.build("ship")


def ship_window():
    m = Model()
    pane = m.mat("window", "#ffffff")
    points, faces = [], []
    rows, columns = 28, 36
    half = (WINDOW_TO - WINDOW_FROM) / 2
    for r in range(rows + 1):
        d = -half + 2 * half * r / rows
        over = max(0.0, abs(d) - (half - WINDOW_CORNER))
        width = WINDOW_HALF - WINDOW_CORNER + math.sqrt(max(0.0, WINDOW_CORNER ** 2 - over ** 2))
        for c in range(columns + 1):
            p, _ = surface(width * (2 * c / columns - 1), d + WINDOW_FROM + half)
            points.append(p)
            if r and c:
                a, b = (r - 1) * (columns + 1) + c, r * (columns + 1) + c
                faces.append((a - 1, a, b, b - 1))
    m.add(points, faces, pane)
    m.build("ship_window", sharp=180)


# The door stands in an opening of the back wall. Behind it is a small dark airlock.
DOOR_X = 3.05


def in_doorway(p):
    return p.y > 0 and abs(p.x - DOOR_X) < 0.68 and -0.1 < p.z < 2.12


# Another opening leads into the lift, which stands behind the hull. This is the middle of its cabin.
LIFT_X, LIFT_Y = 0.72, 3.62


def in_liftway(p):
    return p.y > 0 and abs(p.x - LIFT_X) < 0.62 and -0.16 < p.z < 2.14


def floor_edge(x):
    """How far the floor reaches to the front and back."""
    s = end_scale(x)
    reach = 1 - (MIDDLE / (HEIGHT * s)) ** 3 if s > 0.5 else 0
    return DEPTH * s * max(0.0, reach) ** (1 / 3) - WALL + 0.02


def room():
    m = Model()
    wall, wall2 = m.mat("wall", "#5f7284"), m.mat("wall_panel", "#526577")
    ceiling, rib = m.mat("ceiling", "#465768"), m.mat("rib", "#9aabb8")
    plate, plate2 = m.mat("floor", "#bcbab4"), m.mat("floor_plate", "#aeb0ae")
    skirting = m.mat("skirting", "#3f4c5a")
    back = AROUND / 2

    def color(x, t):
        if 3.0 < t < back - 1.3:
            return ceiling
        return wall2 if math.floor((x + 9) / 1.45) % 2 else wall

    def keep(x, t):
        p = inside(x, t)
        return not in_window(x, t, -0.12) and p.z > -0.15 and not in_doorway(p) and not in_liftway(p)

    shell(m, WALL, color, keep, True)
    # The floor follows the hull. Plates of two shades get an inked line in between.
    xs = [x for x in stations() if abs(x) < 5.45 and floor_edge(x) > 0.3]
    points, faces, mats = [], [], []
    rows = 24
    for x in xs:
        edge = floor_edge(x)
        points += [(x, edge * (2 * r / rows - 1), 0) for r in range(rows + 1)]
    for i in range(len(xs) - 1):
        for r in range(rows):
            a, b = i * (rows + 1) + r, (i + 1) * (rows + 1) + r
            faces.append((a, b, b + 1, a + 1))
            tile = math.floor((xs[i] + 9.1) / 1.7) + (r >= 9) + (r >= 17)
            mats.append(plate2 if tile % 2 else plate)
    m.add(points, faces, mats)
    # Ribs run up the back wall and over the ceiling to the window.
    for x in (-4.35, -2.9, -1.45, 0.0, 1.45, 4.35):
        line = [t / 100 for t in range(round(WINDOW_TO * 100) + 25, round(AROUND * 100), 12)]
        line = [t for t in line if inside(x, t).z > 0 and inside(x, t).y > 0]
        frames = [(inside(x, t), Vector((1, 0, 0)), -surface(x, t)[1]) for t in line]
        m.sweep(frames, [(-0.09, -0.02), (0.09, -0.02), (0.06, 0.13), (-0.06, 0.13)], rib)
    # Bars below the glass, which make it a roof.
    bar = [t / 100 for t in range(round(WINDOW_FROM * 100) - 6, round(WINDOW_TO * 100) + 32, 12)]
    for x in (-2.9, -1.45, 0.0, 1.45, 2.9):
        m.sweep([(surface(x, t)[0], Vector((1, 0, 0)), -surface(x, t)[1]) for t in bar], [(-0.045, 0.05), (0.045, 0.05), (0.035, 0.15), (-0.035, 0.15)], rib)
    for t in (2.75, 4.3):
        line = [surface(x, t) for x in stations() if abs(x) < WINDOW_HALF + 0.05]
        m.sweep([(p, Vector((1, 0, 0)).cross(-n), -n) for p, n in line], [(-0.035, 0.06), (0.035, 0.06), (0.03, 0.13), (-0.03, 0.13)], rib)
    for start, end in ((-5, LIFT_X - 0.74), (LIFT_X + 0.74, DOOR_X - 0.7), (DOOR_X + 0.7, 5)):
        frames = [(Vector((x, floor_edge(x) - 0.03, 0)), Vector((0, 1, 0)), Vector((0, 0, 1))) for x in xs if start < x < end]
        m.sweep(frames, [(-0.05, 0), (0.08, 0), (0.08, 0.16), (-0.05, 0.13)], skirting)
    m.build("room")


def door():
    """The frame in the back wall and the airlock behind it. The origin is on the floor, in the middle."""
    m = Model()
    frame, dark, glow = m.mat("rib", "#9aabb8"), m.mat("seal", "#3d4450"), m.mat("glow", "#b8ff8a")
    for side in (-1, 1):
        m.box((side * 0.69, 0, 0), (0.16, 0.3, 2.2), frame, 0.03)
        m.box((side * 0.64, 0.24, 0), (0.06, 0.24, 2.1), dark, 0)
    m.box((0, 0, 2.05), (1.54, 0.34, 0.2), frame, 0.03)
    m.box((0, -0.18, 2.11), (0.6, 0.03, 0.06), glow, 0)
    m.box((0, 0.08, 0), (1.3, 0.56, 0.03), dark, 0)
    m.box((0, 0.35, 0), (1.3, 0.04, 2.1), m.mat("airlock", "#2c333f"), 0)
    m.box((0, 0.24, 2.05), (1.3, 0.24, 0.05), dark, 0)
    m.build("door")
    # Only customers go through, and they don't bump into anything.
    solid = Model()
    solid.box((0, 0.05, 0), (1.54, 0.4, 2.25), solid.mat("solid", "#ffffff"), 0)
    solid.build("col_door")


def door_panel():
    """One half of the door. The origin is on the floor, in the middle of the panel."""
    m = Model()
    m.box((0, 0, 0.03), (0.6, 0.08, 2.03), m.mat("door", "#d8d6ce"), 0.02)
    m.rounded((0, -0.035, 1.4), (0.34, 0.5, 0.02), 0.12, m.mat("door_glass", "#86a9b4"), 0.008, (90, 0, 0))
    m.box((0, -0.045, 0.55), (0.58, 0.02, 0.1), m.mat("orange", "#d9803c"), 0.005)
    m.box((0, -0.05, 0.95), (0.16, 0.03, 0.04), m.mat("seal", "#3d4450"), 0.008)
    m.build("door_panel")
