"""Building blocks for the placeholder models. Blender is Z up. The front, where the camera is, is -Y."""
import math

import bmesh
import bpy
from mathutils import Matrix, Vector

TAU = math.tau


def linear(value):
    """Colours are written as on a web page, but Blender calculates with linear light."""
    return value / 12.92 if value <= 0.04045 else ((value + 0.055) / 1.055) ** 2.4


def material(name, color):
    """One material per name. Its first part, up to a dot, tells the engine how to shade it."""
    found = bpy.data.materials.get(name)
    if found:
        return found
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    shader = next(n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    rgb = [linear(int(color[i:i + 2], 16) / 255) for i in (1, 3, 5)]
    shader.inputs["Base Color"].default_value = (*rgb, 1)
    return mat


class Model:
    """Collects simple shapes and turns them into one object."""

    def __init__(self):
        self.points, self.faces, self.face_mats, self.paint = [], [], [], []
        self.mats = []
        self.weights = []
        self.place = Matrix()
        self.bones = None

    def mat(self, name, color):
        mat = material(name, color)
        if mat not in self.mats:
            self.mats.append(mat)
        return self.mats.index(mat)

    def add(self, points, faces, mat, paint=(1, 1, 1), smooth_paint=None):
        """`mat` is one number for all faces or a list. `self.bones` maps a point to {bone: share}."""
        first = len(self.points)
        for i, point in enumerate(points):
            point = self.place @ Vector(point)
            self.points.append(point)
            self.paint.append(smooth_paint[i] if smooth_paint else paint)
            self.weights.append(self.bones(point) if self.bones else None)
        for i, face in enumerate(faces):
            self.faces.append([first + j for j in face])
            self.face_mats.append(mat[i] if isinstance(mat, list) else mat)

    def add_bmesh(self, bm, mat, at=(0, 0, 0), turn=(0, 0, 0)):
        move = Matrix.Translation(at) @ (Matrix.Rotation(math.radians(turn[2]), 4, "Z")
                                         @ Matrix.Rotation(math.radians(turn[1]), 4, "Y")
                                         @ Matrix.Rotation(math.radians(turn[0]), 4, "X"))
        bm.verts.index_update()
        self.add([move @ v.co for v in bm.verts], [[v.index for v in f.verts] for f in bm.faces], mat)
        bm.free()

    def box(self, at, size, mat, bevel=0.02, turn=(0, 0, 0), segments=2):
        """`at` is the middle of its underside."""
        bm = bmesh.new()
        bmesh.ops.create_cube(bm, size=1)
        for v in bm.verts:
            v.co = Vector((v.co.x * size[0], v.co.y * size[1], (v.co.z + 0.5) * size[2]))
        if bevel:
            bmesh.ops.bevel(bm, geom=bm.edges[:], offset=min(bevel, min(size) * 0.45), segments=segments,
                            profile=0.5, affect="EDGES")
        self.add_bmesh(bm, mat, at, turn)

    def rounded(self, at, size, radius, mat, bevel=0.02, turn=(0, 0, 0)):
        """A slab with round corners seen from above, or from another side with `turn`."""
        bm = bmesh.new()
        outline = rounded_rectangle(size[0] / 2, size[1] / 2, radius)
        top = bm.faces.new([bm.verts.new((x, y, size[2])) for x, y in outline])
        base = bm.faces.new([bm.verts.new((x, y, 0)) for x, y in reversed(outline)])
        n = len(outline)
        for i in range(n):
            j = (i + 1) % n
            bm.faces.new((base.verts[n - 1 - i], base.verts[n - 1 - j], top.verts[j], top.verts[i]))
        if bevel:
            bmesh.ops.bevel(bm, geom=list(top.edges), offset=bevel, segments=2, profile=0.5, affect="EDGES")
        self.add_bmesh(bm, mat, at, turn)

    def lathe(self, profile, mat, segments=20, at=(0, 0, 0), squash=(1, 1), closed=True):
        """Turns a list of (radius, height) around the Z axis. Goes from the bottom outside up. `closed`
        fills the first and last circle."""
        points, faces = [], []
        for radius, z in profile:
            for i in range(segments):
                a = TAU * i / segments
                points.append((at[0] + radius * math.cos(a) * squash[0],
                               at[1] + radius * math.sin(a) * squash[1], at[2] + z))
        for ring in range(len(profile) - 1):
            for i in range(segments):
                j = (i + 1) % segments
                a = ring * segments
                faces.append((a + i, a + j, a + segments + j, a + segments + i))
        if closed:
            faces.append(tuple(reversed(range(segments))))
            faces.append(tuple(range(len(points) - segments, len(points))))
        self.add(points, faces, mat)

    def ball(self, at, size, mat, segments=16, rings=10, turn=(0, 0, 0)):
        bm = bmesh.new()
        bmesh.ops.create_uvsphere(bm, u_segments=segments, v_segments=rings, radius=1)
        for v in bm.verts:
            v.co = Vector((v.co.x * size[0], v.co.y * size[1], v.co.z * size[2]))
        self.add_bmesh(bm, mat, at, turn)

    def text(self, words, at, height, mat, turn=0, depth=0.004):
        """Raised letters that face -Y, or another way with `turn`. `at` is the middle of their back."""
        curve = bpy.data.curves.new("text", "FONT")
        curve.body, curve.size, curve.extrude = words, height / 0.7, depth / 2
        # A little bolder than the font is.
        curve.offset = height * 0.02
        curve.align_x, curve.align_y, curve.resolution_u = "CENTER", "CENTER", 3
        obj = bpy.data.objects.new("text", curve)
        bpy.context.collection.objects.link(obj)
        mesh = obj.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()
        move = (Matrix.Translation(at) @ Matrix.Rotation(math.radians(turn), 4, "Z")
                @ Matrix.Translation((0, -depth / 2, 0)) @ Matrix.Rotation(math.radians(90), 4, "X"))
        self.add([move @ v.co for v in mesh.vertices], [list(f.vertices) for f in mesh.polygons], mat)
        bpy.data.objects.remove(obj)

    def tube(self, path, radii, mat, segments=8, paint=None):
        """A pipe along a list of points, closed at both ends."""
        path = [Vector(p) for p in path]
        if not isinstance(radii, (list, tuple)):
            radii = [radii] * len(path)
        points, faces, colors = [], [], []
        side = None
        for i, p in enumerate(path):
            along = (path[min(i + 1, len(path) - 1)] - path[max(i - 1, 0)]).normalized()
            if side is None:
                side = along.orthogonal().normalized()
            side = (side - along * side.dot(along)).normalized()
            up = along.cross(side)
            for k in range(segments):
                a = TAU * k / segments
                points.append(p + (side * math.cos(a) + up * math.sin(a)) * radii[i])
                colors.append(paint(i / (len(path) - 1)) if paint else (1, 1, 1))
        for i in range(len(path) - 1):
            for k in range(segments):
                j = (k + 1) % segments
                a = i * segments
                faces.append((a + k, a + j, a + segments + j, a + segments + k))
        faces.append(tuple(reversed(range(segments))))
        faces.append(tuple(range(len(points) - segments, len(points))))
        self.add(points, faces, mat, smooth_paint=colors)

    def sweep(self, frames, section, mat, closed=False):
        """Pulls a closed outline along a path. Each frame is (point, sideways, up)."""
        n = len(section)
        points = [p + side * a + up * b for p, side, up in frames for a, b in section]
        faces = []
        count = len(frames)
        for i in range(count if closed else count - 1):
            a, b = i * n, (i + 1) % count * n
            for k in range(n):
                j = (k + 1) % n
                faces.append((a + k, a + j, b + j, b + k))
        if not closed:
            faces.append(tuple(reversed(range(n))))
            faces.append(tuple(range(len(points) - n, len(points))))
        # Which way is out depends on the direction of the path. Blender finds it.
        bm = bmesh.new()
        verts = [bm.verts.new(p) for p in points]
        for face in faces:
            bm.faces.new([verts[i] for i in face])
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        self.add_bmesh(bm, mat)

    def leaf(self, root, turn, rise, length, width, bend, mat, fold=0.25, steps=6, stiff=0.0, widest=0.45):
        """A leaf that starts at `root`. `turn` is its compass direction and `rise` its angle at the
        root, `bend` how much it curves down until the tip, all in radians."""
        out = Vector((math.cos(turn), math.sin(turn), 0))
        side = Vector((-math.sin(turn), math.cos(turn), 0))
        p, points, colors, faces = Vector(root), [], [], []
        power = math.log(0.5) / math.log(widest)
        for i in range(steps + 1):
            t = i / steps
            angle = rise - bend * t
            along = out * math.cos(angle) + Vector((0, 0, math.sin(angle)))
            up = along.cross(side) * -1
            half = width / 2 * math.sin(math.pi * min(t ** power, 1)) ** 0.75 if 0 < t < 1 else width * 0.02
            sway = (1 - stiff) * min(1, 0.25 + t * 0.75)
            for s in (-1, 0, 1):
                points.append(p + side * half * s + up * half * fold * abs(s))
                colors.append((sway, 0.45 + 0.55 * min(1, t * 1.6 + abs(s) * 0.2), 0))
            if i:
                a = (i - 1) * 3
                faces += [(a, a + 1, a + 4, a + 3), (a + 1, a + 2, a + 5, a + 4)]
            p = p + along * (length / steps)
        self.add(points, faces, mat, smooth_paint=colors)
        return p

    def build(self, name, sharp=35, rig=None):
        mesh = bpy.data.meshes.new(name)
        mesh.from_pydata(self.points, [], self.faces)
        for mat in self.mats:
            mesh.materials.append(mat)
        mesh.polygons.foreach_set("material_index", self.face_mats)
        mesh.polygons.foreach_set("use_smooth", [True] * len(mesh.polygons))
        mesh.set_sharp_from_angle(angle=math.radians(sharp))
        colors = mesh.color_attributes.new("paint", "FLOAT_COLOR", "POINT")
        colors.data.foreach_set("color", [c for paint in self.paint for c in (*paint, 1)])
        mesh.color_attributes.active_color_index = 0
        mesh.color_attributes.render_color_index = 0
        mesh.validate()
        obj = bpy.data.objects.new(name, mesh)
        bpy.context.collection.objects.link(obj)
        if rig:
            for i, shares in enumerate(self.weights):
                for bone, share in shares.items():
                    group = obj.vertex_groups.get(bone) or obj.vertex_groups.new(name=bone)
                    group.add([i], share, "REPLACE")
            obj.modifiers.new("skeleton", "ARMATURE").object = rig
            obj.parent = rig
        return obj


def rounded_rectangle(half_x, half_y, radius, steps=6):
    """Corner points, counterclockwise."""
    points = []
    for quarter, (sx, sy) in enumerate(((1, 1), (-1, 1), (-1, -1), (1, -1))):
        for i in range(steps + 1):
            a = math.pi / 2 * (quarter + i / steps)
            points.append((sx * (half_x - radius) + radius * math.cos(a),
                           sy * (half_y - radius) + radius * math.sin(a)))
    return points


def resample(points, step):
    """Points at even distances along a line, with the first and last one kept."""
    points = [Vector(p) for p in points]
    lengths = [0]
    for a, b in zip(points, points[1:]):
        lengths.append(lengths[-1] + (b - a).length)
    count = max(1, round(lengths[-1] / step))
    result, i = [], 0
    for k in range(count + 1):
        at = lengths[-1] * k / count
        while i < len(points) - 2 and lengths[i + 1] < at:
            i += 1
        gap = lengths[i + 1] - lengths[i]
        result.append(points[i].lerp(points[i + 1], (at - lengths[i]) / gap if gap else 0))
    return result
