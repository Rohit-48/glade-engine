"""Six plants with four growth stages each. The origin is where the stem leaves the soil."""
import math
import random

from mathutils import Vector

from shapes import TAU, Model

# How large a plant is in each stage, compared to a grown one.
STAGES = (0.22, 0.45, 0.74, 1.0)
GOLDEN = 2.39996


def sprout(m, light, dark, scale=1.0):
    """The first stage looks alike for most plants: a stem with two or three small leaves."""
    m.tube([(0, 0, -0.01), (0.004, 0, 0.05 * scale), (0, 0.004, 0.09 * scale)], 0.006, dark, 6)
    for i in range(3):
        m.leaf((0, 0, (0.05 + 0.018 * i) * scale), i * 2.2, 0.8, 0.085 * scale, 0.045 * scale, 0.9, light, steps=4)


def moon_fern(size, stage, rng):
    """Arching fronds, silvery green. Small, likes shade."""
    m = Model()
    light, dark = m.mat("foliage.fern_a", "#a3cf9c"), m.mat("foliage.fern_b", "#80b58c")
    fronds = (4, 7, 9, 12)[stage]
    for i in range(fronds):
        turn, length = i * GOLDEN, 0.46 * size * rng.uniform(0.85, 1.1)
        rise = 1.35 - 0.75 * i / fronds
        out = Vector((math.cos(turn), math.sin(turn), 0))
        p, points = Vector((0, 0, 0)), []
        steps = 5
        for k in range(steps + 1):
            points.append(p.copy())
            angle = rise - 1.5 * k / steps
            p += (out * math.cos(angle) + Vector((0, 0, math.sin(angle)))) * length / steps
        mat = light if i % 2 else dark
        m.tube(points, [0.005] * steps + [0.002], mat, 4, lambda t: (t, 1, 0))
        for k in range(1, steps + 1):
            small = 0.15 * size ** 0.7 * (1 - 0.6 * k / steps)
            for side in (-1, 1):
                m.leaf(points[k], turn + side * 1.15, 0.15, small, small * 0.5, 0.7, mat, steps=3, stiff=1 - k / steps)
    return m


def star_cactus(size, stage, rng):
    """A ribbed ball with a flower. Small, likes a lot of light and little water."""
    m = Model()
    body, spine = m.mat("cactus", "#5f9a6a"), m.mat("spines", "#e8dfb8")
    def ball(at, radius, ribs=9):
        points, faces = [], []
        around, rows = ribs * 4, 9
        for r in range(rows + 1):
            up = math.pi * (r / rows - 0.42) * 0.86
            for k in range(around):
                a = TAU * k / around
                wide = radius * (1 + 0.13 * math.cos(a * ribs)) * max(0.05, math.cos(up))
                points.append((at[0] + wide * math.cos(a), at[1] + wide * math.sin(a), at[2] + radius * 1.1 * math.sin(up)))
        for r in range(rows):
            for k in range(around):
                j = (k + 1) % around
                a, b = r * around, (r + 1) * around
                faces.append((a + k, a + j, b + j, b + k))
        faces.append(tuple(range(rows * around, (rows + 1) * around)))
        m.add(points, faces, body)
        for k in range(ribs):
            a = TAU * k / ribs
            for up in (0.0, 0.5, 0.95):
                p = Vector((math.cos(a) * math.cos(up), math.sin(a) * math.cos(up), 1.1 * math.sin(up))) * radius
                m.ball(Vector(at) + p * 1.12, (0.007, 0.007, 0.007), spine, 5, 4)
    radius = 0.115 * size
    ball((0, 0, radius * 0.85), radius)
    if stage >= 2:
        ball((radius * 1.05, 0.02, radius * 0.4), radius * 0.5, 7)
    if stage >= 3:
        ball((-radius * 0.9, -radius * 0.5, radius * 0.35), radius * 0.42, 7)
        petal = m.mat("foliage.cactus_flower", "#f07f8f")
        for i in range(10):
            m.leaf((0, 0, radius * 1.95), i * TAU / 10, 0.9 - 0.4 * (i % 2), 0.075, 0.035, 0.7, petal, steps=3, stiff=1)
        m.ball((0, 0, radius * 2.05), (0.014, 0.014, 0.014), m.mat("flower_centre", "#f3cf55"), 8, 6)
    return m


def cloud_leaf(size, stage, rng):
    """Few, very large leaves on long stems. Large."""
    m = Model()
    if stage == 0:
        sprout(m, m.mat("foliage.cloud_a", "#79a84e"), m.mat("foliage.cloud_b", "#5d8c48"), 1.3)
        return m
    mats = [m.mat("foliage.cloud_a", "#79a84e"), m.mat("foliage.cloud_b", "#5d8c48")]
    leaves = (0, 5, 8, 12)[stage]
    for i in range(leaves):
        turn, height = i * GOLDEN + 0.5, 0.62 * size * (1 - 0.55 * i / leaves)
        lean = 0.1 + 0.26 * i / leaves
        out = Vector((math.cos(turn), math.sin(turn), 0)) * size
        points = [Vector((0, 0, 0)), out * lean * 0.35 + Vector((0, 0, height * 0.6)), out * lean + Vector((0, 0, height))]
        mat = mats[i % 2]
        m.tube(points, [0.012, 0.009, 0.006], mat, 5, lambda t: (t * 0.4, 0.8, 0))
        m.leaf(points[-1], turn, 0.75 - 0.5 * i / leaves, 0.4 * size, 0.27 * size, 1.25, mat, fold=0.22, steps=8, stiff=0.5, widest=0.38)
    return m


def ribbon_palm(size, stage, rng):
    """Stiff, upright, pointed leaves with a pale edge colour. Tall."""
    m = Model()
    mats = [m.mat("foliage.ribbon_a", "#4f8a5c"), m.mat("foliage.ribbon_b", "#a9c16a"), m.mat("foliage.ribbon_c", "#3f7552")]
    leaves = (4, 9, 15, 22)[stage]
    for i in range(leaves):
        share = i / leaves
        m.leaf((0.02 * math.cos(i), 0.02 * math.sin(i), 0), i * GOLDEN, 1.5 - 0.85 * share, 0.85 * size * (1 - 0.35 * share), 0.085 * size ** 0.6,
               0.15 + 0.9 * share, mats[i % 3], fold=0.5, steps=7, stiff=0.5, widest=0.35)
    return m


def comet_lily(size, stage, rng):
    """A rosette of leaves with flowers on stalks."""
    m = Model()
    light, dark = m.mat("foliage.lily_a", "#6fae6a"), m.mat("foliage.lily_b", "#569258")
    if stage == 0:
        sprout(m, light, dark, 1.1)
        return m
    leaves = (0, 7, 11, 14)[stage]
    for i in range(leaves):
        m.leaf((0, 0, 0), i * GOLDEN, 1.15 - 0.6 * i / leaves, 0.4 * size, 0.09 * size, 1.5, light if i % 2 else dark, steps=6)
    if stage >= 2:
        petal, inner = m.mat("foliage.lily_petal", "#f2a04a"), m.mat("foliage.lily_inner", "#f7d27a")
        for i in range(3 if stage == 3 else 2):
            turn = i * 2.1 + 0.4
            top = Vector((0.12 * math.cos(turn), 0.12 * math.sin(turn), (0.52 - 0.07 * i) * size))
            m.tube([(0, 0, 0), top * 0.55 + Vector((0, 0, 0.05)), top], 0.007, dark, 5, lambda t: (t * 0.6, 1, 0))
            open_ = stage == 3
            for k in range(6):
                m.leaf(top, k * TAU / 6 + i, 0.75 if open_ else 1.35, 0.12 if open_ else 0.08, 0.05, 1.3 if open_ else 0.2,
                       petal if k % 2 else inner, steps=4, stiff=0.5)
    return m


def star_ivy(size, stage, rng):
    """Hangs over the edge of its pot. Likes shade and water."""
    m = Model()
    mats = [m.mat("foliage.ivy_a", "#7fb05a"), m.mat("foliage.ivy_b", "#a5c86a"), m.mat("foliage.ivy_c", "#5f9450")]
    vines = (3, 6, 10, 14)[stage]
    for i in range(vines):
        turn = i * GOLDEN
        out = Vector((math.cos(turn), math.sin(turn), 0))
        reach, drop = 0.15 + 0.03 * (i % 3), 0.62 * size * rng.uniform(0.35, 1.0)
        steps = max(3, round(4 + drop * 14))
        points = []
        for k in range(steps + 1):
            t = k / steps
            over = min(1.0, t * 2.4)
            fall = max(0.0, t - 0.3) / 0.7
            points.append(out * reach * math.sin(over * math.pi / 2) * min(1, 0.4 + size) + Vector((0, 0, 0.07 * math.sin(over * math.pi) - drop * fall)))
        m.tube(points, 0.004, mats[2], 4, lambda t: (t, 0.8, 0))
        for k in range(1, steps + 1):
            for side in (-1, 1):
                m.leaf(points[k], turn + side * rng.uniform(0.5, 1.5), 0.3, 0.06 + 0.02 * rng.random(), 0.05, 0.9, mats[(i + k + side) % 3],
                       steps=3, stiff=1 - 0.7 * k / steps, widest=0.4)
    for i in range(4 + vines):
        m.leaf((0, 0, 0), i * GOLDEN, 0.9, 0.09, 0.055, 0.8, mats[i % 3], steps=3)
    return m


def creeping_ivy(size, stage, rng):
    """The star ivy again, for pots on a table: its vines fall over the rim and creep on over the table."""
    m = Model()
    mats = [m.mat("foliage.ivy_a", "#7fb05a"), m.mat("foliage.ivy_b", "#a5c86a"), m.mat("foliage.ivy_c", "#5f9450")]
    vines = (3, 5, 8, 11)[stage]
    table, rim = -0.195, 0.19
    for i in range(vines):
        turn = i * GOLDEN
        length = 0.6 * size * rng.uniform(0.7, 1.0)
        # Along the soil, over the rim, down the side, and out.
        path = [Vector((0.03, 0, 0.0)), Vector((0.12, 0, 0.075)), Vector((rim, 0, 0.03)), Vector((rim + 0.015, 0, table)), Vector((rim + 0.2, 0, table))]
        points, left = [path[0]], length
        for a, b in zip(path, path[1:]):
            steps = max(1, round((b - a).length / 0.045))
            for k in range(steps):
                step = (b - a) / steps
                if left <= 0:
                    break
                points.append(points[-1] + step)
                left -= step.length
        bend = rng.uniform(-0.25, 0.25)
        turned = []
        for k, p in enumerate(points):
            a = turn + bend * k / len(points)
            turned.append(Vector((p.x * math.cos(a), p.x * math.sin(a), p.z)))
        m.tube(turned, 0.004, mats[2], 4, lambda t: (t, 0.8, 0))
        for k in range(1, len(turned)):
            for side in (-1, 1):
                m.leaf(turned[k], turn + side * rng.uniform(0.4, 1.4), 0.35, 0.065 + 0.02 * rng.random(), 0.055, 0.6, mats[(i + k + side) % 3],
                       steps=3, stiff=1 - 0.5 * k / len(turned), widest=0.4)
    for i in range(4 + vines):
        m.leaf((0, 0, 0), i * GOLDEN, 0.9, 0.1 * (0.6 + 0.4 * size), 0.06, 0.8, mats[i % 3], steps=3)
    return m


PLANTS = {f.__name__: f for f in (moon_fern, star_cactus, cloud_leaf, ribbon_palm, comet_lily, star_ivy, creeping_ivy)}


def plant(kind, stage):
    PLANTS[kind](STAGES[stage], stage, random.Random(kind)).build(f"{kind}_{stage + 1}", sharp=60)
