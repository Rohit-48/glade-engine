"""Builds plain stand-in models so the engine never waits for finished art.

    blender -b --factory-startup -P blender/placeholders.py

Existing files are never overwritten: delete a file first to rebuild it. Replace any of these with
your own model by exporting over the same file name. Units: 1 = one creature length. Blender is
Z up, and the exporter converts to the engine's Y up. The camera looks towards Blender's +Y.
"""
import math
import os
import random

import bmesh
import bpy
import numpy as np
from mathutils import Matrix, Vector, noise

ASSETS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets")
OUT = os.path.join(ASSETS, "models")


def ground_height(x, y):
    """Gentle bumps. The layout uses it too, so that objects stand on the ground."""
    return 0.35 * noise.noise(Vector((x * 0.18, y * 0.18, 3.0)))


def blotch_image(name, colors, seed, size=256):
    """A soft, painterly texture that repeats without seams."""
    rng = np.random.default_rng(seed)
    y, x = np.mgrid[0:size, 0:size] / size
    pixels = np.ones((size, size, 4), dtype=np.float32)
    pixels[..., :3] = colors[0]
    for _ in range(90):
        cx, cy, radius = rng.random(), rng.random(), rng.uniform(0.04, 0.13)
        dx = np.abs(x - cx)
        dy = np.abs(y - cy)
        distance = np.hypot(np.minimum(dx, 1 - dx), np.minimum(dy, 1 - dy) * 1.5)
        cover = np.clip((radius - distance) / 0.03, 0, 1)[..., None] * 0.6
        color = np.array(colors[rng.integers(len(colors))], dtype=np.float32)
        pixels[..., :3] = pixels[..., :3] * (1 - cover) + color * cover
    image = bpy.data.images.new(name, size, size)
    image.pixels.foreach_set(pixels.ravel())
    image.pack()
    return image


def material(name, color=None, image=None, cutout=False):
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    shader = next(n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    if image:
        texture = mat.node_tree.nodes.new("ShaderNodeTexImage")
        texture.image = image
        mat.node_tree.links.new(texture.outputs["Color"], shader.inputs["Base Color"])
        if cutout:
            mat.node_tree.links.new(texture.outputs["Alpha"], shader.inputs["Alpha"])
    else:
        shader.inputs["Base Color"].default_value = (*color, 1.0)
    return mat


def mesh_object(name, bm, mat, parent=None):
    mesh = bpy.data.meshes.new(name)
    for face in bm.faces:
        face.smooth = True
    bm.to_mesh(mesh)
    bm.free()
    if mesh.color_attributes:
        # Only the active colour layer is exported.
        mesh.color_attributes.active_color_index = 0
        mesh.color_attributes.render_color_index = 0
    mesh.materials.append(mat)
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)
    obj.parent = parent
    return obj


def paint_ground(x, y):
    """Vertex colour of the terrain. Red is grass density, green is moss."""
    patches = noise.noise(Vector((x * 0.35, y * 0.35, 9.0)))
    grass = min(1.0, max(0.0, 0.95 + 0.5 * patches))
    moss = min(1.0, max(0.0, 0.3 - 1.2 * patches))
    return (grass, moss, 0.0, 1.0)


def terrain():
    bm = bmesh.new()
    paint = bm.verts.layers.float_color.new("Color")
    uv_layer = bm.loops.layers.uv.new("UVMap")
    bmesh.ops.create_grid(bm, x_segments=100, y_segments=100, size=20)
    for vertex in bm.verts:
        vertex.co.z = ground_height(vertex.co.x, vertex.co.y)
        vertex[paint] = paint_ground(vertex.co.x, vertex.co.y)
    for face in bm.faces:
        for loop in face.loops:
            loop[uv_layer].uv = loop.vert.co.xy / 5
    colors = [(0.13, 0.25, 0.10), (0.20, 0.39, 0.12), (0.10, 0.20, 0.12)]
    mesh_object("terrain", bm, material("terrain", image=blotch_image("ground", colors, 1)))


def rock(seed, scale):
    bm = bmesh.new()
    uv_layer = bm.loops.layers.uv.new("UVMap")
    bmesh.ops.create_icosphere(bm, subdivisions=4, radius=1)
    for vertex in bm.verts:
        bump = noise.noise(vertex.co * 0.9 + Vector((seed * 7.3, 0, 0)))
        p = vertex.co * (1 + 0.28 * bump)
        # Origin at the base, with the lowest part sunk slightly into the ground.
        vertex.co = Vector((p.x * scale[0], p.y * scale[1], (max(p.z, -0.35) + 0.25) * scale[2]))
    for face in bm.faces:
        for loop in face.loops:
            co = loop.vert.co
            loop[uv_layer].uv = (co.x * 0.3 + co.z * 0.1, co.y * 0.3 + co.z * 0.25)
    colors = [(0.42, 0.40, 0.33), (0.52, 0.47, 0.36), (0.30, 0.33, 0.31)]
    mesh_object("rock", bm, material("moss_rock", image=blotch_image("stone", colors, seed)))


def lathe(profile, segments=40):
    """Spins (radius, height) points around the vertical axis."""
    bm = bmesh.new()
    rings = [
        [
            bm.verts.new((r * math.cos(a), r * math.sin(a), z))
            for a in (i * math.tau / segments for i in range(segments))
        ]
        for r, z in profile
    ]
    for low, high in zip(rings, rings[1:]):
        for i in range(segments):
            j = (i + 1) % segments
            bm.faces.new((low[i], low[j], high[j], high[i]))
    bm.faces.new(reversed(rings[0]))
    bm.faces.new(rings[-1])
    return bm


POD = [(0.35, 0.25), (0.85, 0.5), (1.1, 1.0), (1.05, 1.6), (0.75, 2.2), (0.4, 2.6), (0.3, 2.7)]


def pod_radius(z):
    """Radius of the lantern at a height, as a smooth curve through POD."""
    k = next(i for i in range(len(POD) - 1) if z <= POD[i + 1][1] + 1e-6)
    r = [POD[min(max(k + i, 0), len(POD) - 1)][0] for i in (-1, 0, 1, 2)]
    t = (z - POD[k][1]) / (POD[k + 1][1] - POD[k][1])
    # Catmull-Rom spline.
    return 0.5 * (2 * r[1] + (r[2] - r[0]) * t + (2 * r[0] - 5 * r[1] + 4 * r[2] - r[3]) * t**2
                  + (3 * r[1] - r[0] - 3 * r[2] + r[3]) * t**3)


def marks_image(size=1024):
    """A climbing vine drawn in thin lines: a stem, leaf outlines, buds and a curl at the top."""
    v, u = np.mgrid[0:size, 0:size] / (size - 1)
    nearest = np.full((size, size), 9.0)

    def line(points):
        nonlocal nearest
        for (ax, ay), (bx, by) in zip(points, points[1:]):
            dx, dy = bx - ax, by - ay
            t = np.clip(((u - ax) * dx + (v - ay) * dy) / (dx * dx + dy * dy), 0, 1)
            nearest = np.minimum(nearest, np.hypot(u - ax - t * dx, v - ay - t * dy))

    def stem(t):
        return 0.5 + 0.07 * math.sin(t * 7), 0.06 + 0.68 * t

    line([stem(i / 40) for i in range(41)])
    for i, t in enumerate((0.12, 0.3, 0.48, 0.66, 0.84)):
        x, y = stem(t)
        side, length = (1 if i % 2 else -1), 0.27 - 0.03 * i
        angle = math.radians(38)
        ax, ay = side * math.cos(angle), math.sin(angle)
        for bulge in (1, -1):
            edge = [(s / 14, bulge * 0.24 * math.sin(math.pi * (s / 14) ** 0.8)) for s in range(15)]
            line([(x + length * (ax * a - side * ay * b), y + length * (ay * a + side * ax * b))
                  for a, b in edge])
        # A bud on the other side.
        nearest = np.minimum(nearest, np.hypot(u - x + side * 0.1, v - y - 0.05) - 0.006)
    x, y = stem(1)
    curl = [(x + 0.085 * (1 - s / 44) * math.sin(s * 0.26) + 0.012 * s / 44,
             y + 0.085 - 0.085 * (1 - s / 44) * math.cos(s * 0.26)) for s in range(40)]
    line(curl)
    pixels = np.ones((size, size, 4), dtype=np.float32)
    pixels[..., :3] = (0.55, 0.92, 1.0)
    pixels[..., 3] = np.clip((0.0055 - nearest) * size / 2.5 + 0.5, 0, 1)
    image = bpy.data.images.new("marks", size, size, alpha=True)
    image.alpha_mode = "STRAIGHT"
    image.pixels.foreach_set(pixels.ravel())
    image.pack()
    return image


def lantern():
    """A seed pod of glass. Material names choose the shading: glass, liquid and glow."""
    heights = [0.25 + 2.45 * i / 28 for i in range(29)]
    glass = mesh_object("glass", lathe([(pod_radius(z), z) for z in heights], 64),
                        material("glass", color=(0.86, 0.96, 0.93)))
    # Fills the whole inside. The engine cuts it off at the liquid's level.
    inside = [(pod_radius(z) * 0.93, z) for z in heights[1:-2]]
    mesh_object("liquid", lathe(inside, 64), material("liquid", color=(0.95, 0.42, 0.13)), glass)

    # A patch just outside the glass on the side that faces the camera.
    bm = bmesh.new()
    uv = bm.loops.layers.uv.new("UVMap")
    columns, rows = 24, 24
    grid = {}
    for i in range(columns + 1):
        for j in range(rows + 1):
            z = 0.55 + 1.6 * j / rows
            angle = math.radians(-150 + 85 * i / columns)
            r = pod_radius(z) + 0.012
            grid[i, j] = bm.verts.new((r * math.cos(angle), r * math.sin(angle), z))
    for i in range(columns):
        for j in range(rows):
            corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)]
            face = bm.faces.new([grid[c] for c in corners])
            for loop, (a, b) in zip(face.loops, corners):
                loop[uv].uv = (a / columns, b / rows)
    glow = material("glow", image=marks_image(), cutout=True)
    mesh_object("marks", bm, glow, glass)

    # Children with their own transforms, so the loader's hierarchy code gets used.
    wood = material("wood", color=(0.10, 0.06, 0.035))
    ring = mesh_object("base", lathe([(1.0, 0), (1.0, 0.6), (0.6, 1.0)]), wood, glass)
    ring.scale = (0.62, 0.62, 0.32)
    cap = mesh_object("cap", lathe([(1.0, 0), (1.15, 0.4), (0.3, 1.0)]), wood, glass)
    cap.location = (0, 0, 2.62)
    cap.scale = (0.38, 0.38, 0.4)


# Every bone points straight up, so that turning it around X, Y and Z always means pitch, twist and
# roll. Name: (parent, position of its joint).
CREATURE_BONES = {
    "root": (None, (0, 0, 0)),
    "hips": ("root", (0, 0, 0.08)),
    "chest": ("hips", (0, 0, 0.38)),
    "sprout": ("chest", (0, 0, 0.77)),
    "leaf_left": ("sprout", (-0.03, 0, 0.90)),
    "leaf_right": ("sprout", (0.03, 0, 0.90)),
    "foot_left": ("root", (-0.17, 0.05, 0.05)),
    "foot_right": ("root", (0.17, 0.05, 0.05)),
}


def smooth(x):
    x = min(1.0, max(0.0, x))
    return x * x * (3 - 2 * x)


def creature():
    """A round seed sprite with a sprout on its head. It faces Blender's +Y."""
    armature = bpy.data.armatures.new("skeleton")
    rig = bpy.data.objects.new("skeleton", armature)
    bpy.context.collection.objects.link(rig)
    bpy.context.view_layer.objects.active = rig
    bpy.ops.object.mode_set(mode="EDIT")
    for name, (parent, place) in CREATURE_BONES.items():
        bone = armature.edit_bones.new(name)
        bone.head, bone.tail = place, Vector(place) + Vector((0, 0, 0.12))
        bone.parent = armature.edit_bones[parent] if parent else None
    bpy.ops.object.mode_set(mode="OBJECT")

    def attach(obj, weights):
        """`weights` maps a point to {bone: share}."""
        bpy.context.view_layer.update()
        obj.data.transform(obj.matrix_world)
        obj.matrix_world = Matrix()
        for vertex in obj.data.vertices:
            for bone, share in weights(vertex.co).items():
                group = obj.vertex_groups.get(bone) or obj.vertex_groups.new(name=bone)
                group.add([vertex.index], share, "REPLACE")
        obj.modifiers.new("skeleton", "ARMATURE").object = rig
        obj.parent = rig

    def ball(name, mat, place, size, angle=0.0, taper=0.0):
        bm = bmesh.new()
        bmesh.ops.create_uvsphere(bm, u_segments=16, v_segments=10, radius=1)
        for vertex in bm.verts:
            vertex.co.x *= 1 - taper * max(0.0, vertex.co.z)
        obj = mesh_object(name, bm, mat)
        obj.location, obj.scale, obj.rotation_euler = place, size, (0, angle, 0)
        return obj

    def belly_to_head(co):
        share = smooth((co.z - 0.12) / 0.45)
        return {"hips": 1 - share, "chest": share}

    skin = material("skin", color=(0.80, 0.56, 0.30))
    dark = material("eyes", color=(0.02, 0.015, 0.02))
    leaf = material("sprout", color=(0.42, 0.62, 0.14))
    profile = [(0.05, 0.0), (0.24, 0.02), (0.36, 0.14), (0.395, 0.22), (0.40, 0.30), (0.39, 0.38),
               (0.37, 0.46), (0.33, 0.54), (0.28, 0.62), (0.16, 0.74), (0.04, 0.79)]
    attach(mesh_object("body", lathe(profile, 32), skin), belly_to_head)
    attach(mesh_object("stem", lathe([(0.035, 0.74), (0.03, 0.92)], 10), leaf), lambda co: {"sprout": 1})
    for side, end in ((-1, "left"), (1, "right")):
        attach(ball("eye", dark, (side * 0.13, 0.27, 0.55), (0.045, 0.035, 0.065)), belly_to_head)
        attach(ball("foot", skin, (side * 0.17, 0.10, 0.05), (0.12, 0.19, 0.07)),
               lambda co, end=end: {"foot_" + end: 1})
        attach(ball("leaf", leaf, (side * 0.17, 0, 1.02), (0.11, 0.035, 0.22), side * math.radians(48), 0.55),
               lambda co, end=end: {"leaf_" + end: 1})

    for name, (frames, pose) in CREATURE_CLIPS.items():
        animate(rig, name, frames, pose)


def animate(rig, name, frames, pose):
    """Bakes one clip. `pose` maps time from 0 to 1 to {bone: (offset, degrees, scale)}."""
    rig.animation_data_create()
    action = bpy.data.actions.new(name)
    rig.animation_data.action = action
    for frame in range(frames + 1):
        moves = pose(frame / frames)
        for bone in rig.pose.bones:
            bone.rotation_mode = "XYZ"
            offset, degrees, scale = moves.get(bone.name, ((0, 0, 0), (0, 0, 0), (1, 1, 1)))
            # Offsets are given in Blender's world axes. An upright bone has Y up and Z backwards.
            bone.location = (offset[0], offset[2], -offset[1])
            bone.rotation_euler = [math.radians(d) for d in degrees]
            bone.scale = (scale[0], scale[2], scale[1])
            for channel in ("location", "rotation_euler", "scale"):
                bone.keyframe_insert(channel, frame=frame)
    # The exporter turns every NLA track into a clip.
    slot = rig.animation_data.action_slot
    rig.animation_data.action = None
    strip = rig.animation_data.nla_tracks.new()
    strip.name = name
    strip = strip.strips.new(name, 0, action)
    strip.action_slot = slot


def squash(amount):
    """Positive is flatter. What is lost in height is gained in width, so the volume stays."""
    height = 1 - amount
    width = 1 / math.sqrt(height)
    return (width, width, height)


def idle_pose(t):
    breath = math.sin(math.tau * t)
    late = math.sin(math.tau * t - 0.9)
    return {
        "hips": ((0, 0, 0), (0, 0, 0), squash(0.025 * breath)),
        "chest": ((0, 0, 0), (0, 0, 1.5 * math.sin(math.tau * t + 1.0)), (1, 1, 1)),
        "sprout": ((0, 0, 0), (3 * late, 0, 0), (1, 1, 1)),
        "leaf_left": ((0, 0, 0), (0, 0, 5 * late), (1, 1, 1)),
        "leaf_right": ((0, 0, 0), (0, 0, -5 * late), (1, 1, 1)),
    }


# One cycle carries the creature four times this far: `stride` in the scene file.
STEP_REACH = 0.2


def foot_step(t):
    """Half a cycle on the ground, moving back evenly, then half a cycle through the air."""
    t %= 1.0
    if t < 0.5:
        return ((0, STEP_REACH * (1 - 4 * t), 0), (0, 0, 0), (1, 1, 1))
    swing = (t - 0.5) * 2
    lift = math.sin(math.pi * swing)
    return ((0, STEP_REACH * (2 * smooth(swing) - 1), 0.13 * lift), (-25 * lift, 0, 0), (1, 1, 1))


def walk_pose(t):
    side = math.sin(math.tau * t)
    bounce = math.cos(2 * math.tau * t)
    late = math.cos(2 * math.tau * t - 1.2)
    return {
        "hips": ((0, 0, 0.03 - 0.025 * bounce), (-7, 6 * side, -7 * side), squash(0.045 * bounce)),
        "chest": ((0, 0, 0), (0, -4 * side, 4 * side), (1, 1, 1)),
        "sprout": ((0, 0, 0), (8 + 7 * late, 0, 5 * side), (1, 1, 1)),
        "leaf_left": ((0, 0, 0), (0, 0, 14 * late), (1, 1, 1)),
        "leaf_right": ((0, 0, 0), (0, 0, -14 * late), (1, 1, 1)),
        "foot_left": foot_step(t),
        "foot_right": foot_step(t + 0.5),
    }


def interact_pose(t):
    """Crouches, stretches up to the lantern with raised leaves, and settles. It touches the
    lantern in the middle of the clip."""
    crouch = smooth(t / 0.2) - smooth((t - 0.22) / 0.16)
    reach = smooth((t - 0.25) / 0.2) - smooth((t - 0.6) / 0.3)
    return {
        "hips": ((0, 0, 0.12 * reach), (6 * crouch - 3 * reach, 0, 0),
                 squash(0.22 * crouch - 0.16 * reach)),
        "chest": ((0, 0, 0), (4 * crouch + 5 * reach, 0, 0), (1, 1, 1)),
        "sprout": ((0, 0, 0), (14 * crouch + 4 * reach, 0, 0), (1, 1, 1)),
        "leaf_left": ((0, 0, 0), (0, 0, 22 * crouch - 28 * reach), (1, 1, 1)),
        "leaf_right": ((0, 0, 0), (0, 0, -22 * crouch + 28 * reach), (1, 1, 1)),
        "foot_left": ((0, 0, 0), (-12 * reach, 0, 0), (1, 1, 1)),
        "foot_right": ((0, 0, 0), (-12 * reach, 0, 0), (1, 1, 1)),
    }


# Length in frames at 24 per second. The first and last frame of a loop are the same pose.
CREATURE_CLIPS = {"idle": (60, idle_pose), "walk": (16, walk_pose), "interact": (30, interact_pose)}


def leaf_image(name, dark, light, size=512):
    """One broad pointed leaf, root at the bottom. Alpha is the outline."""
    v, u = np.mgrid[0:size, 0:size] / (size - 1)
    side = np.abs(u - 0.5) * 2
    # Widest at a third of its length, with a slightly wavy edge.
    outline = 1.32 * np.sqrt(v) * (1 - v) ** 0.75 * (1 + 0.04 * np.sin(v * 38)) + 0.02 * (v < 0.1)
    alpha = np.clip((outline * 0.95 - side) * size / 8 + 0.5, 0, 1)
    veins = np.clip(1 - np.abs(((v - side * 0.35) * 7) % 1 - 0.5) * 9, 0, 1) * 0.35
    veins = np.maximum(veins, np.clip(1 - side * 22, 0, 1) * 0.8)
    mix = np.clip(0.25 + 0.5 * v + 0.2 * side + veins, 0, 1)[..., None]
    pixels = np.ones((size, size, 4), dtype=np.float32)
    # The colour continues outside the outline, so blurred edges don't pick up a black rim.
    pixels[..., :3] = np.array(dark) * (1 - mix) + np.array(light) * mix
    pixels[..., 3] = alpha
    image = bpy.data.images.new(name, size, size, alpha=True)
    image.alpha_mode = "STRAIGHT"
    image.pixels.foreach_set(pixels.ravel())
    image.pack()
    return image


class Plant:
    """Collects curved strips. Vertex colour red is sway, green goes from dark (0) to bright (1)."""

    def __init__(self, height):
        self.height = height
        self.bm = bmesh.new()
        self.uv = self.bm.loops.layers.uv.new("UVMap")
        self.paint = self.bm.verts.layers.float_color.new("Color")

    def vertex(self, co, shade):
        vertex = self.bm.verts.new(co)
        # Nothing moves at the ground, and the top moves most.
        vertex[self.paint] = (max(0.0, min(1.0, co.z / self.height)) ** 1.5, shade, 0.0, 1.0)
        return vertex

    def strip(self, base, along, up, length, width, curl, rows=3, profile=None, shade=(0.3, 1.0)):
        """A leaf or petal that starts at base and curves away from up. Folded along the middle."""
        along, up = along.normalized(), up.normalized()
        side = along.cross(up).normalized()
        up = side.cross(along)
        curl = curl or 0.001
        previous = None
        for row in range(rows + 1):
            t = row / rows
            half = width / 2 * (max(profile(t), 0.03) if profile else 1)
            center = (base + along * (length * math.sin(curl * t) / curl)
                      - up * (length * (1 - math.cos(curl * t)) / curl))
            value = shade[0] + (shade[1] - shade[0]) * t
            current = [
                self.vertex(center - side * half + up * half * 0.25, value),
                self.vertex(center, value),
                self.vertex(center + side * half + up * half * 0.25, value),
            ]
            if previous:
                for i in (0, 1):
                    face = self.bm.faces.new((previous[i], previous[i + 1], current[i + 1], current[i]))
                    for loop, uv in zip(face.loops, [(i / 2, t - 1 / rows), (i / 2 + 0.5, t - 1 / rows),
                                                     (i / 2 + 0.5, t), (i / 2, t)]):
                        loop[self.uv].uv = uv
            previous = current

    def stem(self, start, end, radius):
        """A thin three-sided tube."""
        middle = (start + end) / 2 + Vector((end.x - start.x, end.y - start.y, 0)) * -0.2
        rings = []
        for t, point in ((0, start), (0.5, middle), (1, end)):
            rings.append([
                self.vertex(point + Vector((math.cos(a), math.sin(a), 0)) * radius * (1 - 0.4 * t), 0.2 + 0.6 * t)
                for a in (0, math.tau / 3, 2 * math.tau / 3)
            ])
        for low, high in zip(rings, rings[1:]):
            for i in range(3):
                j = (i + 1) % 3
                self.bm.faces.new((low[i], low[j], high[j], high[i]))

    def finish(self, name, mat, parent=None):
        return mesh_object(name, self.bm, mat, parent)


def petal_shape(t):
    """Narrow at the root, widest past the middle, with a round tip."""
    return min(1.0, 0.25 + 1.3 * t) * math.sqrt(max(0.0, 1 - max(0.0, (t - 0.55) / 0.45) ** 2))


def flower(height, blooms, petals, petal_length, petal_width, color, center_color, curl, leaves, seed):
    """Blooms on thin stems. The heads lean outwards and face up and towards the camera."""
    rng = random.Random(seed)
    green, bloom, center = Plant(height), Plant(height), Plant(height)
    for index in range(blooms):
        angle = index * 2.4 + rng.uniform(-0.3, 0.3)
        spread = 0 if blooms == 1 else height * 0.32 * math.sqrt(index / blooms)
        top = Vector((math.cos(angle) * spread, math.sin(angle) * spread, height * rng.uniform(0.78, 1.0)))
        green.stem(Vector((top.x * 0.2, top.y * 0.2, 0)), top, 0.022)
        facing = Vector((top.x * 0.7, top.y * 0.7 - 0.75, 0.75)).normalized()
        across = facing.orthogonal().normalized()
        for p in range(petals):
            around = p * math.tau / petals
            out = Matrix.Rotation(around, 3, facing) @ across
            size = rng.uniform(0.88, 1.1)
            bloom.strip(top, out + facing * 0.45, facing, petal_length * size, petal_width * size, curl, 6,
                        petal_shape, (0.35, 1.0))
        for p in range(3):
            out = Matrix.Rotation(p * math.tau / 3, 3, facing) @ across
            center.strip(top + facing * 0.02, out + facing * 1.4, facing, petal_length * 0.25,
                         petal_length * 0.16, 0.3, 1, None, (0.8, 1.0))
    for index in range(leaves):
        angle = index * 2.4 + 1
        out = Vector((math.cos(angle), math.sin(angle), 1.5))
        green.strip(Vector((0, 0, 0)), out, Vector((-out.x, -out.y, 0.8)) * -1, height * 0.62, 0.16, -0.9, 4,
                    petal_shape, (0.1, 0.9))
    stem = green.finish("stem", material("foliage.stem", color=(0.05, 0.17, 0.05)))
    bloom.finish("petals", material("foliage.petal", color=color), stem)
    center.finish("center", material("foliage.center", color=center_color), stem)


def leaf_card_a():
    """A climbing vine, about 2.4 units tall. It faces the camera."""
    rng = random.Random(3)
    leaves = Plant(2.4)
    for index in range(15):
        z = 0.1 + index * 0.155
        turn = (1 if index % 2 else -1) * rng.uniform(0.5, 1.5)
        along = Vector((math.sin(turn), -0.25, -math.cos(turn) * 0.55 + 0.1))
        base = Vector((math.sin(index * 0.9) * 0.18, rng.uniform(-0.15, 0.1), z))
        leaves.strip(base, along, Vector((0, -1, 0.45)), rng.uniform(0.8, 1.2), rng.uniform(0.7, 1.0), 0.8, 4, None, (0.0, 1.0))
    image = leaf_image("vine_leaf", (0.10, 0.30, 0.18), (0.42, 0.70, 0.36))
    leaves.finish("leaves", material("foliage.leaf", image=image, cutout=True))


def leaf_card_b():
    """A low plant with very broad leaves, for the dark frame in front."""
    rng = random.Random(8)
    leaves = Plant(1.8)
    for index in range(9):
        angle = index * 2.4
        rise = rng.uniform(0.9, 2.2)
        along = Vector((math.cos(angle), math.sin(angle), rise))
        leaves.strip(Vector((0, 0, 0.05)), along, Vector((-along.x, -along.y, 1)), rng.uniform(1.5, 2.1),
                     rng.uniform(0.75, 1.0), 1.1, 5)
    image = leaf_image("frame_leaf", (0.03, 0.14, 0.13), (0.10, 0.30, 0.20))
    leaves.finish("leaves", material("foliage.leaf", image=image, cutout=True))


def layout_plants():
    """Prefab, position, rotation in degrees and scale of flowers and leaves."""
    rng = random.Random(11)
    found = []

    def grow(name, x, y, scale=1.0):
        turn = (0, 0, rng.uniform(-40, 40))
        found.append((name, (x, y, ground_height(x, y) - 0.03), turn, scale * rng.uniform(0.85, 1.15)))

    for x, y in [(4.9, -1.6), (5.6, -0.5), (4.5, 1.6), (-5.2, 3.4), (-5.9, 2.4), (-6.4, -0.6)]:
        grow("flower_a", x, y)
    for x, y in [(-4.6, -3.0), (-3.7, -3.8), (-5.2, -2.1), (3.3, -4.2), (-5.7, -3.4)]:
        grow("flower_b", x, y)
    while sum(p[0] == "flower_c" for p in found) < 22:
        x, y = rng.uniform(-7.5, 7.5), rng.uniform(-5, 8)
        rocks = [(-2.2, 0.5, 2.9), (0.6, 4.6, 2.5), (5.6, 4.0, 2.2), (2.6, 0.2, 1.3), (0.0, -3.0, 3.4)]
        if all(math.hypot(x - rx, y - ry) > r for rx, ry, r in rocks):
            grow("flower_c", x, y)

    # A wall of vines behind everything, thicker than one layer.
    for column in range(20):
        for row in range(5):
            x = -15 + column * 1.6 + rng.uniform(-0.6, 0.6)
            y = 11.5 + rng.uniform(-0.9, 1.6) + 0.02 * x * x
            found.append(("leaf_card_a", (x, y, row * 1.45 - 0.4 + rng.uniform(-0.4, 0.4)),
                          (rng.uniform(-12, 18), rng.uniform(-25, 25), rng.uniform(-30, 30)), rng.uniform(1.1, 1.6)))
    # Dark leaves close to the camera, around the edges of the view.
    for x, y, z, tilt, scale in [(-2.9, -6.4, 0.7, 0, 1.0), (2.8, -6.6, 0.6, 0, 1.0), (4.0, -5.4, 0.5, 0, 1.1),
                                 (-4.0, -5.6, 0.6, 0, 1.0), (3.1, -5.6, 5.9, 180, 1.0), (-3.4, -5.2, 6.1, 180, 1.0)]:
        found.append(("leaf_card_b", (x, y, z), (tilt, 0, rng.uniform(0, 360)), scale))
    return found


def layout():
    rng = random.Random(4)
    placed = [
        ("rock_a", -2.2, 0.5, 20, 1.0),
        ("rock_b", 0.6, 4.6, 75, 1.0),
        ("rock_c", 5.6, 4.0, -30, 1.0),
        ("rock_a", -8.5, 6.5, 140, 1.2),
        ("rock_b", 9.5, 8.0, 200, 1.3),
        ("lantern", 2.6, 0.2, 0, 1.0),
    ]
    placed += [
        ("rock_c", rng.uniform(-9, 9), rng.uniform(-4, 9), rng.uniform(0, 360), rng.uniform(0.12, 0.3))
        for _ in range(8)
    ]
    for name, x, y, angle, scale in placed:
        # Blender adds .001 and so on to repeated names. The engine ignores that suffix.
        empty = bpy.data.objects.new(name, None)
        bpy.context.collection.objects.link(empty)
        empty.location = (x, y, ground_height(x, y) - 0.05)
        empty.rotation_euler = (0, 0, math.radians(angle))
        empty.scale = (scale, scale, scale)
    for name, position, rotation, scale in layout_plants():
        empty = bpy.data.objects.new(name, None)
        bpy.context.collection.objects.link(empty)
        empty.location = position
        empty.rotation_euler = [math.radians(angle) for angle in rotation]
        empty.scale = (scale, scale, scale)
    # A flat slab that leans on the lit rock, so the creature can walk up.
    slab = bpy.data.objects.new("rock_c", None)
    bpy.context.collection.objects.link(slab)
    slab.location = (-2.0, -2.0, 0.42)
    slab.rotation_euler = (math.radians(34), 0, 0)
    slab.scale = (0.5, 0.95, 0.16)
    # The engine drops the creature onto whatever is below it, here the lit rock.
    creature = bpy.data.objects.new("creature", None)
    bpy.context.collection.objects.link(creature)
    creature.location = (-2.1, -0.35, 4.0)
    creature.rotation_euler = (0, 0, math.radians(205))
    # The ground is a prefab like any other.
    bpy.context.collection.objects.link(bpy.data.objects.new("terrain", None))


def leaf_mask(path, size=512):
    """What the canopy lets through: white is a gap, black is a leaf. Dense at the rim, with a
    few leaves crossing the middle."""
    rng = np.random.default_rng(12)
    y, x = np.mgrid[0:size, 0:size] / size * 2 - 1
    light = np.ones((size, size))
    for i in range(46):
        rim = i >= 9
        radius = rng.uniform(0.72, 1.15) if rim else rng.uniform(0.1, 0.65)
        around, turn = rng.uniform(0, math.tau, 2)
        length = rng.uniform(0.2, 0.34) if rim else rng.uniform(0.13, 0.22)
        dx, dy = x - radius * math.cos(around), y - radius * math.sin(around)
        along = (dx * math.cos(turn) + dy * math.sin(turn)) / length
        across = (-dx * math.sin(turn) + dy * math.cos(turn)) / length
        # A leaf outline: widest near the stem, pointed at the tip.
        t = np.clip((along + 1) / 2, 0, 1)
        half_width = 0.9 * np.sqrt(t) * (1 - t)
        # Soft edges, because the leaves are far above the ground.
        cover = np.clip((half_width - np.abs(across)) / 0.14 + 0.4, 0, 1) * (np.abs(along) < 1)
        light *= 1 - cover * (0.95 if rim else 0.8)
    pixels = np.ones((size, size, 4), dtype=np.float32)
    pixels[..., :3] = light[..., None]
    image = bpy.data.images.new("leaf_mask", size, size)
    image.pixels.foreach_set(pixels.ravel())
    image.filepath_raw = path
    image.file_format = "PNG"
    image.save()


MODELS = {
    "terrain": terrain,
    "rock_a": lambda: rock(1, (2.5, 2.1, 1.7)),
    "rock_b": lambda: rock(2, (2.1, 1.7, 1.5)),
    "rock_c": lambda: rock(3, (1.6, 1.8, 1.2)),
    "lantern": lantern,
    "creature": creature,
    # height, blooms, petals, petal length and width, colour, centre colour, curl, leaves, seed
    "flower_a": lambda: flower(2.0, 2, 6, 0.52, 0.27, (0.75, 0.16, 0.10), (0.85, 0.55, 0.12), 1.3, 4, 1),
    "flower_b": lambda: flower(1.35, 6, 5, 0.27, 0.23, (0.30, 0.09, 0.50), (0.85, 0.65, 0.25), 0.7, 4, 2),
    "flower_c": lambda: flower(1.3, 5, 5, 0.15, 0.12, (0.72, 0.78, 0.66), (0.80, 0.60, 0.12), 0.4, 3, 3),
    "leaf_card_a": leaf_card_a,
    "leaf_card_b": leaf_card_b,
    "layout": layout,
}

os.makedirs(OUT, exist_ok=True)
for name, build in MODELS.items():
    path = os.path.normpath(os.path.join(OUT, name + ".glb"))
    if os.path.exists(path):
        print("KEPT", path)
        continue
    bpy.ops.wm.read_factory_settings(use_empty=True)
    build()
    bpy.ops.export_scene.gltf(filepath=path, export_format="GLB", export_yup=True, export_apply=True,
                              export_vertex_color="ACTIVE", export_all_vertex_colors=False,
                              export_animation_mode="NLA_TRACKS")
    print("WROTE", path)

mask_path = os.path.normpath(os.path.join(ASSETS, "textures", "leaf_mask.png"))
if os.path.exists(mask_path):
    print("KEPT", mask_path)
else:
    os.makedirs(os.path.dirname(mask_path), exist_ok=True)
    leaf_mask(mask_path)
    print("WROTE", mask_path)
