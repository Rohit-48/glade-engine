"""Characters. They all share one skeleton, so every clip fits every body. They face -Y."""
import math

import bpy
from mathutils import Vector

from shapes import Model

BONES = {
    # name: (parent, where it turns). All bones point up, so their axes are easy to think about.
    "hips": (None, (0, 0, 0.78)),
    "spine": ("hips", (0, 0, 0.92)),
    "chest": ("spine", (0, 0, 1.08)),
    "head": ("chest", (0, 0, 1.3)),
    # A carried pot follows this one.
    "carry": ("chest", (0, -0.36, 0.98)),
}
for side, name in ((1, "left"), (-1, "right")):
    # Their left is on +X, because they look towards -Y.
    BONES.update({
        "upper_arm_" + name: ("chest", (side * 0.165, 0, 1.2)),
        "lower_arm_" + name: ("upper_arm_" + name, (side * 0.27, 0, 0.98)),
        "hand_" + name: ("lower_arm_" + name, (side * 0.35, -0.02, 0.78)),
        "upper_leg_" + name: ("hips", (side * 0.085, 0, 0.76)),
        "lower_leg_" + name: ("upper_leg_" + name, (side * 0.09, 0, 0.42)),
        "foot_" + name: ("lower_leg_" + name, (side * 0.095, 0, 0.08)),
    })


def smooth(x):
    x = min(1.0, max(0.0, x))
    return x * x * (3 - 2 * x)


def skeleton():
    armature = bpy.data.armatures.new("skeleton")
    rig = bpy.data.objects.new("skeleton", armature)
    bpy.context.collection.objects.link(rig)
    bpy.context.view_layer.objects.active = rig
    bpy.ops.object.mode_set(mode="EDIT")
    for name, (parent, place) in BONES.items():
        bone = armature.edit_bones.new(name)
        bone.head, bone.tail = place, Vector(place) + Vector((0, 0, 0.1))
        bone.parent = armature.edit_bones[parent] if parent else None
    bpy.ops.object.mode_set(mode="OBJECT")
    return rig


def chain(*bones):
    """Shares for a limb that bends at the joints of these bones, from top to bottom."""
    heights = [BONES[name][1][2] for name in bones]

    def shares(p):
        for upper, lower, z in zip(bones, bones[1:], heights[1:]):
            t = smooth((p.z - z) / 0.08 + 0.5)
            if t >= 1:
                return {upper: 1}
            if t > 0:
                return {upper: t, lower: 1 - t}
        return {bones[-1]: 1}
    return shares


def spine(p):
    return chain("chest", "spine", "hips")(p)


def body(m, look):
    skin, hair = m.mat("skin", look["skin"]), m.mat("hair", look["hair"])
    shirt, trousers = m.mat("shirt", look["shirt"]), m.mat("trousers", look["trousers"])
    shoes, dark = m.mat("shoes", look["shoes"]), m.mat("eyes", "#2b2024")
    m.bones = spine
    m.lathe([(0.125, 0.72), (0.15, 0.78), (0.14, 0.9), (0.15, 1.02), (0.165, 1.14), (0.15, 1.21), (0.07, 1.26)], shirt, 20, squash=(1.08, 0.78))
    m.lathe([(0.12, 0.69), (0.155, 0.74), (0.155, 0.84), (0.14, 0.86)], trousers, 20, squash=(1.08, 0.8))
    for name in ("left", "right"):
        arm = [Vector(BONES[b + name][1]) for b in ("upper_arm_", "lower_arm_", "hand_")]
        m.bones = chain("upper_arm_" + name, "lower_arm_" + name, "hand_" + name)
        steps = [arm[0].lerp(arm[1], t / 4) for t in range(4)] + [arm[1].lerp(arm[2], t / 4) for t in range(3)]
        m.tube([arm[0] + Vector((0, 0, 0.02))] + steps, [0.03, 0.062, 0.06, 0.055, 0.052, 0.054, 0.054, 0.056], shirt, 10)
        m.tube([arm[1].lerp(arm[2], 0.45), arm[2]], [0.036, 0.032], skin, 10)
        m.bones = lambda p, name=name: {"hand_" + name: 1}
        m.ball(arm[2] + Vector((0, -0.005, -0.045)), (0.036, 0.046, 0.06), skin, 10, 8)
        leg = [Vector(BONES[b + name][1]) for b in ("upper_leg_", "lower_leg_", "foot_")]
        m.bones = chain("upper_leg_" + name, "lower_leg_" + name, "foot_" + name)
        steps = [leg[0].lerp(leg[1], t / 4) for t in range(4)] + [leg[1].lerp(leg[2], t / 4) for t in range(5)]
        m.tube(steps, [0.08, 0.082, 0.078, 0.072, 0.068, 0.066, 0.064, 0.062, 0.066], trousers, 10)
        m.bones = lambda p, name=name: {"foot_" + name: 1}
        m.ball(leg[2] + Vector((0, -0.045, -0.025)), (0.06, 0.12, 0.055), shoes, 12, 8)
    # The head is large, so that faces read from far away.
    m.bones = lambda p: {"head": 1}
    m.tube([(0, 0, 1.22), (0, -0.005, 1.34)], [0.055, 0.052], skin, 10)
    m.ball((0, -0.01, 1.46), (0.158, 0.155, 0.175), skin, 20, 14)
    m.ball((0, -0.168, 1.44), (0.02, 0.022, 0.018), skin, 8, 6)
    for side in (-1, 1):
        m.ball((side * 0.158, 0, 1.45), (0.022, 0.03, 0.038), skin, 8, 6)
        m.ball((side * 0.06, -0.153, 1.475), (0.016, 0.012, 0.025), dark, 8, 6)
        m.box((side * 0.062, -0.158, 1.518), (0.05, 0.012, 0.011), hair, 0, (0, side * 6, 0))
    m.box((0, -0.158, 1.385), (0.05, 0.012, 0.009), m.mat("mouth", "#9c5a4c"), 0)
    look["style"](m, hair, look)
    m.bones = None


def bun(m, hair, look):
    m.ball((0, 0.035, 1.5), (0.17, 0.15, 0.165), hair, 18, 12, (-20, 0, 0))
    for x, turn in ((-0.09, 30), (0.0, -8), (0.09, -34)):
        m.ball((x, -0.085, 1.612), (0.07, 0.045, 0.03), hair, 10, 8, (0, turn, 0))
    m.ball((0.0, 0.14, 1.65), (0.085, 0.08, 0.08), hair, 12, 10)


def short_hair(m, hair, look):
    """And a cap, which makes customers easy to tell from the shopkeeper."""
    m.ball((0, 0.03, 1.49), (0.168, 0.152, 0.165), hair, 18, 12, (-16, 0, 0))
    cap = m.mat("cap", look["cap"])
    m.lathe([(0.172, 1.545), (0.168, 1.59), (0.13, 1.655), (0.06, 1.685), (0.004, 1.69)], cap, 20, squash=(1, 0.97))
    m.ball((0, -0.14, 1.552), (0.13, 0.11, 0.012), cap, 16, 8, (-8, 0, 0))


def bob(m, hair, look):
    """Hair to the chin and round glasses."""
    m.ball((0, 0.03, 1.49), (0.178, 0.16, 0.178), hair, 18, 12, (-14, 0, 0))
    m.lathe([(0.15, 1.36), (0.178, 1.4), (0.18, 1.5)], hair, 20, (0, 0.045, 0), squash=(1, 0.75))
    frame = m.mat("glasses", "#3a3340")
    for side in (-1, 1):
        ring = [(side * 0.062 + 0.036 * math.cos(math.tau * k / 12), -0.168, 1.475 + 0.036 * math.sin(math.tau * k / 12)) for k in range(13)]
        m.tube(ring, 0.006, frame, 5)
    m.tube([(-0.026, -0.17, 1.478), (0.026, -0.17, 1.478)], 0.005, frame, 5)


def wide_coat(m):
    """A long coat that gets wider at the bottom, with a big collar and buttons."""
    coat, trim = m.mat("coat", "#b5533f"), m.mat("coat_trim", "#e8d7b0")
    m.bones = spine
    m.lathe([(0.262, 0.46), (0.25, 0.5), (0.215, 0.68), (0.185, 0.86), (0.18, 1.0), (0.186, 1.12), (0.165, 1.215), (0.09, 1.26)], coat, 24, squash=(1.08, 0.88))
    m.lathe([(0.268, 0.45), (0.27, 0.475), (0.258, 0.5)], trim, 24, squash=(1.08, 0.88))
    for z, y in ((1.08, -0.168), (0.95, -0.163), (0.82, -0.172)):
        m.ball((0, y, z), (0.016, 0.01, 0.016), trim, 8, 6)
    m.bones = lambda p: {"chest": 1}
    m.lathe([(0.085, 1.2), (0.15, 1.205), (0.135, 1.25), (0.08, 1.275)], trim, 20, squash=(1.08, 0.95))


def sun_hat(m, hair, look):
    """A wide straw hat, a moustache and a little grey hair."""
    m.ball((0, 0.03, 1.47), (0.166, 0.148, 0.15), hair, 18, 12, (-10, 0, 0))
    straw, band = m.mat("hat", look["cap"]), m.mat("hat_band", "#7a4a35")
    m.lathe([(0.17, 1.575), (0.3, 1.55), (0.305, 1.562), (0.17, 1.592), (0.16, 1.66), (0.12, 1.705), (0.004, 1.715)], straw, 24)
    m.lathe([(0.172, 1.588), (0.17, 1.625), (0.165, 1.63)], band, 24)
    for side in (-1, 1):
        m.ball((side * 0.03, -0.168, 1.405), (0.034, 0.014, 0.012), hair, 10, 6, (0, side * 14, 0))


def travel_clothes(m):
    """A waistcoat and a rucksack."""
    vest, pack, strap = m.mat("vest", "#5f7a5c"), m.mat("pack", "#c08a4a"), m.mat("strap", "#5e3d2b")
    m.bones = spine
    m.lathe([(0.158, 0.8), (0.166, 0.84), (0.16, 0.92), (0.17, 1.03), (0.18, 1.13), (0.155, 1.215)], vest, 20, squash=(1.08, 0.84))
    m.bones = lambda p: {"chest": 1}
    m.box((0, 0.2, 0.86), (0.25, 0.13, 0.32), pack, 0.03)
    m.box((0, 0.272, 0.89), (0.17, 0.04, 0.13), pack, 0.015)
    m.tube([(-0.14, 0.2, 1.215), (0.14, 0.2, 1.215)], 0.045, m.mat("blanket", "#7d9bb5"), 10)
    for side in (-1, 1):
        m.tube([(side * 0.09, 0.14, 1.17), (side * 0.105, 0.0, 1.235), (side * 0.11, -0.125, 1.13), (side * 0.12, -0.12, 0.98), (side * 0.13, 0.1, 0.9)], 0.014, strap, 6)


def customer_clothes(m):
    """An open jacket collar and a bag on a strap."""
    bag, strap = m.mat("bag", "#8a5a3c"), m.mat("strap", "#5e3d2b")
    m.bones = spine
    m.lathe([(0.153, 0.8), (0.165, 0.83), (0.158, 0.88)], m.mat("jacket_rim", "#e8e2da"), 20, squash=(1.08, 0.8))
    m.tube([(0.1, -0.09, 1.2), (0.0, -0.142, 1.05), (-0.13, -0.11, 0.86), (-0.17, 0.0, 0.8)], 0.012, strap, 6)
    m.tube([(0.1, 0.08, 1.2), (0.0, 0.13, 1.05), (-0.13, 0.1, 0.86), (-0.17, 0.0, 0.8)], 0.012, strap, 6)
    m.box((-0.2, 0.05, 0.64), (0.07, 0.2, 0.17), bag, 0.02)


def keeper_clothes(m):
    """An apron with a pocket, a neckerchief and gloves in the pocket."""
    apron, strap = m.mat("apron", "#3f7f78"), m.mat("apron_dark", "#2f625d")
    kerchief = m.mat("kerchief", "#e6b54a")
    m.bones = spine
    rows = [(1.16, 0.075, -0.128), (1.05, 0.1, -0.132), (0.92, 0.14, -0.125), (0.8, 0.165, -0.13), (0.62, 0.18, -0.135), (0.5, 0.185, -0.138)]
    points, faces = [], []
    for z, half, y in rows:
        for k in range(7):
            u = k / 3 - 1
            points.append((u * half, y + 0.085 * abs(u) ** 2.2, z))
    n = len(points)
    points += [(x, y + 0.02, z) for x, y, z in points]
    for r in range(len(rows) - 1):
        for k in range(6):
            a = r * 7 + k
            faces += [(a, a + 7, a + 8, a + 1), (n + a, n + a + 1, n + a + 8, n + a + 7)]
    m.add(points, faces, apron)
    m.box((0, -0.15, 0.72), (0.17, 0.02, 0.1), strap, 0.006)
    m.box((0.05, -0.155, 0.8), (0.03, 0.015, 0.07), m.mat("orange", "#d9803c"), 0.004, (0, 12, 0))
    m.lathe([(0.15, 0.885), (0.153, 0.9), (0.15, 0.925)], strap, 20, squash=(1.08, 0.8))
    m.bones = lambda p: {"chest": 1}
    for side in (-1, 1):
        m.tube([(side * 0.07, -0.125, 1.15), (side * 0.085, -0.06, 1.245), (side * 0.07, 0.07, 1.22)], 0.014, strap, 6)
    m.lathe([(0.075, 1.21), (0.088, 1.235), (0.072, 1.27)], kerchief, 16)
    m.ball((0, -0.1, 1.2), (0.05, 0.03, 0.045), kerchief, 10, 8)


CUSTOMER = {"skin": "#e0ab84", "hair": "#6b4a33", "shirt": "#6f8fae", "trousers": "#4c4a55", "shoes": "#37343c", "cap": "#c65b5b", "style": short_hair}
COLLECTOR = {"skin": "#f0c5a3", "hair": "#54365a", "shirt": "#b5533f", "trousers": "#3f3b48", "shoes": "#2f2a30", "style": bob}
TRAVELLER = {"skin": "#b97c58", "hair": "#cfc6ba", "shirt": "#e3d6bd", "trousers": "#7a6650", "shoes": "#4a3a30", "cap": "#e2c27c", "style": sun_hat}
KEEPER = {"skin": "#c98d66", "hair": "#4a2f33", "shirt": "#f0e6d2", "trousers": "#5b6470", "shoes": "#a2583a", "style": bun}


def animate(rig, name, frames, pose):
    """Bakes one clip. `pose` maps time from 0 to 1 to {bone: (offset, degrees)}, both in world axes."""
    rig.animation_data_create()
    action = bpy.data.actions.new(name)
    rig.animation_data.action = action
    for frame in range(0, frames + 1, 2):
        moves = pose(frame / frames)
        for bone in rig.pose.bones:
            bone.rotation_mode = "XYZ"
            offset, turn = moves.get(bone.name, ((0, 0, 0), (0, 0, 0)))
            # An upright bone has its own Y axis up and its Z axis towards -Y of the world.
            bone.location = (offset[0], offset[2], -offset[1])
            bone.rotation_euler = [math.radians(d) for d in (turn[0], turn[2], -turn[1])]
            for channel in ("location", "rotation_euler"):
                bone.keyframe_insert(channel, frame=frame)
    slot = rig.animation_data.action_slot
    rig.animation_data.action = None
    track = rig.animation_data.nla_tracks.new()
    track.name = name
    strip = track.strips.new(name, 0, action)
    strip.action_slot = slot


O = (0, 0, 0)


def idle(t):
    breath = math.sin(math.tau * t)
    return {
        "hips": ((0, 0, -0.004 * breath), O),
        "chest": (O, (1.2 * breath, 0, 0)),
        "head": (O, (-1.0 * breath, 0, 3 * math.sin(math.tau * t + 1))),
        "upper_arm_left": (O, (-4, 13 + breath, 0)), "upper_arm_right": (O, (-4, -13 - breath, 0)),
        "lower_arm_left": (O, (-14, 4, 0)), "lower_arm_right": (O, (-14, -4, 0)),
    }


def walk(t):
    """Two steps. Moves about 1.1 units."""
    pose = {"hips": ((0, 0, 0.018 * math.cos(2 * math.tau * t) - 0.02), (0, 0, 5 * math.sin(math.tau * t))),
            "chest": (O, (4, 0, -8 * math.sin(math.tau * t))), "head": (O, (-3, 0, 4 * math.sin(math.tau * t)))}
    for name, phase, side in (("left", 0, 1), ("right", 0.5, -1)):
        swing = math.sin(math.tau * (t + phase))
        lift = max(0.0, math.cos(math.tau * (t + phase)))
        pose["upper_leg_" + name] = (O, (-26 * swing - 6 * lift, 0, 0))
        pose["lower_leg_" + name] = (O, (8 + 42 * lift, 0, 0))
        pose["foot_" + name] = (O, (-8 * lift + 6 * swing, 0, 0))
        pose["upper_arm_" + name] = (O, (22 * swing, side * 13, 0))
        pose["lower_arm_" + name] = (O, (-24 + 8 * swing, side * 4, 0))
    return pose


def work(t):
    """Both hands on something at the height of a table."""
    a, b = math.sin(math.tau * t), math.sin(math.tau * t + 1.3)
    return {
        "spine": (O, (9, 0, 0)), "chest": (O, (7 + a, 0, 2 * b)), "head": (O, (4, 0, 6 * b)),
        "upper_arm_left": (O, (-24 + 3 * a, 14, 0)), "lower_arm_left": (O, (-52 + 6 * b, 0, -24)),
        "upper_arm_right": (O, (-24 + 3 * b, -14, 0)), "lower_arm_right": (O, (-52 + 6 * a, 0, 24)),
    }


def hold(pose):
    """The same movement with both hands around something at `carry`."""
    def held(t):
        moves = pose(t)
        moves.update({
            "upper_arm_left": (O, (-30, 16, 0)), "lower_arm_left": (O, (-60, 0, -32)),
            "upper_arm_right": (O, (-30, -16, 0)), "lower_arm_right": (O, (-60, 0, 32)),
        })
        return moves
    return held


def water(t):
    """Leans forward and tips what is in both hands."""
    tip = smooth(t * 4) * smooth((1 - t) * 4)
    moves = hold(idle)(t)
    moves.update({
        "spine": (O, (7 * tip, 0, 0)), "chest": (O, (5 * tip, 0, 2 * math.sin(2 * math.tau * t) * tip)),
        "carry": ((0, -0.05 * tip, 0.1 * tip), (36 * tip, 0, 0)),
        "upper_arm_left": (O, (-30 - 14 * tip, 16, 0)), "upper_arm_right": (O, (-30 - 14 * tip, -16, 0)),
    })
    return moves


def look(t):
    """Bends towards something on a shelf, with one hand at the chin."""
    a, b = math.sin(math.tau * t), math.sin(math.tau * t + 1.6)
    return {
        "hips": ((0, 0.03, -0.005), O),
        "spine": (O, (13 + 2 * a, 0, 0)), "chest": (O, (7, 0, 5 * b)), "head": (O, (5 + 3 * a, 4 * b, 12 * b)),
        "upper_arm_left": (O, (14, 12, 0)), "lower_arm_left": (O, (-10, 4, 0)),
        "upper_arm_right": (O, (-34 + a, -6, 0)), "lower_arm_right": (O, (-108, 0, 26)),
    }


def happy(t):
    """Two small hops, with a plant in both hands."""
    hop = abs(math.sin(math.tau * t)) * smooth((1 - t) * 5)
    crouch = abs(math.cos(math.tau * t)) * smooth(t * 5) * smooth((1 - t) * 5)
    moves = hold(idle)(t)
    moves.update({
        "hips": ((0, 0, 0.09 * hop - 0.03 * crouch), (0, 0, 6 * math.sin(math.tau * t))),
        "chest": (O, (-5 * hop, 0, 0)), "head": (O, (-9 * hop, 7 * math.sin(2 * math.tau * t), 0)),
        "carry": ((0, 0, 0.07 * hop), O),
        "upper_arm_left": (O, (-30 - 10 * hop, 16, 0)), "upper_arm_right": (O, (-30 - 10 * hop, -16, 0)),
    })
    for side in ("left", "right"):
        moves["upper_leg_" + side] = (O, (-14 * crouch, 0, 0))
        moves["lower_leg_" + side] = (O, (28 * crouch, 0, 0))
        moves["foot_" + side] = (O, (22 * hop - 14 * crouch, 0, 0))
    return moves


def annoyed(t):
    """Hands on the hips, shakes the head and taps a foot."""
    there = smooth(t * 5) * smooth((1 - t) * 5)
    tap = max(0.0, math.sin(4 * math.tau * t)) * there
    moves = idle(t)
    moves.update({
        "chest": (O, (-3 * there, 0, 0)), "head": (O, (5 * there, 0, 24 * math.sin(3 * math.tau * t) * there)),
        "foot_right": (O, (-20 * tap, 0, 0)),
    })
    for name, side in (("left", 1), ("right", -1)):
        moves["upper_arm_" + name] = (O, (-4 + 18 * there, side * (13 + 32 * there), 0))
        moves["lower_arm_" + name] = (O, (-14 - 20 * there, side * (4 - 74 * there), 0))
    return moves


CLIPS = {
    "idle": (72, idle), "walk": (24, walk), "work": (48, work),
    "carry_idle": (72, hold(idle)), "carry_walk": (24, hold(walk)), "water": (48, water),
    "look": (72, look), "happy": (36, happy), "annoyed": (36, annoyed),
}


def keeper():
    rig = skeleton()
    m = Model()
    body(m, KEEPER)
    keeper_clothes(m)
    m.build("keeper_body", sharp=50, rig=rig)
    for name, (frames, pose) in CLIPS.items():
        animate(rig, name, frames, pose)


def customer(look, clothes):
    """Has no clips of its own: the scene file takes them from the keeper."""
    rig = skeleton()
    m = Model()
    body(m, look)
    clothes(m)
    m.build("customer_body", sharp=50, rig=rig)


def customer_a():
    customer(CUSTOMER, customer_clothes)


def customer_b():
    customer(COLLECTOR, wide_coat)


def customer_c():
    customer(TRAVELLER, travel_clothes)
