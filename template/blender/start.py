"""Makes the placeholder models of the template. Run it from the game's folder:

    blender -b --factory-startup -P blender/start.py

Replace any of them with your own by exporting over the same file name (glTF binary, +Y up).
"""

import os

import bpy

MODELS = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "assets", "models")


def material(name, color):
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    mat.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (*color, 1.0)
    return mat


def export(name):
    path = os.path.join(MODELS, f"{name}.glb")
    bpy.ops.export_scene.gltf(filepath=path, export_format="GLB", export_yup=True, export_apply=True)
    bpy.ops.wm.read_factory_settings(use_empty=True)


bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=1.0)
cube = bpy.context.object
bevel = cube.modifiers.new("bevel", "BEVEL")
bevel.width, bevel.segments = 0.06, 3
bpy.ops.object.shade_smooth()
cube.data.materials.append(material("orange", (0.8, 0.3, 0.08)))
export("cube")

bpy.ops.mesh.primitive_plane_add(size=30.0)
bpy.context.object.data.materials.append(material("ground", (0.3, 0.42, 0.26)))
export("ground")

for name, place in [("ground", (0.0, 0.0, 0.0)), ("cube", (0.0, 0.0, 0.9))]:
    empty = bpy.data.objects.new(name, None)
    empty.location = place
    bpy.context.collection.objects.link(empty)
export("layout")
