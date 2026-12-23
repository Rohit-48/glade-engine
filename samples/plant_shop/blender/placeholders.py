"""Builds the placeholder models of the plant shop, so that code never waits for finished art.

    blender -b --factory-startup -P blender/placeholders.py
    ... -P blender/placeholders.py -- layout keeper     builds only these

Existing files are never overwritten: delete a file first to build it again. Replace any of them with
your own model by exporting it over the same file name. 1 unit is 1 metre, Blender is Z up, and the
front of everything faces -Y. docs/MODELS.md lists sizes, bones and clips.
"""
import math
import os
import sys

import bpy
import numpy as np

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from city import CITY  # noqa: E402
from furniture import FURNITURE  # noqa: E402
from hands import hand, pour  # noqa: E402
from layout import layout  # noqa: E402
from people import customer_a, customer_b, customer_c, keeper  # noqa: E402
from roof import ROOF  # noqa: E402
from plants import PLANTS, plant  # noqa: E402
from ship import door, door_panel, room, ship, ship_window  # noqa: E402

ASSETS = os.path.join(HERE, "..", "assets")
MODELS = {"ship": ship, "ship_window": ship_window, "room": room, "door": door, "door_panel": door_panel, "keeper": keeper, "customer_a": customer_a, "customer_b": customer_b, "customer_c": customer_c, "hand_left": lambda: hand("hand_left", -1), "hand_right": lambda: hand("hand_right", 1), "pour": pour, **FURNITURE, **ROOF, **CITY, "layout": layout}
MODELS.update({f"{kind}_{stage + 1}": lambda kind=kind, stage=stage: plant(kind, stage) for kind in PLANTS for stage in range(4)})


def leaf_mask(path, size=4096):
    """The shadow of a tree next to the ship: white lets the sun through, black is a leaf."""
    rng = np.random.default_rng(5)
    light = np.ones((size, size), dtype=np.float32)

    def leaf(cx, cy, length, width, turn):
        reach = int(length * size) + 2
        x0, y0 = int(cx * size), int(cy * size)
        ys, xs = slice(max(0, y0 - reach), min(size, y0 + reach)), slice(max(0, x0 - reach), min(size, x0 + reach))
        if ys.start >= ys.stop or xs.start >= xs.stop:
            return
        y, x = np.mgrid[ys, xs] / size
        along = ((x - cx) * math.cos(turn) + (y - cy) * math.sin(turn)) / length
        across = (-(x - cx) * math.sin(turn) + (y - cy) * math.cos(turn)) / length
        t = np.clip(along, 0, 1)
        half = width * np.sin(np.pi * t ** 0.7) ** 0.8
        cover = np.clip((half - np.abs(across)) * length * size / 1.5 + 0.5, 0, 1) * ((along > 0) & (along < 1))
        light[ys, xs] = np.minimum(light[ys, xs], 1 - cover)

    # Twigs that come in from the rim, with leaves on both sides.
    for x, y, turn, length in BRANCHES:
        bend = rng.uniform(-0.5, 0.5)
        steps = int(length / 0.004)
        for i in range(steps):
            angle = turn + bend * i / steps
            x, y = x + 0.004 * math.cos(angle), y + 0.004 * math.sin(angle)
            leaf(x - 0.004 * math.cos(angle), y - 0.004 * math.sin(angle), 0.01, 0.07, angle)
            if i % 2:
                side = 1 if i % 4 == 1 else -1
                leaf(x, y, rng.uniform(0.009, 0.016), rng.uniform(0.2, 0.28), angle + side * rng.uniform(0.6, 1.1))
    pixels = np.ones((size, size, 4), dtype=np.float32)
    pixels[..., :3] = light[..., None]
    image = bpy.data.images.new("leaf_mask", size, size)
    image.pixels.foreach_set(pixels.ravel())
    image.filepath_raw, image.file_format = path, "PNG"
    image.save()


# Start, direction and length of each twig, as a share of the mask. The shop's window is in the middle.
BRANCHES = [(0.36, 0.66, -0.7, 0.2), (0.40, 0.72, -1.0, 0.2), (0.30, 0.58, -0.35, 0.16), (0.68, 0.62, -2.6, 0.2), (0.70, 0.55, -2.9, 0.18),
            (0.66, 0.70, -2.2, 0.2), (0.44, 0.30, 1.3, 0.14), (0.60, 0.30, 1.9, 0.14), (0.20, 0.80, -0.8, 0.2), (0.82, 0.76, -2.3, 0.2),
            (0.24, 0.36, 0.5, 0.18), (0.80, 0.36, 2.6, 0.18), (0.52, 0.84, -1.5, 0.18), (0.33, 0.45, 0.3, 0.1)]

chosen = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else [*MODELS, "leaf_mask"]
for name in chosen:
    folder, ending = ("textures", ".png") if name == "leaf_mask" else ("models", ".glb")
    path = os.path.normpath(os.path.join(ASSETS, folder, name + ending))
    os.makedirs(os.path.dirname(path), exist_ok=True)
    if os.path.exists(path):
        print("KEPT", path)
        continue
    bpy.ops.wm.read_factory_settings(use_empty=True)
    if name == "leaf_mask":
        leaf_mask(path)
    else:
        MODELS[name]()
        triangles = sum(len(p.vertices) - 2 for o in bpy.data.objects if o.type == "MESH" for p in o.data.polygons)
        bpy.ops.export_scene.gltf(filepath=path, export_format="GLB", export_yup=True, export_apply=True,
                                  export_vertex_color="ACTIVE", export_all_vertex_colors=False,
                                  export_animation_mode="NLA_TRACKS")
        print("TRIANGLES", name, triangles)
    print("WROTE", path)
