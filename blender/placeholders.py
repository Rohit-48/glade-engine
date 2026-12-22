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
from mathutils import Vector, noise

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


def material(name, color=None, image=None):
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    shader = next(n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    if image:
        texture = mat.node_tree.nodes.new("ShaderNodeTexImage")
        texture.image = image
        mat.node_tree.links.new(texture.outputs["Color"], shader.inputs["Base Color"])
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


def lantern():
    """A seed pod shape. Solid for now: glass, liquid and marks come in milestone 7."""
    pod = [(0.35, 0.25), (0.85, 0.5), (1.1, 1.0), (1.05, 1.6), (0.75, 2.2), (0.4, 2.6), (0.3, 2.7)]
    glass = mesh_object("glass", lathe(pod), material("glass", color=(0.45, 0.72, 0.68)))
    # A child with its own transform, so the loader's hierarchy code gets used.
    wood = material("wood", color=(0.10, 0.06, 0.035))
    ring = mesh_object("base", lathe([(1.0, 0), (1.0, 0.6), (0.6, 1.0)]), wood, glass)
    ring.scale = (0.62, 0.62, 0.32)
    cap = mesh_object("cap", lathe([(1.0, 0), (1.15, 0.4), (0.3, 1.0)]), wood, glass)
    cap.location = (0, 0, 2.62)
    cap.scale = (0.38, 0.38, 0.4)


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
                              export_vertex_color="ACTIVE", export_all_vertex_colors=False)
    print("WROTE", path)

mask_path = os.path.normpath(os.path.join(ASSETS, "textures", "leaf_mask.png"))
if os.path.exists(mask_path):
    print("KEPT", mask_path)
else:
    os.makedirs(os.path.dirname(mask_path), exist_ok=True)
    leaf_mask(mask_path)
    print("WROTE", mask_path)
