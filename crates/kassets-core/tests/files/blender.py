"""Builds the FBX files of the tests that only a real exporter can write.

    blender -b --factory-startup -P crates/kassets-core/tests/files/blender.py

`blender.fbx` comes from the exporter of Blender as it is set by default: centimetres, Y up, and on
the objects at the root the size of 100 and the turn of 90 degrees that make up for it. The scene is
in metres, Z up, the front towards -Y:

- `cabinet`, a box 1 m wide, 2 m deep and 3 m high, its origin at the middle of its foot, 10 m to the
  right and turned by 30 degrees;
- `lid`, under it, the same mesh 3 m higher, ten times flatter and seen in a mirror.

Running it again with the same Blender (5.3) gives the same bytes.
"""

import hashlib
import math
from pathlib import Path

import bpy

HERE = Path(__file__).resolve().parent


def make_repeatable():
    """The exporter writes the date and ids that change at each run."""
    import datetime

    from io_scene_fbx import export_fbx_bin, fbx_utils

    class Clock:
        @staticmethod
        def now():
            return datetime.datetime(2000, 1, 1)

    export_fbx_bin.datetime = type("datetime", (), {"datetime": Clock})
    fbx_utils.hash = lambda key: int.from_bytes(hashlib.sha256(repr(key).encode()).digest()[:7], "big")


make_repeatable()
bpy.ops.wm.read_factory_settings(use_empty=True)

x, y, z = 0.5, 1.0, 3.0
points = [(-x, -y, 0), (x, -y, 0), (x, y, 0), (-x, y, 0), (-x, -y, z), (x, -y, z), (x, y, z), (-x, y, z)]
faces = [(3, 2, 1, 0), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)]
mesh = bpy.data.meshes.new("box")
mesh.from_pydata(points, [], faces)
paint = bpy.data.materials.new("paint")
shader = paint.node_tree.nodes["Principled BSDF"]
shader.inputs["Base Color"].default_value = (0.2, 0.4, 0.6, 1)
shader.inputs["Roughness"].default_value = 0.3
shader.inputs["Metallic"].default_value = 0.25
mesh.materials.append(paint)

things = {}
for name in ("cabinet", "lid"):
    things[name] = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(things[name])
things["cabinet"].location.x = 10
things["cabinet"].rotation_euler.z = math.radians(30)
things["lid"].parent = things["cabinet"]
things["lid"].location.z = 3
things["lid"].scale = (-1, 1, 0.1)

bpy.ops.export_scene.fbx(filepath=str(HERE / "blender.fbx"))
