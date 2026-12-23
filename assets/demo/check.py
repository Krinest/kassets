"""Proves what the demo chair promises. Stops with an error at the first promise that is not kept.

    blender -b --factory-startup --python-exit-code 1 -P assets/demo/check.py -- <empty folder>

The folder receives the second build, compared with the files beside this script.
"""

import re
import runpy
import sys
from pathlib import Path

import bpy
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

HERE = Path(__file__).resolve().parent
AGAIN = Path(sys.argv[sys.argv.index("--") + 1]).resolve()

PARTS = {"frame", "gas_lift", "seat", "back", "armrest_left", "armrest_right"} | {f"caster_{n}" for n in range(1, 6)}
MATERIALS = {"fabric", "plastic", "painted_metal", "brushed_metal", "rubber"}


def files(folder):
    kinds = {".fbx", ".glb", ".png"}
    return {str(p.relative_to(folder)): p.read_bytes() for p in sorted(folder.rglob("*")) if p.suffix in kinds}


def load(path):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    if path.suffix == ".glb":
        bpy.ops.import_scene.gltf(filepath=str(path))
    else:
        bpy.ops.import_scene.fbx(filepath=str(path))
    bpy.context.view_layer.update()
    parts = {}
    for thing in bpy.data.objects:
        if thing.type != "MESH":
            continue
        mesh, matrix = thing.data, thing.matrix_world
        mesh.calc_loop_triangles()
        points = np.array([matrix @ v.co for v in mesh.vertices])
        turn = matrix.to_3x3().inverted().transposed()
        uvs = np.zeros(len(mesh.loops) * 2)
        mesh.uv_layers.active.data.foreach_get("uv", uvs)
        materials = {}
        for slot in mesh.materials:
            images = {n.image for n in slot.node_tree.nodes if n.type == "TEX_IMAGE" and n.image}
            assert all(i.size[0] > 0 for i in images), f"{path.name}: a texture of {slot.name} is not found"
            materials[slot.name] = len(images)
        parts[thing.name] = {
            "points": points,
            "triangles": np.array([t.vertices for t in mesh.loop_triangles]),
            "loops": np.array([t.loops for t in mesh.loop_triangles]),
            "normals": np.array([(turn @ n.vector).normalized() for n in mesh.corner_normals]),
            "uvs": uvs.reshape(-1, 2),
            "materials": materials,
            "pivot": np.array(matrix.translation),
            "parent": thing.parent.name if thing.parent else None,
        }
    return parts


def box(parts):
    points = np.vstack([p["points"] for p in parts.values()])
    return points.min(axis=0), points.max(axis=0)


def triangles(parts):
    return sum(len(p["triangles"]) for p in parts.values())


def running_the_script_again_gives_the_same_files():
    assert not files(AGAIN), "the folder of the second build is not empty"
    before = sys.argv
    sys.argv = [*before[: before.index("--")], "--", str(AGAIN)]
    runpy.run_path(str(HERE / "build.py"), run_name="__main__")
    sys.argv = before
    here, again = files(HERE), files(AGAIN)
    assert here.keys() == again.keys(), here.keys() ^ again.keys()
    different = [name for name in here if here[name] != again[name]]
    assert not different, f"not the same bytes: {different}"
    return f"{len(here)} files, the same bytes"


def the_two_formats_have_the_same_size_triangles_and_parts():
    said = []
    for name in ("chair", "chair_simple"):
        fbx, glb = load(HERE / f"{name}.fbx"), load(HERE / f"{name}.glb")
        assert fbx.keys() == glb.keys(), fbx.keys() ^ glb.keys()
        for part in glb:
            a, b = fbx[part], glb[part]
            assert len(a["triangles"]) == len(b["triangles"]), f"{part}: triangles"
            assert a["materials"].keys() == b["materials"].keys(), f"{part}: materials"
            for material in b["materials"]:
                # GLB keeps roughness and metal in one picture, FBX in two.
                pictures = {"rubber": (0, 0), "chair_simple": (4, 3)}.get(material, (3, 3))
                found = a["materials"][material], b["materials"][material]
                assert found == pictures, f"{part}, {material}: {found} pictures"
            assert a["parent"] == b["parent"], f"{part}: parent"
            assert np.allclose(a["pivot"], b["pivot"], atol=1e-5), f"{part}: pivot"
            for corner in (0, 1):
                assert np.allclose(box({0: a})[corner], box({0: b})[corner], atol=1e-5), f"{part}: size or place"
        low, high = box(glb)
        size = " x ".join(f"{v:.3f}" for v in high - low)
        said.append(f"{name}: {len(glb)} parts, {triangles(glb)} triangles, {size} m")
        assert triangles(glb) < 30_000
        assert abs(low[2]) < 0.001, "it does not stand on the floor"
        assert 0.9 < high[2] < 1.2 and 0.6 < high[0] - low[0] < 0.75, "not the size of an office chair"
        if name == "chair":
            assert glb.keys() == PARTS
            assert set().union(*(p["materials"] for p in glb.values())) == MATERIALS
            assert glb["back"]["pivot"][1] > glb["seat"]["pivot"][1], "the front is not towards -Y"
            assert glb["armrest_left"]["pivot"][0] > 0 > glb["armrest_right"]["pivot"][0]
        else:
            assert [list(p["materials"]) for p in glb.values()] == [["chair_simple"]]
    return "; ".join(said)


def the_files_stay_under_5_mb():
    total = sum(p.stat().st_size for p in HERE.rglob("*") if p.is_file() and "__pycache__" not in p.parts)
    assert total < 5_000_000, total
    return f"{total / 1e6:.2f} MB"


def normals_and_texture_coordinates_are_right():
    said = []
    for path in sorted([*HERE.glob("*.fbx"), *HERE.glob("*.glb")]):
        worst, wrong, mirrored, total = 1.0, 0, 0, 0
        for name, part in load(path).items():
            corners = part["points"][part["triangles"]]
            face = np.cross(corners[:, 1] - corners[:, 0], corners[:, 2] - corners[:, 0])
            area = np.linalg.norm(face, axis=1)
            face /= area[:, None]
            smooth = part["normals"][part["loops"]].mean(axis=1)
            facing = np.einsum("ij,ij->i", face, smooth)
            wrong += int((facing <= 0).sum())
            worst = min(worst, facing.min())
            uv = part["uvs"][part["loops"]]
            assert np.isfinite(uv).all()
            e1, e2 = uv[:, 1] - uv[:, 0], uv[:, 2] - uv[:, 0]
            signed = e1[:, 0] * e2[:, 1] - e1[:, 1] * e2[:, 0]
            assert (np.abs(signed) > 0).all(), f"{path.name}, {name}: triangles without texture coordinates"
            mirrored += int((signed < 0).sum())
            total += len(area)
        assert wrong == 0, f"{path.name}: {wrong} normals against their triangle"
        assert mirrored == 0, f"{path.name}: {mirrored} triangles with a reversed texture"
        said.append(f"{path.name} {total} (at least {worst:.2f})")
    return ", ".join(said)


def nothing_is_seen_from_behind():
    """From all around, the first face met is a front face: nothing is inside out, no hole shows."""
    said = []
    for name in ("chair", "chair_simple"):
        parts = load(HERE / f"{name}.glb")
        points, faces, count = [], [], 0
        for part in parts.values():
            points += part["points"].tolist()
            faces += (part["triangles"] + count).tolist()
            count += len(part["points"])
        tree = BVHTree.FromPolygons(points, faces)
        rng = np.random.default_rng(1)
        met = behind = 0
        for _ in range(60_000):
            start = Vector(rng.standard_normal(3)).normalized() * 3 + Vector((0, 0, 0.5))
            target = Vector(rng.uniform((-0.35, -0.35, 0), (0.35, 0.35, 1.08)))
            way = (target - start).normalized()
            _, normal, _, _ = tree.ray_cast(start, way)
            if normal is not None:
                met += 1
                behind += normal.dot(way) > 1e-6
        assert behind <= met * 0.0005, f"{name}: {behind} of {met} rays meet the back of a face"
        said.append(f"{name}: {behind} of {met} rays")
    return ", ".join(said)


def the_islands_of_the_simplified_chair_do_not_overlap():
    (part,) = load(HERE / "chair_simple.glb").values()
    size = 1024
    uv = part["uvs"][part["loops"]] * size
    assert uv.min() >= 0 and uv.max() <= size
    owner = np.zeros((size, size), int)
    for a, b, c in uv:
        x0, y0 = np.floor(np.minimum(np.minimum(a, b), c)).astype(int)
        x1, y1 = np.ceil(np.maximum(np.maximum(a, b), c)).astype(int)
        x, y = np.meshgrid(np.arange(x0, x1) + 0.5, np.arange(y0, y1) + 0.5)
        area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
        s = ((x - a[0]) * (c[1] - a[1]) - (y - a[1]) * (c[0] - a[0])) / area
        t = ((b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])) / area
        owner[y0:y1, x0:x1] += (s > 1e-6) & (t > 1e-6) & (s + t < 1 - 1e-6)
    assert owner.max() == 1, f"{(owner > 1).sum()} texels belong to two triangles"
    return f"{(owner == 1).mean():.0%} of the atlas is used"


def the_files_say_nothing_of_the_machine():
    machine = {str(Path.home()), Path.home().name, str(HERE.parents[1])}
    pattern = re.compile(rb"[/\\](home|users|tmp)[/\\]", re.I)
    for name, data in files(HERE).items():
        # A lone short word also happens in compressed data: it only counts between separators.
        assert not any(re.search(rb"(?<!\w)" + re.escape(w.encode()) + rb"(?!\w)", data) for w in machine if len(w) > 3), name
        assert not pattern.search(data), name
    return "no path, no name"


for check in (
    running_the_script_again_gives_the_same_files,
    the_two_formats_have_the_same_size_triangles_and_parts,
    the_files_stay_under_5_mb,
    normals_and_texture_coordinates_are_right,
    nothing_is_seen_from_behind,
    the_islands_of_the_simplified_chair_do_not_overlap,
    the_files_say_nothing_of_the_machine,
):
    print(f"ok  {check.__name__}: {check()}", flush=True)
print("every check passed")
