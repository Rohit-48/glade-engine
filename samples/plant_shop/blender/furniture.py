"""Everything that stands, hangs or lies in and around the shop. Origins are on the floor, in the middle.
Things for the wall have theirs on the wall. All of them face -Y."""
import math
import random

from mathutils import Matrix, Vector

from shapes import TAU, Model

CREAM, WHITE, ORANGE = ("cream", "#e8e2da"), ("white", "#e9ecec"), ("orange", "#d9803c")
DARK, METAL, WOOD = ("seal", "#3d4450"), ("metal", "#8d97a3"), ("wood", "#b98555")
SOIL, TERRACOTTA = ("soil", "#4b3428"), ("terracotta", "#c56f45")
GREEN_LIGHT = ("glow", "#b8ff8a")
WARM_LIGHT = ("glow.warm", "#ffd9a0")
# Half the length of the string of lights, and where the large lamps hang on it.
CABLE = 4.35
LAMPS = (-1.65, 0.75, 3.05)


def workbench():
    m = Model()
    top, side, leg = m.mat(*ORANGE), m.mat("orange_dark", "#b8642c"), m.mat(*DARK)
    m.rounded((0, 0, 0.8), (2.4, 0.95, 0.07), 0.1, top, 0.02)
    m.box((0, 0, 0.66), (2.2, 0.8, 0.14), side, 0.02)
    for x in (-1.0, 1.0):
        m.box((x, 0, 0), (0.1, 0.7, 0.68), leg, 0.02)
    m.box((0, 0.1, 0.18), (2.0, 0.55, 0.04), m.mat(*WOOD), 0.01)
    # Drawers.
    for x in (-0.55, 0.55):
        m.box((x, -0.41, 0.68), (0.8, 0.03, 0.1), m.mat(*CREAM), 0.01)
        m.box((x, -0.435, 0.72), (0.2, 0.03, 0.025), leg, 0.005)
    # A cloth, a bowl of soil and some tools, all at the front. Pots stand at the back.
    m.box((0.35, -0.2, 0.868), (0.8, 0.4, 0.008), m.mat("cloth", "#e39a5b"), 0, (0, 0, 4))
    m.lathe([(0.1, 0), (0.15, 0.06), (0.16, 0.09), (0.135, 0.085), (0.02, 0.075)], m.mat(*TERRACOTTA), 20, (-0.3, -0.24, 0.87))
    m.lathe([(0.02, 0), (0.135, 0.005), (0.09, 0.035), (0.01, 0.05)], m.mat(*SOIL), 14, (-0.3, -0.24, 0.945))
    m.tube([(0.15, -0.28, 0.89), (0.37, -0.2, 0.89)], 0.018, m.mat(*WOOD))
    m.box((0.47, -0.165, 0.876), (0.2, 0.08, 0.02), m.mat(*METAL), 0.008, (0, 0, 20))
    m.tube([(0.65, -0.1, 0.89), (0.85, -0.22, 0.89)], 0.014, m.mat(*DARK))
    m.build("workbench")


def counter():
    m = Model()
    white, trim = m.mat(*WHITE), m.mat(*ORANGE)
    m.rounded((0, 0, 0.05), (1.7, 0.75, 0.85), 0.22, m.mat("counter_side", "#c9d2d6"), 0.02)
    m.rounded((0, 0, 0), (1.6, 0.66, 0.06), 0.2, m.mat(*DARK), 0.01)
    m.rounded((0, 0, 0.9), (1.85, 0.92, 0.06), 0.26, white, 0.02)
    m.rounded((0, 0, 0.8), (1.74, 0.79, 0.05), 0.23, trim, 0.01)
    m.build("counter")


def register():
    m = Model()
    body, dark = m.mat(*CREAM), m.mat(*DARK)
    m.rounded((0, 0, 0), (0.36, 0.3, 0.09), 0.05, body, 0.015)
    m.box((0, 0.06, 0.08), (0.3, 0.05, 0.24), body, 0.02, (-20, 0, 0))
    m.box((0, 0.028, 0.115), (0.25, 0.02, 0.17), m.mat("screen", "#4f8f7a"), 0.005, (-20, 0, 0))
    for i in range(6):
        m.box((-0.1 + 0.1 * (i % 3), -0.05 - 0.06 * (i // 3), 0.09), (0.06, 0.035, 0.015), m.mat(*ORANGE) if i == 5 else dark, 0.004)
    m.build("register")


def shelf():
    """Three boards. Pots stand on heights 0.35, 0.85 and 1.35."""
    m = Model()
    board, post = m.mat(*WOOD), m.mat(*METAL)
    for z in (0.31, 0.81, 1.31):
        m.box((0, 0, z), (1.5, 0.42, 0.04), board, 0.01)
        m.box((0, -0.205, z - 0.02), (1.5, 0.02, 0.06), m.mat(*ORANGE), 0.005)
    for x in (-0.72, 0.72):
        for y in (-0.17, 0.17):
            m.box((x, y, 0), (0.045, 0.045, 1.5), post, 0)
    m.build("shelf")


def wall_shelf():
    m = Model()
    m.box((0, -0.14, 0), (1.3, 0.28, 0.035), m.mat(*WOOD), 0.01)
    for x in (-0.5, 0.5):
        m.tube([(x, 0, -0.16), (x, -0.22, 0)], 0.015, m.mat(*METAL))
    m.build("wall_shelf")


def window_bench():
    """Low and long, for the plants that like the sun."""
    m = Model()
    m.box((0, 0, 0.42), (3.6, 0.62, 0.06), m.mat("bench", "#c8ccca"), 0.02)
    m.box((0, 0, 0), (3.4, 0.4, 0.42), m.mat("bench_side", "#8796a3"), 0.03)
    m.box((0, -0.3, 0.44), (3.56, 0.03, 0.05), m.mat(*ORANGE), 0.01)
    m.box((0, 0.3, 0.44), (3.56, 0.03, 0.05), m.mat(*ORANGE), 0.01)
    m.build("window_bench")


def seed_cabinet():
    m = Model()
    m.rounded((0, 0, 0.12), (1.25, 0.55, 1.4), 0.14, m.mat(*WHITE), 0.06)
    m.rounded((0, 0, 0), (1.1, 0.45, 0.14), 0.12, m.mat(*DARK), 0)
    for row in range(3):
        for column in range(3):
            at = (-0.38 + 0.38 * column, -0.275, 0.25 + 0.3 * row)
            m.box(at, (0.33, 0.03, 0.25), m.mat("drawer", "#d3dadd"), 0.015)
            m.box((at[0], at[1] - 0.02, at[2] + 0.17), (0.12, 0.03, 0.025), m.mat(*DARK), 0.005)
            label = ("#d9803c", "#7fa650", "#c65b5b", "#e2b84a", "#5b7fb8", "#8d6bb0")[(row * 3 + column) % 6]
            m.box((at[0], at[1] - 0.016, at[2] + 0.05), (0.1, 0.01, 0.08), m.mat("label" + label, label), 0)
    m.box((0, -0.28, 1.2), (0.7, 0.03, 0.2), m.mat("cabinet_screen", "#2f4a52"), 0.02)
    m.box((-0.12, -0.3, 1.29), (0.34, 0.012, 0.03), m.mat(*GREEN_LIGHT), 0)
    m.build("seed_cabinet")


def water_tank():
    m = Model()
    body, trim = m.mat("tank", "#6d9fc0"), m.mat(*CREAM)
    m.lathe([(0.3, 0), (0.33, 0.04), (0.33, 0.12), (0.3, 0.14)], m.mat(*DARK), 24)
    m.lathe([(0.3, 0.12), (0.3, 1.0), (0.24, 1.12), (0.08, 1.16)], body, 24)
    for z in (0.35, 0.85):
        m.lathe([(0.305, z), (0.325, z + 0.01), (0.325, z + 0.06), (0.305, z + 0.07)], trim, 24)
    m.tube([(0, -0.28, 0.6), (0, -0.42, 0.6), (0, -0.46, 0.54)], 0.03, m.mat(*METAL))
    m.box((0, -0.38, 0.62), (0.14, 0.03, 0.03), m.mat(*ORANGE), 0.01)
    m.build("water_tank")


def watering_can():
    m = Model()
    body = m.mat("can", "#5f9d8d")
    m.lathe([(0.1, 0), (0.115, 0.02), (0.095, 0.17), (0.075, 0.19)], body, 18)
    m.tube([(-0.09, 0, 0.05), (-0.2, 0, 0.14), (-0.25, 0, 0.21)], [0.022, 0.016, 0.014], body)
    m.lathe([(0.012, 0), (0.035, 0.03), (0.03, 0.035)], m.mat(*ORANGE), 12, (-0.258, 0, 0.21))
    m.tube([(0.07, 0, 0.18), (0.14, 0, 0.22), (0.17, 0, 0.13), (0.1, 0, 0.05)], 0.012, m.mat(*DARK))
    m.build("watering_can")


def soil_bin():
    m = Model()
    m.box((0, 0, 0), (0.7, 0.55, 0.5), m.mat(*WOOD), 0.02)
    for z in (0.06, 0.38):
        m.box((0, 0, z), (0.73, 0.58, 0.05), m.mat(*METAL), 0.01)
    m.box((0, 0, 0.49), (0.62, 0.47, 0.03), m.mat(*SOIL), 0.01)
    m.ball((0.05, 0.02, 0.5), (0.24, 0.17, 0.12), m.mat(*SOIL), 12, 8)
    m.tube([(-0.16, -0.05, 0.56), (-0.24, -0.1, 0.8)], 0.016, m.mat(*ORANGE))
    m.box((-0.13, -0.03, 0.47), (0.09, 0.03, 0.12), m.mat(*METAL), 0.01, (10, 20, 0))
    m.build("soil_bin")


def mat():
    """Lies in front of the door."""
    m = Model()
    m.rounded((0, 0, 0), (1.5, 0.8, 0.02), 0.12, m.mat("mat_rim", "#a85a30"), 0.005)
    m.rounded((0, 0, 0.018), (1.36, 0.66, 0.008), 0.08, m.mat(*ORANGE), 0)
    m.build("mat")


def rug():
    """Round, for the middle of the shop."""
    m = Model()
    for radius, z, color in ((1.05, 0.0, "#3f7f78"), (0.92, 0.012, "#e9dcc3"), (0.8, 0.02, "#4d918a"), (0.4, 0.028, "#e6b54a")):
        m.lathe([(radius, z), (radius, z + 0.012), (0.01, z + 0.012)], m.mat("rug" + color, color), 40, squash=(1, 0.8))
    m.build("rug")


def compost_bin():
    m = Model()
    m.lathe([(0.19, 0), (0.24, 0.5), (0.25, 0.52)], m.mat("bin", "#5e7a5a"), 20)
    m.lathe([(0.26, 0.5), (0.26, 0.55), (0.12, 0.6), (0.02, 0.61)], m.mat(*DARK), 20)
    m.ball((0, 0, 0.62), (0.05, 0.05, 0.03), m.mat(*ORANGE), 10, 6)
    m.build("compost_bin")


def crate():
    m = Model()
    for z in (0.02, 0.13, 0.24):
        for y in (-0.19, 0.19):
            m.box((0, y, z), (0.56, 0.02, 0.09), m.mat(*WOOD), 0.006)
        for x in (-0.27, 0.27):
            m.box((x, 0, z), (0.02, 0.36, 0.09), m.mat(*WOOD), 0.006)
    m.box((0, 0, 0.01), (0.54, 0.36, 0.02), m.mat("wood_dark", "#8a5f3b"), 0)
    for i in range(3):
        m.ball((-0.16 + 0.16 * i, 0, 0.14), (0.09, 0.12, 0.12), m.mat("sack", "#d8c39a"), 10, 8)
    m.build("crate")


def farm_lift():
    """A shaft in the back wall. A plant from the roof comes down in it and stops at 0.7. The front is open."""
    m = Model()
    frame, dark, orange = m.mat("console_top", "#6b7c8c"), m.mat("screen_dark", "#24414a"), m.mat(*ORANGE)
    m.box((0, 0, 0), (0.8, 0.5, 0.62), m.mat("console", "#4a5968"), 0.02)
    m.box((0, 0.22, 0.6), (0.74, 0.05, 1.25), dark, 0.0)
    for x in (-0.37, 0.37):
        m.box((x, 0, 0.6), (0.07, 0.5, 1.3), frame, 0.015)
        m.box((x * 0.86, -0.12, 0.66), (0.025, 0.025, 1.2), m.mat(*METAL), 0)
        m.box((x * 1.0, -0.256, 0.7), (0.035, 0.012, 1.05), m.mat(*GREEN_LIGHT), 0)
    m.box((0, 0, 1.82), (0.86, 0.54, 0.16), orange, 0.03)
    # An arrow that points down, and the button.
    for i in range(4):
        m.box((0, -0.275, 1.94 - 0.022 * i), (0.16 - 0.04 * i, 0.012, 0.018), m.mat(*CREAM), 0)
    m.box((0, -0.255, 0.3), (0.5, 0.02, 0.2), m.mat(*CREAM), 0.01)
    for i in range(3):
        m.ball((-0.14 + 0.14 * i, -0.27, 0.4), (0.035, 0.02, 0.035), orange if i == 1 else dark, 10, 6)
    m.build("farm_lift")


def farm_lift_platform():
    """The part that moves. A pot stands on its origin."""
    m = Model()
    m.box((0, 0, -0.05), (0.62, 0.4, 0.05), m.mat(*CREAM), 0.012)
    m.box((0, -0.2, -0.045), (0.62, 0.015, 0.04), m.mat(*ORANGE), 0)
    m.build("farm_lift_platform")


def farm_bed():
    """A garden bed for the roof, with room for three plants in a row. The soil is at 0.26."""
    m = Model()
    wood, dark = m.mat(*WOOD), m.mat("wood_dark", "#8a5f3b")
    for y in (-0.21, 0.21):
        for z in (0.0, 0.15):
            m.box((0, y, z), (0.98, 0.035, 0.14), wood, 0.01)
    for x in (-0.475, 0.475):
        for z in (0.0, 0.15):
            m.box((x, 0, z), (0.035, 0.42, 0.14), wood, 0.01)
        for y in (-0.2, 0.2):
            m.box((x, y, -0.25), (0.06, 0.06, 0.57), dark, 0.008)
    m.box((0, 0, 0.1), (0.94, 0.4, 0.16), m.mat("soil", "#4b3527"), 0.02)
    m.build("farm_bed")


def pipes():
    m = Model()
    for i, (z, radius, color) in enumerate(((0.0, 0.05, METAL), (0.14, 0.035, ("pipe_blue", "#6f93ab")), (0.25, 0.028, ORANGE))):
        mat = m.mat(*color)
        m.tube([(-0.7, -0.07, z), (0.35, -0.07, z), (0.42 + i * 0.09, -0.07, z - 0.07), (0.42 + i * 0.09, -0.07, -0.9)], radius, mat)
        for x in (-0.5, 0.1):
            m.box((x, -0.05, z - radius - 0.012), (0.05, 0.1, 2 * radius + 0.024), m.mat(*DARK), 0.006)
    m.build("pipes")


def wall_parts():
    """Vents, boxes and cables between two ribs. The origin is on the wall, at the bottom."""
    m = Model()
    box, dark, pale = m.mat("console_top", "#6b7c8c"), m.mat("console", "#4a5968"), m.mat("rib", "#9aabb8")
    m.box((-0.33, -0.05, 0.16), (0.5, 0.1, 0.36), box, 0.02)
    for i in range(5):
        m.box((-0.33, -0.105, 0.2 + 0.06 * i), (0.4, 0.02, 0.025), dark, 0)
    m.box((0.3, -0.04, 0.1), (0.42, 0.08, 0.62), dark, 0.02)
    m.box((0.3, -0.09, 0.5), (0.3, 0.02, 0.14), m.mat("screen_dark", "#24414a"), 0.005)
    m.box((0.22, -0.104, 0.55), (0.08, 0.01, 0.03), m.mat(*GREEN_LIGHT), 0)
    for i in range(3):
        m.box((0.2 + 0.1 * i, -0.09, 0.36), (0.05, 0.03, 0.05), m.mat(*(ORANGE if i == 1 else CREAM)), 0.008)
    m.box((0.3, -0.09, 0.16), (0.3, 0.02, 0.12), box, 0.01)
    for i in range(3):
        x = -0.5 + 0.09 * i
        m.tube([(x, -0.04, 0.5), (x, -0.06, 0.66), (x + 0.3, -0.07, 0.78 + 0.04 * i), (0.62, -0.05, 0.76 + 0.04 * i)], 0.016, [pale, m.mat(*ORANGE), dark][i], 6)
    m.build("wall_parts")


def strip_light():
    """A glowing strip for the wall, 0.9 long."""
    m = Model()
    m.box((0, -0.02, -0.05), (0.98, 0.05, 0.1), m.mat("console", "#4a5968"), 0.015)
    m.box((0, -0.05, -0.02), (0.9, 0.02, 0.04), m.mat(*GREEN_LIGHT), 0)
    m.build("strip_light")


def grow_lamp():
    """A bar of light over the workbench, on two posts. The origin is on the table, below the middle of the bar."""
    m = Model()
    for x in (-1.1, 1.1):
        m.tube([(x, 0, 0), (x, 0, 1.2)], 0.018, m.mat(*DARK), 8)
        m.lathe([(0.055, 0), (0.055, 0.015), (0.02, 0.03)], m.mat(*ORANGE), 14, (x, 0, 0))
        m.ball((x, 0, 1.21), (0.03, 0.03, 0.03), m.mat(*ORANGE), 10, 8)
    # Well above the eyes of somebody who works here.
    m.box((0, 0, 1.2), (2.2, 0.07, 0.035), m.mat(*CREAM), 0.01)
    m.box((0, 0, 1.18), (2.08, 0.045, 0.02), m.mat("glow.lamp", "#ffb7e4"), 0)
    m.build("grow_lamp")


def cable(x):
    """How high the string of lights hangs above the floor at x. Both ends are at the ceiling."""
    return 2.42 + 0.3 * (x / CABLE) ** 2


def light_string():
    """Hangs from one end of the shop to the other. Its origin is on the floor."""
    m = Model()
    m.tube([(x / 8 * CABLE, 0, cable(x / 8 * CABLE)) for x in range(-8, 9)], 0.008, m.mat(*DARK), 6)
    for i in range(-7, 8):
        x = i * 0.56
        # The large lamps hang there.
        if min(abs(x - lamp) for lamp in LAMPS) < 0.2:
            continue
        m.lathe([(0.014, -0.05), (0.014, 0.0), (0.006, 0.012)], m.mat(*ORANGE), 8, (x, 0, cable(x)))
        m.ball((x, 0, cable(x) - 0.075), (0.028, 0.028, 0.034), m.mat(*WARM_LIGHT), 8, 6)
    for x in (-CABLE, CABLE):
        m.ball((x, 0, cable(x)), (0.035, 0.035, 0.035), m.mat(*ORANGE), 10, 6)
    m.build("light_string")


def hanging_lamp():
    """An old bowl turned over, with a bulb in it. The origin is where the cord begins, on the string of lights."""
    m = Model()
    m.tube([(0, 0, 0), (0, 0, -0.16)], 0.007, m.mat(*DARK), 6)
    m.lathe([(0.2, -0.31), (0.185, -0.25), (0.12, -0.19), (0.035, -0.165), (0.02, -0.15)], m.mat(*TERRACOTTA), 22)
    m.lathe([(0.185, -0.312), (0.2, -0.312), (0.2, -0.296), (0.185, -0.296)], m.mat(*CREAM), 22, closed=False)
    m.ball((0, 0, -0.3), (0.075, 0.075, 0.07), m.mat(*WARM_LIGHT), 14, 10)
    m.build("hanging_lamp")


def bunk():
    """Where the keeper sleeps until there is a house: a shelf from the ship, a mattress and a warm blanket. The
    pillow is at -Y, next to the window."""
    m = Model()
    frame, wood = m.mat(*CREAM), m.mat(*WOOD)
    m.rounded((0, 0, 0.08), (0.84, 1.78, 0.2), 0.08, frame, 0.02)
    m.box((0, 0, 0), (0.7, 1.6, 0.1), m.mat(*DARK), 0.01)
    # Two drawers below, with their handles towards the shop.
    for y in (-0.42, 0.42):
        m.box((0.415, y, 0.115), (0.025, 0.72, 0.13), m.mat("drawer", "#d3dadd"), 0.008)
        m.box((0.435, y, 0.17), (0.02, 0.2, 0.022), m.mat(*DARK), 0.005)
    m.box((0, -0.87, 0.08), (0.84, 0.05, 0.62), wood, 0.02)
    m.box((0, 0.87, 0.08), (0.84, 0.05, 0.4), wood, 0.02)
    m.rounded((0, 0, 0.27), (0.76, 1.66, 0.13), 0.08, m.mat("sheet", "#f2ebdc"), 0.035)
    m.ball((0, -0.62, 0.43), (0.27, 0.16, 0.075), m.mat("pillow", "#e9ecec"), 16, 10)
    # The blanket is patched, like most things here.
    m.rounded((0, 0.24, 0.29), (0.82, 1.16, 0.145), 0.07, m.mat("blanket", "#4d918a"), 0.04)
    m.box((0, -0.29, 0.425), (0.8, 0.16, 0.02), m.mat("blanket_edge", "#e9dcc3"), 0.008)
    for x, y, color in ((-0.2, 0.05, "#d9803c"), (0.18, 0.32, "#e6b54a"), (-0.1, 0.58, "#c65b5b"), (0.24, 0.66, "#e9dcc3")):
        m.box((x, y, 0.43), (0.2, 0.2, 0.008), m.mat("patch" + color, color), 0, (0, 0, 6))
    m.build("bunk")


def bed_lamp():
    """Stands on the end of the bunk."""
    m = Model()
    m.lathe([(0.05, 0), (0.05, 0.012), (0.015, 0.02)], m.mat(*ORANGE), 14)
    m.tube([(0, 0, 0.01), (0, 0, 0.2), (0.03, 0.03, 0.27), (0.08, 0.06, 0.28)], 0.008, m.mat(*DARK), 6)
    m.lathe([(0.07, 0.2), (0.055, 0.26), (0.02, 0.29)], m.mat(*CREAM), 16, (0.08, 0.06, 0))
    m.ball((0.08, 0.06, 0.205), (0.04, 0.04, 0.035), m.mat(*WARM_LIGHT), 10, 8)
    m.build("bed_lamp")


def wall_clock():
    m = Model()
    # Standing up: the circles are made lying down, and then face -Y.
    m.place = Matrix.Rotation(math.radians(90), 4, "X")
    m.lathe([(0.25, -0.1), (0.25, 0.05), (0.235, 0.065), (0.21, 0.065), (0.205, 0.04)], m.mat(*ORANGE), 40)
    m.lathe([(0.208, 0.03), (0.208, 0.042)], m.mat("clock_face", "#f7f0e2"), 40)
    for i in range(12):
        a = TAU * i / 12
        long, wide = (0.05, 0.016) if i % 3 == 0 else (0.028, 0.009)
        m.box((math.sin(a) * (0.192 - long / 2), math.cos(a) * (0.192 - long / 2), 0.04), (wide, long, 0.005), m.mat(*DARK), 0,
              (0, 0, -math.degrees(a)))
    m.build("wall_clock")


def clock_hour():
    m = Model()
    m.box((0, -0.053, -0.025), (0.02, 0.005, 0.135), m.mat(*DARK), 0)
    m.build("clock_hour")


def clock_minute():
    m = Model()
    m.box((0, -0.06, -0.03), (0.011, 0.005, 0.205), m.mat("minute_hand", "#b8642c"), 0)
    m.place = Matrix.Rotation(math.radians(90), 4, "X")
    m.lathe([(0.017, 0.045), (0.017, 0.066), (0.008, 0.07)], m.mat(*DARK), 12)
    m.build("clock_minute")


def sign_bracket():
    """Holds the sign away from the wall. The origin is on the wall, and the sign hangs 0.27 in front of it."""
    m = Model()
    m.box((0, 0.0, -0.07), (0.07, 0.03, 0.14), m.mat(*ORANGE), 0.01)
    m.tube([(0, 0.08, 0), (0, -0.34, 0)], 0.012, m.mat(*DARK), 8)
    m.ball((0, -0.35, 0), (0.02, 0.02, 0.02), m.mat(*ORANGE), 10, 6)
    m.tube([(0, 0, -0.06), (0, -0.09, -0.02), (0, -0.16, 0)], 0.007, m.mat(*DARK), 6)
    m.build("sign_bracket")


def sign():
    """Hangs below its origin and turns around it. The closed side faces -Y."""
    m = Model()
    for x in (-0.13, 0.13):
        m.tube([(0, 0, -0.012), (x, 0, -0.13)], 0.005, m.mat(*DARK), 6)
    m.box((0, 0, -0.4), (0.46, 0.022, 0.28), m.mat(*WOOD), 0.008)
    letters = m.mat("letters", "#f7f0e2")
    for turn, words, color in ((0, "CLOSED", "#4a5f86"), (180, "OPEN", "#5c8f4a")):
        side = -1 if turn == 0 else 1
        m.box((0, side * 0.012, -0.38), (0.42, 0.006, 0.24), m.mat("sign" + color, color), 0)
        m.text(words, (0, side * 0.0145, -0.2), 0.07 if turn == 0 else 0.095, letters, turn)
        for i in range(3):
            # Leaves below, folded at night.
            m.ball(((i - 1) * 0.06, side * 0.016, -0.315), (0.012 if turn == 0 else 0.022, 0.004, 0.028), letters, 10, 6,
                   (0, (i - 1) * (8 if turn == 0 else 32), 0))
    m.build("sign")


def plant_stand():
    """Four pots stand on it in a row, at 0.45."""
    m = Model()
    m.box((0, 0, 0.41), (1.52, 0.36, 0.04), m.mat("stand_top", "#d8b27c"), 0.012)
    m.box((0, 0, 0.33), (1.4, 0.28, 0.08), m.mat("stand_side", "#8796a3"), 0.01)
    for x in (-0.66, 0.66):
        for y in (-0.12, 0.12):
            m.box((x, y, 0), (0.045, 0.045, 0.34), m.mat(*DARK), 0.006)
    m.box((0, 0, 0.12), (1.3, 0.04, 0.03), m.mat(*DARK), 0.006)
    for y in (-0.18, 0.18):
        m.box((0, y, 0.415), (1.52, 0.015, 0.045), m.mat(*ORANGE), 0.004)
    m.build("plant_stand")


def sprinkler():
    m = Model()
    m.lathe([(0.12, 0), (0.12, 0.03), (0.05, 0.05), (0.035, 0.3), (0.05, 0.32), (0.05, 0.36), (0.02, 0.38)], m.mat(*METAL), 16)
    for i in range(3):
        a = TAU * i / 3
        m.tube([(0, 0, 0.35), (0.14 * math.cos(a), 0.14 * math.sin(a), 0.37)], 0.012, m.mat(*ORANGE), 6)
    m.build("sprinkler")


# Height of the pot, radius at the top, and how high the soil is.
POTS = {"pot_small": (0.17, 0.11, 0.145), "pot_medium": (0.25, 0.16, 0.215), "pot_large": (0.4, 0.25, 0.35)}


def pot(name):
    height, radius, soil = POTS[name]
    colors = {"pot_small": TERRACOTTA, "pot_medium": ("stone", "#8f9a9c"), "pot_large": ("glaze", "#d9d3c4")}
    m = Model()
    body = m.mat(*colors[name])
    if name == "pot_small":
        outline = [(0.7, 0), (0.92, 0.72), (1.04, 0.74), (1.06, 1.0), (0.93, 1.0), (0.9, 0.84)]
    elif name == "pot_medium":
        outline = [(0.6, 0), (0.85, 0.1), (1.02, 0.45), (1.0, 0.8), (0.95, 1.0), (0.86, 1.0), (0.86, 0.84)]
    else:
        outline = [(0.68, 0), (0.75, 0.04), (1.0, 0.92), (1.05, 0.95), (1.05, 1.0), (0.93, 1.0), (0.9, 0.86)]
    m.lathe([(r * radius, h * height) for r, h in outline], body, 20)
    m.lathe([(0.9 * radius, soil - 0.02), (0.88 * radius, soil), (0.02, soil + 0.012)], m.mat(*SOIL), 16)
    if name == "pot_large":
        m.lathe([(0.91 * radius, 0.62 * height), (0.97 * radius, 0.63 * height), (0.99 * radius, 0.7 * height), (0.95 * radius, 0.71 * height)], m.mat(*ORANGE), 20)
    m.build(name)


def grow_pot():
    """The pots that the player works with. Empty: the soil is a model of its own, 0.215 above the bottom."""
    m = Model()
    height, radius, _ = POTS["pot_medium"]
    outline = [(0.7, 0), (0.78, 0.04), (0.98, 0.82), (1.06, 0.84), (1.06, 1.0), (0.92, 1.0), (0.88, 0.86), (0.7, 0.2), (0.02, 0.2)]
    m.lathe([(r * radius, h * height) for r, h in outline], m.mat("grow_pot", "#efe6d6"), 24)
    m.lathe([(r * radius, h * height) for r, h in ((0.86, 0.34), (0.91, 0.35), (0.96, 0.56), (0.92, 0.57))], m.mat("grow_pot_band", "#4f86a3"), 24, closed=False)
    m.build("grow_pot")


def soil():
    """Fills a grow pot. The origin is where stems come out."""
    m = Model()
    m.lathe([(0.12, -0.05), (0.143, -0.01), (0.13, 0.004), (0.07, 0.01), (0.005, 0.003)], m.mat(*SOIL), 18)
    m.build("soil")


def spot():
    """Shows where a pot can be put down."""
    m = Model()
    m.lathe([(0.15, 0.002), (0.15, 0.01), (0.185, 0.01), (0.185, 0.002)], m.mat("spot", "#fff2b0"), 28, closed=False)
    m.build("spot")
    # Never drawn. Without it, a click into the ring would miss.
    solid = Model()
    solid.lathe([(0.185, 0.002), (0.185, 0.01)], solid.mat("spot", "#fff2b0"), 16)
    solid.build("col_spot")


def soil_scoop():
    m = Model()
    m.lathe([(0.02, 0), (0.075, 0.02), (0.09, 0.08), (0.08, 0.08), (0.07, 0.04)], m.mat(*METAL), 16)
    m.ball((0, 0, 0.075), (0.08, 0.08, 0.05), m.mat(*SOIL), 14, 8)
    m.tube([(0.08, 0, 0.06), (0.22, 0, 0.09)], 0.016, m.mat(*ORANGE))
    m.build("soil_scoop")


def seed_bag():
    m = Model()
    m.box((0, 0, 0), (0.15, 0.06, 0.19), m.mat("paper", "#e9d9b4"), 0.02)
    m.box((0, 0, 0.18), (0.16, 0.035, 0.035), m.mat("paper_fold", "#c9b488"), 0.006)
    m.ball((0, -0.03, 0.1), (0.045, 0.008, 0.045), m.mat("seed_label", "#7fa650"), 14, 8)
    m.build("seed_bag")


def pot_hanging():
    """The origin is where the strings start. The soil is 0.62 below it."""
    m = Model()
    m.lathe([(0.03, -0.8), (0.12, -0.78), (0.17, -0.68), (0.175, -0.6), (0.155, -0.6), (0.15, -0.63)], m.mat(*TERRACOTTA), 18)
    m.lathe([(0.15, -0.64), (0.14, -0.62), (0.02, -0.615)], m.mat(*SOIL), 14)
    for i in range(3):
        a = TAU * i / 3 + 0.4
        m.tube([(0.17 * math.cos(a), 0.17 * math.sin(a), -0.62), (0, 0, 0)], 0.007, m.mat("rope", "#c9b58a"), 5)
    m.build("pot_hanging")


def roof_unit():
    """Orange intake on the roof."""
    m = Model()
    m.rounded((0, 0, 0), (2.4, 1.2, 0.5), 0.45, m.mat(*CREAM), 0.08)
    m.rounded((0, 0, 0.45), (2.5, 1.3, 0.2), 0.5, m.mat(*ORANGE), 0.06)
    m.rounded((0.1, 0, 0.62), (1.6, 0.7, 0.05), 0.3, m.mat("intake", "#c9b9a2"), 0.02)
    for i in range(5):
        m.box((-0.4 + 0.25 * i, 0, 0.66), (0.08, 0.6, 0.03), m.mat(*DARK), 0.01)
    m.build("roof_unit")


def antenna():
    m = Model()
    m.lathe([(0.16, 0), (0.16, 0.05), (0.05, 0.08), (0.03, 0.9), (0.02, 0.95)], m.mat(*METAL), 14)
    m.lathe([(0.03, 0.9), (0.2, 0.98), (0.34, 1.1), (0.32, 1.1), (0.04, 0.95)], m.mat(*CREAM), 20)
    m.ball((0, 0, 1.2), (0.04, 0.04, 0.04), m.mat(*ORANGE), 10, 8)
    m.build("antenna")


def planter():
    """A long bed for outside."""
    m = Model()
    m.rounded((0, 0, 0), (2.6, 0.9, 0.42), 0.2, m.mat("planter", "#b9b1a2"), 0.04)
    m.rounded((0, 0, 0.4), (2.35, 0.65, 0.05), 0.12, m.mat(*SOIL), 0.01)
    m.build("planter")


def ground():
    """Paving around the ship, at the height of the landing legs."""
    m = Model()
    rng = random.Random(3)
    base = m.mat("ground", "#a78c78")
    m.lathe([(15, -0.3), (15, -0.02), (0.01, -0.02)], base, 48, squash=(1, 0.8))
    stone = [m.mat("slab" + str(i), c) for i, c in enumerate(("#c9bba8", "#beb09e", "#d2c5b3"))]
    # Metal plates where the ship has landed.
    metal = [m.mat("pad" + str(i), c) for i, c in enumerate(("#8a99a8", "#7f8e9e", "#94a2af"))]
    for i in range(-8, 9):
        for j in range(-6, 7):
            pad = abs(i * 2 + j % 2) < 8.5 and abs(j) < 4
            if (rng.random() < 0.25 and not pad) or abs(i) + abs(j) * 1.2 > 10.5:
                continue
            wide = 1.94
            at = (i * 2 + (j % 2), j * 1.5, -0.05)
            shades, turn = (metal, 0) if pad else (stone, rng.uniform(-1, 1))
            m.box(at, (wide, 1.44, 0.05 + rng.random() * 0.02), shades[rng.randrange(3)], 0.03, (0, 0, turn))
    for x in (-7.4, 7.4):
        for y in (-4.4, 4.4):
            m.box((x, y, 0.02), (1.5, 0.16, 0.012), m.mat(*ORANGE), 0)
            m.box((x + math.copysign(0.67, x), y - math.copysign(0.59, y), 0.02), (0.16, 1.2, 0.012), m.mat(*ORANGE), 0)
    m.build("ground")


def meadow():
    """Grass from the paving to the hills, and the hills themselves. It is only there to be looked at."""
    m = Model()
    rng = random.Random(12)
    green = m.mat("meadow", "#a3bf68")
    rings = [13.0 * 1.17 ** i for i in range(18)]
    around = 72
    bumps = [(rng.uniform(0, TAU), rng.uniform(0.6, 1.0)) for _ in range(5)]

    def height(radius, angle):
        wave = sum(size * math.sin((i + 2) * angle + turn) for i, (turn, size) in enumerate(bumps)) / 5
        far = min(1.0, max(0.0, (radius - 24) / 130))
        return -0.06 + far * (5.0 + 9.0 * wave)
    points = [(r * math.cos(TAU * k / around), r * math.sin(TAU * k / around), height(r, TAU * k / around)) for r in rings for k in range(around)]
    # Soft patches instead of lines between colours.
    patches = [(0.86 + 0.14 * math.sin(p[0] * 0.05 + 2 * math.sin(p[1] * 0.03)),) * 3 for p in points]
    faces = []
    for i in range(len(rings) - 1):
        for k in range(around):
            j = (k + 1) % around
            faces.append((i * around + k, (i + 1) * around + k, (i + 1) * around + j, i * around + j))
    m.add(points, faces, green, smooth_paint=patches)
    # Farther hills stand behind each other, and the haze makes each row paler.
    for distance, top, color in ((235, 24, "#6f9a68"), (330, 44, "#6b9484"), (450, 72, "#7c9ca6")):
        mat = m.mat("hill" + str(distance), color)
        waves = [(rng.randint(2, 11), rng.uniform(0, TAU), rng.uniform(0.3, 1)) for _ in range(7)]
        total = sum(w[2] for w in waves)
        crest = [top * (0.62 + 0.38 * sum(s * math.sin(n * TAU * k / 144 + t) for n, t, s in waves) / total * 1.8) for k in range(144)]
        ring = []
        for scale, lift in ((0.86, 0.0), (0.93, 0.7), (1.0, 1.0), (1.05, 0.8)):
            ring += [(distance * scale * math.cos(TAU * k / 144), distance * scale * math.sin(TAU * k / 144), crest[k] * lift - (6 if lift == 0 else 0)) for k in range(144)]
        m.add(ring, [(r * 144 + k, (r + 1) * 144 + k, (r + 1) * 144 + (k + 1) % 144, r * 144 + (k + 1) % 144) for r in range(3) for k in range(144)], mat)
    # Round trees in small groups, never right in front of the window.
    trunk = m.mat("trunk", "#7a5a42")
    crowns = [m.mat("crown" + str(i), c) for i, c in enumerate(("#5f8f4a", "#74a052", "#8aae58"))]
    for _ in range(26):
        angle, radius = rng.uniform(0, TAU), rng.uniform(24, 95)
        for _ in range(rng.randint(1, 4)):
            a, r = angle + rng.uniform(-0.1, 0.1), radius + rng.uniform(-4, 4)
            size, z = rng.uniform(1.5, 2.9), height(r, a % TAU)
            x, y = r * math.cos(a), r * math.sin(a)
            m.tube([(x, y, z - 0.4), (x, y, z + size * 1.2)], size * 0.09, trunk, 6)
            mat = crowns[rng.randrange(3)]
            m.ball((x, y, z + size * 1.75), (size * 0.95, size * 0.95, size * 0.85), mat, 12, 8)
            m.ball((x + size * 0.6, y + size * 0.2, z + size * 1.35), (size * 0.6, size * 0.6, size * 0.5), mat, 10, 7)
    m.build("meadow", sharp=180)


def shrub():
    """A dense bush for outside, about 1 wide."""
    m = Model()
    rng = random.Random(8)
    mats = [m.mat("foliage.shrub_a", "#6d9348"), m.mat("foliage.shrub_b", "#557c42"), m.mat("foliage.shrub_c", "#86a856")]
    m.ball((0, 0, 0.3), (0.38, 0.38, 0.32), m.mat("bush", "#3f5c36"), 12, 8)
    for i in range(170):
        turn, up = rng.uniform(0, TAU), math.asin(rng.uniform(-0.1, 1))
        way = Vector((math.cos(turn) * math.cos(up), math.sin(turn) * math.cos(up), math.sin(up)))
        root = Vector((0, 0, 0.3)) + Vector((way.x * 0.36, way.y * 0.36, way.z * 0.3))
        m.leaf(root, turn + rng.uniform(-0.6, 0.6), up * 0.7 + rng.uniform(0, 0.5), rng.uniform(0.14, 0.24), rng.uniform(0.08, 0.12),
               1.1, mats[rng.randrange(3)], steps=3, stiff=0.6)
    m.build("shrub", sharp=180)


FURNITURE = {
    f.__name__: f
    for f in (workbench, counter, register, shelf, wall_shelf, window_bench, seed_cabinet, water_tank, watering_can, soil_bin,
              mat, rug, compost_bin, crate, farm_lift, farm_lift_platform, farm_bed, pipes, wall_parts, strip_light, grow_lamp, light_string, hanging_lamp,
              bunk, bed_lamp, wall_clock, clock_hour, clock_minute, sign_bracket, sign, plant_stand, sprinkler, pot_hanging, roof_unit, antenna, planter,
              ground, meadow, shrub)
}
FURNITURE.update({name: lambda name=name: pot(name) for name in POTS})
FURNITURE.update({"grow_pot": grow_pot, "soil": soil, "spot": spot, "soil_scoop": soil_scoop, "seed_bag": seed_bag})
