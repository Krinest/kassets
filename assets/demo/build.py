"""Builds the demo chair of Kassets: its textures, the detailed model and the simplified one.

    blender -b --factory-startup -P assets/demo/build.py [-- <output folder>]

Everything comes from the numbers of this file: no model, picture or texture is read. The output
folder is this one unless another is given. Running it again with the same Blender (5.3) gives the
same bytes.

Metres, Z up, the front of the chair towards -Y; the exporters turn it to Y up, front towards +Z.
"Left" and "right" are those of the person sitting. Normal maps have Y up (OpenGL).
"""

import hashlib
import math
import struct
import sys
import zlib
from pathlib import Path

import bpy
import numpy as np

HERE = Path(__file__).resolve().parent
OUT = Path(sys.argv[sys.argv.index("--") + 1]).resolve() if "--" in sys.argv else HERE
TAU = 2 * math.pi

# Side of one repeat of each texture, in metres. Rubber has none: a material made of plain values
# is a case the readers must know too.
TILE = {"fabric": 0.128, "plastic": 0.06, "painted_metal": 0.12, "brushed_metal": 0.08, "rubber": 0.1}
METAL = {"fabric": 0.0, "plastic": 0.0, "painted_metal": 0.0, "brushed_metal": 1.0, "rubber": 0.0}
RUBBER_COLOR = (0.030, 0.031, 0.034)  # linear
RUBBER_ROUGHNESS = 0.62
ATLAS = 1024


# ---------------------------------------------------------------- pictures


def save_png(path, pixels):
    """Writes 8-bit pixels, the first row at the bottom. No date, no text: the same bytes each time."""
    pixels = np.ascontiguousarray(pixels[::-1])
    height, width = pixels.shape[:2]
    channels = 1 if pixels.ndim == 2 else 3
    rows = pixels.reshape(height, width * channels).astype(np.int16)
    left = np.zeros_like(rows)
    left[:, channels:] = rows[:, :-channels]
    up = np.vstack([np.zeros_like(rows[:1]), rows[:-1]])
    corner = np.zeros_like(rows)
    corner[:, channels:] = up[:, :-channels]
    guess = left + up - corner
    da, db, dc = abs(guess - left), abs(guess - up), abs(guess - corner)
    paeth = np.where((da <= db) & (da <= dc), left, np.where(db <= dc, up, corner))
    filters = np.stack([rows, rows - left, rows - up, rows - (left + up) // 2, rows - paeth]).astype(np.uint8)
    best = np.argmin(np.abs(filters.astype(np.int8).astype(np.int32)).sum(axis=2), axis=0)
    raw = b"".join(bytes([f]) + filters[f, y].tobytes() for y, f in enumerate(best))

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    header = struct.pack(">IIBBBBB", width, height, 8, 0 if channels == 1 else 2, 0, 0, 0)
    path.write_bytes(
        b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")
    )


def to_bytes(values):
    return (np.clip(values, 0, 1) * 255 + 0.5).astype(np.uint8)


def srgb(linear):
    linear = np.clip(linear, 0, 1)
    return np.where(linear <= 0.0031308, linear * 12.92, 1.055 * linear ** (1 / 2.4) - 0.055)


def noise(rng, size, across, along):
    """Smooth noise that repeats, about -1 to 1. `across` and `along`: grain in pixels, on u and v."""
    fu, fv = np.meshgrid(np.fft.fftfreq(size), np.fft.fftfreq(size))
    keep = np.exp(-((fu * across) ** 2 + (fv * along) ** 2) * 2)
    field = np.real(np.fft.ifft2(np.fft.fft2(rng.standard_normal((size, size))) * keep))
    return field / (field.std() * 2.5)


def normal_map(height, depth):
    """Normals of a relief that repeats. `depth`: height of 1.0, in pixels."""
    du = (np.roll(height, -1, 1) - np.roll(height, 1, 1)) * depth / 2
    dv = (np.roll(height, -1, 0) - np.roll(height, 1, 0)) * depth / 2
    normal = np.stack([-du, -dv, np.ones_like(du)], axis=2)
    return normal / np.linalg.norm(normal, axis=2, keepdims=True)


def fabric():
    """A plain weave of thick threads, each made of a few tones of the same terracotta."""
    size, threads = 512, 64
    rng = np.random.default_rng(6)
    step = size // threads
    v, u = np.mgrid[0:size, 0:size]
    cu, cv = u // step, v // step
    au, av = (u % step + 0.5) / step * 2 - 1, (v % step + 0.5) / step * 2 - 1
    warp_over = (cu + cv) % 2 == 0
    across, along = np.where(warp_over, au, av), np.where(warp_over, av, au)
    height = np.sqrt(np.clip(1 - 0.9 * across**2, 0, 1)) * (0.45 + 0.55 * np.cos(along * math.pi / 2))
    # The tone follows the thread for a few stitches, as a mixed yarn does.
    warp = np.repeat(rng.random((threads // 4, threads)), 4, axis=0)
    weft = np.repeat(rng.random((threads, threads // 4)), 4, axis=1)
    tone = np.where(warp_over, warp[cv, cu], weft[cv, cu])[..., None]
    dark, mid, light = np.array([0.37, 0.090, 0.040]), np.array([0.44, 0.115, 0.052]), np.array([0.53, 0.165, 0.085])
    color = np.where(tone < 0.5, dark + (mid - dark) * tone * 2, mid + (light - mid) * (tone * 2 - 1))
    color = color * (0.50 + 0.60 * height[..., None])
    return color, normal_map(height, 2.2), 0.93 - 0.10 * height


def plastic():
    """Moulded plastic, with the fine grain of a mould."""
    size = 256
    rng = np.random.default_rng(7)
    grain = np.tanh(noise(rng, size, 5, 5) * 2.2)
    color = np.array([0.036, 0.038, 0.042]) * (1 + 0.10 * grain[..., None])
    return color, normal_map(grain, 0.55), 0.50 - 0.06 * grain


def painted_metal():
    """Powder paint: a warm light grey, with the faint waves of the powder."""
    size = 256
    rng = np.random.default_rng(8)
    wave = noise(rng, size, 9, 9)
    color = np.array([0.62, 0.58, 0.51]) * (1 + 0.02 * wave[..., None])
    return color, normal_map(wave, 0.16), 0.40 + 0.04 * wave


def brushed_metal():
    """Turned steel: fine lines along u, around the tube."""
    size = 256
    rng = np.random.default_rng(9)
    lines = noise(rng, size, 180, 1.6)
    color = np.array([0.66, 0.66, 0.67]) * (1 + 0.10 * lines[..., None])
    return color, normal_map(lines, 0.15), 0.27 + 0.09 * lines


def make_textures(folder):
    folder.mkdir(parents=True, exist_ok=True)
    made = {}
    for name, make in (
        ("fabric", fabric),
        ("plastic", plastic),
        ("painted_metal", painted_metal),
        ("brushed_metal", brushed_metal),
    ):
        color, normal, roughness = make()
        made[name] = (color, normal, roughness)
        save_png(folder / f"{name}_basecolor.png", to_bytes(srgb(color)))
        save_png(folder / f"{name}_normal.png", to_bytes(normal * 0.5 + 0.5))
        save_png(folder / f"{name}_roughness.png", to_bytes(roughness))
    flat = np.ones((4, 4, 1))
    made["rubber"] = (flat * RUBBER_COLOR, flat * (0.0, 0.0, 1.0), flat[..., 0] * RUBBER_ROUGHNESS)
    return made


# ---------------------------------------------------------------- shapes


class Part:
    """Triangles of one object. Texture coordinates are in metres, kept by chart for the atlas."""

    def __init__(self, name, origin=(0, 0, 0)):
        self.name, self.origin = name, np.array(origin, float)
        self.points, self.normals = [], []
        self.faces, self.uvs, self.materials, self.charts = [], [], [], []
        self.count = 0
        self.chart_count = 0

    def add(self, patches, material, place=None, mirror=False):
        """Adds patches (grid of points, grid of uv) that touch: their common points are welded."""
        points, quads, uvs, charts = [], [], [], []
        base = 0
        for grid, uv in patches:
            rows, columns = grid.shape[:2]
            index = np.arange(rows * columns).reshape(rows, columns) + base
            quad = np.stack([index[:-1, :-1], index[:-1, 1:], index[1:, 1:], index[1:, :-1]], axis=2).reshape(-1, 4)
            quads.append(quad)
            uvs.append(uv.reshape(-1, 2)[quad - base])
            charts.append(np.full(len(quad), self.chart_count))
            self.chart_count += 1
            points.append(grid.reshape(-1, 3))
            base += rows * columns
        points, quads = np.vstack(points), np.vstack(quads)
        uvs, charts = np.vstack(uvs).copy(), np.concatenate(charts)
        _, first, inverse = np.unique(np.round(points, 6), axis=0, return_index=True, return_inverse=True)
        points, quads = points[first], inverse.reshape(-1)[quads]
        if place is not None:
            points = place(points)
        if mirror:
            # The mirrored side is wound and mapped again, so that its texture is not reversed.
            points = points * (-1, 1, 1)
            quads, uvs = quads[:, ::-1], uvs[:, ::-1] * (-1, 1)

        diagonals = np.linalg.norm(points[quads[:, 0]] - points[quads[:, 2]], axis=1) - np.linalg.norm(
            points[quads[:, 1]] - points[quads[:, 3]], axis=1
        )
        turn = diagonals > 1e-6
        first_half = np.where(turn[:, None], (0, 1, 3), (0, 1, 2))
        second_half = np.where(turn[:, None], (1, 2, 3), (0, 2, 3))
        rows = np.arange(len(quads))[:, None]
        faces = np.vstack([quads[rows, first_half], quads[rows, second_half]])
        uvs = np.vstack([uvs[rows, first_half], uvs[rows, second_half]])
        charts = np.concatenate([charts, charts])

        cross = np.cross(points[faces[:, 1]] - points[faces[:, 0]], points[faces[:, 2]] - points[faces[:, 0]])
        real = np.linalg.norm(cross, axis=1) > 1e-10
        faces, uvs, charts, cross = faces[real], uvs[real], charts[real], cross[real]
        # The larger the triangle, the more it weighs: flat faces stay flat beside their bevels.
        normals = np.zeros_like(points)
        for corner in range(3):
            np.add.at(normals, faces[:, corner], cross)
        normals /= np.maximum(np.linalg.norm(normals, axis=1, keepdims=True), 1e-20)

        self.points.append(points)
        self.normals.append(normals)
        self.faces.append(faces + self.count)
        self.uvs.append(uvs)
        self.charts.append(charts)
        self.materials += [material] * len(faces)
        self.count += len(points)

    def arrays(self):
        return (np.vstack(self.points), np.vstack(self.normals), np.vstack(self.faces), np.vstack(self.uvs))


def close(ring):
    return np.vstack([ring, ring[:1]])


def lengths(points):
    return np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(points, axis=0), axis=1))])


def loft(rings, tile, caps=(True, True)):
    """A skin over closed rings that turn anticlockwise seen from the last one, with flat ends."""
    grid = np.array([close(ring) for ring in rings])
    around = lengths(grid[np.argmax([lengths(ring)[-1] for ring in grid])])
    # A whole number of repeats, so that the texture meets itself.
    around *= max(1, round(around[-1] / tile)) * tile / around[-1]
    along = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(grid, axis=0), axis=2).mean(axis=1))])
    patches = [(grid, np.stack(np.broadcast_arrays(around[None, :], along[:, None]), axis=2))]
    for end, wanted in zip((0, -1), caps):
        if not wanted:
            continue
        ring = grid[end]
        center = ring[:-1].mean(axis=0)
        out = ring[0] - center
        area = np.cross(ring[:-1] - center, ring[1:] - center).sum(axis=0) * (1 if end else -1)
        up = area / np.linalg.norm(area)
        e1 = out / np.linalg.norm(out)
        e2 = np.cross(up, e1)
        cap = np.array([ring, np.repeat(center[None], len(ring), axis=0)])
        if end == 0:
            cap = cap[::-1]
        patches.append((cap, np.stack([(cap - center) @ e1, (cap - center) @ e2], axis=2)))
    return patches


def rounded_rectangle(width, height, radius, segments):
    radius = min(radius, width / 2 - 1e-5, height / 2 - 1e-5)
    ring = []
    for corner, (sx, sy) in enumerate(((1, 1), (-1, 1), (-1, -1), (1, -1))):
        for k in range(segments + 1):
            angle = (corner + k / segments) * math.pi / 2
            ring.append(
                (sx * (width / 2 - radius) + radius * math.cos(angle), sy * (height / 2 - radius) + radius * math.sin(angle))
            )
    return np.array(ring)


def fillet(points, radius, segments):
    """A broken line whose corners are arcs. `radius`: one for all, or one for each inner point."""
    points = [np.array(p, float) for p in points]
    radii = [radius] * (len(points) - 2) if np.isscalar(radius) else radius
    line = [points[0]]
    for before, here, after, r in zip(points, points[1:], points[2:], radii):
        a, b = before - here, after - here
        a, b = a / np.linalg.norm(a), b / np.linalg.norm(b)
        half = math.acos(np.clip(a @ b, -1, 1)) / 2
        if r <= 0 or half > math.pi / 2 - 1e-3:
            line.append(here)
            continue
        middle = (a + b) / np.linalg.norm(a + b)
        center = here + middle * r / math.sin(half)
        start, end = here + a * r / math.tan(half) - center, here + b * r / math.tan(half) - center
        turn = math.pi - 2 * half
        for k in range(segments + 1):
            t = k / segments
            line.append(center + (start * math.sin((1 - t) * turn) + end * math.sin(t * turn)) / math.sin(turn))
    line.append(points[-1])
    return np.array(line)


def sweep(path, side, width, height, radius, tile, ends=0.0, corner=3, end_steps=3):
    """A bar along a path. `side` is the direction of its width; its ends are rounded by `ends`."""
    path, side = np.array(path, float), np.array(side, float)
    share = lengths(path) / lengths(path)[-1]
    width, height = (np.interp(share, np.linspace(0, 1, len(np.atleast_1d(v))), np.atleast_1d(v)) for v in (width, height))
    tangent = np.gradient(path, axis=0) if len(path) > 2 else np.repeat((path[1] - path[0])[None], 2, axis=0)
    tangent /= np.linalg.norm(tangent, axis=1, keepdims=True)
    sections = [(path[i], tangent[i], width[i], height[i], 0.0) for i in range(len(path))]
    if ends:
        steps = [math.pi / 2 * k / end_steps for k in range(1, end_steps + 1)]
        first, last = sections[0], sections[-1]
        for angle in steps:
            shift, inset = ends * math.sin(angle), ends * (1 - math.cos(angle))
            sections.insert(0, (first[0] - first[1] * shift, *first[1:4], inset))
            sections.append((last[0] + last[1] * shift, *last[1:4], inset))
    rings = []
    for at, along, w, h, inset in sections:
        ring = rounded_rectangle(w - 2 * inset, h - 2 * inset, max(radius - inset, 0.0004), corner)
        rings.append(at + ring[:, :1] * side + ring[:, 1:] * np.cross(along, side))
    return loft(rings, tile)


def turned(profile, segments, tile):
    """A solid of revolution around Z. `profile`: (radius, height), from the bottom to the top."""
    angles = np.arange(segments) / segments * TAU
    circle = np.stack([np.cos(angles), np.sin(angles), np.zeros(segments)], axis=1)
    return loft([circle * r + (0, 0, z) for r, z in profile], tile)


def outline(a, b, power, taper, count):
    """A soft rectangle of half sizes a and b, wider at the bottom by `taper`. More points at the corners."""
    angles = np.linspace(0, TAU, 2049)
    c, s = np.cos(angles), np.sin(angles)
    x = a * np.sign(c) * np.abs(c) ** (2 / power)
    y = b * np.sign(s) * np.abs(s) ** (2 / power)
    x = x * (1 - taper * y / b)
    line = np.stack([x, y], axis=1)
    along = np.diff(line, axis=0)
    turn = np.abs(np.diff(np.unwrap(np.arctan2(along[:, 1], along[:, 0]))))
    share = np.concatenate([[0], np.cumsum(np.linalg.norm(along, axis=1) / lengths(line)[-1] + np.append(turn, 0) / TAU * 1.6)])
    at = np.linspace(0, share[-1], count + 1)[:-1]
    return np.stack([np.interp(at, share, line[:, k]) for k in (0, 1)], axis=1)


def outward(ring):
    along = np.roll(ring, -1, axis=0) - np.roll(ring, 1, axis=0)
    normal = np.stack([along[:, 1], -along[:, 0]], axis=1)
    return normal / np.linalg.norm(normal, axis=1, keepdims=True)


def flat(ring, z):
    return np.column_stack([ring, np.full(len(ring), z)])


def cushion(part, shape, band, crown, shell, place, fine):
    """An upholstered pad: a domed panel with a sewn line, a piping, a side band, a shell under it."""
    count = 64 if fine else 20
    edge = outline(*shape, count)
    out = outward(edge)

    def smaller(d):
        # An outline of its own: moving the points of the edge would cross them in the corners.
        a, b, power, taper = shape
        return outline(a - d, b - d, power, taper, count)

    # The panel: a border of even width, a sewn line, then the middle. The rings are close together
    # where it curves.
    seam = 0.052
    if fine:
        inset = [0, 0.0015, 0.004, 0.009, 0.018, 0.031, 0.043, 0.048, 0.050, 0.052, 0.054, 0.056, 0.060, 0.067, 0.078]
        share = [0.8, 0.55, 0.3, 0]
    else:
        inset, share = [0, 0.012, 0.052], [0.5, 0]
    steps = [(smaller(d), d) for d in inset]
    steps += [(steps[-1][0] * t, inset[-1] + (1 - t) * 0.15) for t in share]
    rings = []
    for ring, d in steps:
        height = crown * (1 - math.exp(-((d / 0.017) ** 0.8)))
        if fine:
            height -= 0.0085 * math.exp(-(((d - seam) / 0.0032) ** 2)) + 0.0035 * math.exp(-(((d - seam) / 0.012) ** 2))
        rings.append(close(flat(ring, band + height)))
    panel = np.array(rings)
    part.add([(panel, panel[..., :2])], "fabric", place)

    if fine:
        radius = 0.0034
        rings = []
        for k in range(7):
            angle = TAU * k / 6
            rings.append(flat(edge + out * (radius * 0.35 - radius * math.cos(angle)), band - radius * math.sin(angle)))
        part.add(loft(rings, TILE["fabric"], (False, False)), "fabric", place)

    steps = 5 if fine else 2
    rings = []
    for k in range(steps + 1):
        t = k / steps
        rings.append(flat(edge + out * (0.0055 * math.sin(math.pi * t) - 0.004 * (1 - t)), band * t))
    part.add(loft(rings, TILE["fabric"], (False, False)), "fabric", place)

    # The shell holds the pad: a thin lip around it, then a rounded underside.
    lip, depth = shell
    profile = [(0.075, -depth), (0.040, -depth), (0.020, -depth * 0.93), (0.008, -depth * 0.72), (0.0005, -depth * 0.36)]
    profile += [(-0.0015, lip * 0.8), (-0.0002, lip), (0.006, lip)]
    if not fine:
        profile = [(0.030, -depth), (0.006, -depth * 0.6), (-0.001, lip)]
    part.add(loft([flat(smaller(d), z) for d, z in profile], TILE["plastic"], (True, False)), "plastic", place)


# ---------------------------------------------------------------- the chair

SEAT_Z = 0.418
LIFT_TOP = 0.352


def place_seat(p):
    x, y, z = p[:, 0], p[:, 1], p[:, 2]
    front = np.clip((-y - 0.07) / 0.17, 0, None)
    rear = np.clip(y / 0.24, 0, None)
    hollow = np.exp(-((x / 0.15) ** 2) - ((y - 0.05) / 0.13) ** 2)
    # The hollow is in the pad, not in the shell under it.
    pad = np.clip(z / 0.04, 0, 1)
    z = z - 0.034 * front**2 + 0.012 * rear**3 + 0.010 * (np.abs(x) / 0.25) ** 3 * pad - 0.011 * hollow * pad
    return np.column_stack([x, y, z + SEAT_Z])


BACK_AT = np.array([0.0, 0.272, 0.785])
BACK_TILT = math.radians(9)


def place_back(p):
    """From the flat pad (across, up, towards the person) to the bent and leaning back."""
    u, v, w = p[:, 0], p[:, 1], p[:, 2]
    w = w + 0.95 * u**2 + 0.024 * np.exp(-(((v + 0.13) / 0.12) ** 2)) - 0.030 * np.clip((v - 0.08) / 0.21, 0, None) ** 2
    y, z = -w, v
    c, s = math.cos(BACK_TILT), math.sin(BACK_TILT)
    return np.column_stack([u, y * c + z * s, -y * s + z * c]) + BACK_AT


def moved(x=0.0, y=0.0, z=0.0, turn=0.0):
    c, s = math.cos(turn), math.sin(turn)
    return lambda p: np.column_stack([p[:, 0] * c - p[:, 1] * s + x, p[:, 0] * s + p[:, 1] * c + y, p[:, 2] + z])


def along_x(x=0.0, y=0.0, z=0.0):
    """Lays what was turned around Z on the X axis."""
    return lambda p: np.column_stack([p[:, 2] + x, p[:, 0] + y, p[:, 1] + z])


def along_y(x=0.0, y=0.0, z=0.0):
    return lambda p: np.column_stack([p[:, 1] + x, p[:, 2] + y, p[:, 0] + z])


def bevelled(profile, radius, fine, steps=3):
    return fillet(profile, radius, steps if fine else 1)


CASTER_CIRCLE, CASTER_Z = 0.305, 0.077


def caster_places():
    for k in range(5):
        around = -math.pi / 2 + k * TAU / 5
        # Each one stopped where it rolled to.
        yield (CASTER_CIRCLE * math.cos(around), CASTER_CIRCLE * math.sin(around), CASTER_Z), around + (0.5, 2.2, -0.7, 1.4, -2.0)[k]


def make_seat(fine):
    part = Part("seat", (0, 0, SEAT_Z))
    cushion(part, (0.248, 0.238, 4.6, 0.05), 0.042, 0.020, (0.006, 0.017), place_seat, fine)
    return part


def make_back(fine):
    part = Part("back", BACK_AT)
    cushion(part, (0.220, 0.270, 4.4, 0.05), 0.026, 0.020, (0.005, 0.013), place_back, fine)
    return part


def make_frame(fine):
    part = Part("frame", (0, 0, 0))
    paint, tile = "painted_metal", TILE["painted_metal"]
    x_axis, corner = (1, 0, 0), 3 if fine else 1

    # The star: a hub and five arms that get thinner towards their caster.
    hub = [(0.030, 0.070), (0.049, 0.070), (0.052, 0.118), (0.037, 0.141), (0.0265, 0.141)]
    part.add(turned(bevelled(hub, [0.004, 0.012, 0.006], fine), 40 if fine else 10, tile), paint)
    for k in range(5):
        turn = -math.pi / 2 + k * TAU / 5
        share = np.linspace(0, 1, 7 if fine else 3)
        path = [(0.02 + (CASTER_CIRCLE - 0.022) * t, 0, 0.105 - 0.017 * t**1.6) for t in share]
        bar = sweep(path, (0, 1, 0), [0.058, 0.047, 0.040, 0.036], [0.046, 0.038, 0.030, 0.023], 0.0095, tile, 0.009 if fine else 0, 2 if fine else 1, 2)
        part.add(bar, paint, moved(turn=turn))
        cup = [(0.0125, 0.068), (0.0185, 0.068), (0.0185, 0.1035), (0.008, 0.1035)]
        part.add(turned(bevelled(cup, [0.002, 0.004], fine, 2), 18 if fine else 6, tile), paint, moved(CASTER_CIRCLE * math.cos(turn), CASTER_CIRCLE * math.sin(turn)))

    # The mechanism under the seat, and the plate that carries it.
    body = [(0, -0.105, 0.374), (0, -0.04, 0.370), (0, 0.105, 0.370)]
    part.add(sweep(body, x_axis, [0.105, 0.150, 0.150, 0.125], [0.030, 0.046, 0.046, 0.040], 0.014, tile, 0.010 if fine else 0, corner), paint)
    part.add(sweep([(0, -0.125, 0.3975), (0, 0.125, 0.3975)], x_axis, 0.210, 0.009, 0.003, tile, 0.003 if fine else 0, 2 if fine else 1), paint)

    # One flat bar goes back, turns, and carries the back.
    top = place_back(np.array([[0, -0.020, -0.013]]))[0]
    low = place_back(np.array([[0, -0.10, -0.013]]))[0]
    lean = (top - low) / np.linalg.norm(top - low)
    behind = np.array([0, 0.010, 0])
    bar = fillet([(0, 0.07, 0.369), (0, 0.335, 0.360), low + behind, top + behind], [0.080, 0.20], 8 if fine else 3)
    part.add(sweep(bar, x_axis, [0.090, 0.090, 0.078, 0.068], [0.020, 0.017, 0.014, 0.013], 0.006, tile, 0.006 if fine else 0, corner), paint)

    # What the hand uses: the lever of the lift, the knob of the tilt, the knob of the back.
    plastic, grain = "plastic", TILE["plastic"]
    if fine:
        rod = fillet([(-0.06, -0.045, 0.372), (-0.150, -0.045, 0.372), (-0.205, -0.045, 0.362)], 0.05, 5)
        part.add(sweep(rod, (0, 1, 0), 0.008, 0.008, 0.0039, TILE["brushed_metal"], 0, 3), "brushed_metal")
        paddle = [(-0.200, -0.045, 0.363), (-0.225, -0.045, 0.3585), (-0.252, -0.045, 0.3545)]
        part.add(sweep(paddle, (0, 1, 0), [0.020, 0.034, 0.038], [0.013, 0.010, 0.008], 0.0038, grain, 0.0038, 3), plastic)
    knob = [(0.010, 0), (0.023, 0), (0.0255, -0.030), (0.012, -0.030)]
    knob = [(r, z) for r, z in knob[::-1]]
    part.add(turned(bevelled(knob, [0.005, 0.003], fine), 32 if fine else 8, grain), plastic, along_y(0, -0.112, 0.374))
    knob = bevelled([(0.010, 0), (0.021, 0), (0.0185, 0.021), (0.008, 0.021)], [0.002, 0.005], fine)
    at = top + behind - lean * 0.020
    part.add(turned(knob, 32 if fine else 8, grain), plastic, along_y(0, at[1] + 0.0055, at[2]))
    return part


def make_gas_lift(fine):
    part = Part("gas_lift", (0, 0, 0.060))
    around = 36 if fine else 10
    tube = [(0.018, 0.060), (0.0255, 0.060), (0.0255, 0.232), (0.0285, 0.234), (0.0285, 0.252), (0.0160, 0.254)]
    part.add(turned(bevelled(tube, [0.003, 0, 0.0015, 0.004], fine), around, TILE["plastic"]), "plastic")
    piston = [(0.0155, 0.245), (0.0155, LIFT_TOP)]
    part.add(turned(piston, around, TILE["brushed_metal"]), "brushed_metal")
    return part


def make_armrest(name, fine, mirror):
    side = -1 if mirror else 1
    part = Part(name, (side * 0.10, 0.01, 0.390))
    y_axis, corner = (0, 1, 0), 3 if fine else 1
    bar = fillet([(0.075, 0.012, 0.388), (0.292, 0.012, 0.384), (0.300, 0.004, 0.630)], 0.060, 10 if fine else 3)
    part.add(sweep(bar, y_axis, [0.056, 0.056, 0.048, 0.044], 0.013, 0.005, TILE["painted_metal"], 0.004 if fine else 0, corner), "painted_metal", mirror=mirror)
    sleeve = [(0.2972, 0.0067, 0.535), (0.3000, 0.004, 0.634)]
    part.add(sweep(sleeve, y_axis, [0.058, 0.062], [0.025, 0.027], 0.010, TILE["plastic"], 0.004 if fine else 0, corner), "plastic", mirror=mirror)

    # The pad: a hard base, and a soft top that falls a little at the front.
    count = 36 if fine else 12
    edge = outline(0.043, 0.128, 3.2, -0.10, count)
    out = outward(edge)

    def place(p):
        x, y, z = p[:, 0], p[:, 1], p[:, 2]
        return np.column_stack([x + 0.297, y - 0.028, z + 0.640 - 0.9 * np.clip(-y - 0.03, 0, None) ** 2])

    base = [(0.012, 0), (0.006, 0.0008), (0.004, 0.003), (0.004, 0.010)] if fine else [(0.006, 0), (0.004, 0.010)]
    part.add(loft([flat(edge - out * d, z) for d, z in base], TILE["plastic"], (True, False)), "plastic", place, mirror)
    if fine:
        soft = [(0.006, 0.0075), (0.0015, 0.0085), (0, 0.011), (0, 0.018), (0.0018, 0.0240), (0.0065, 0.0290), (0.016, 0.0320)]
    else:
        soft = [(0, 0.009), (0.001, 0.021), (0.010, 0.0308)]
    part.add(loft([flat(edge - out * d, z) for d, z in soft], TILE["rubber"], (True, True)), "rubber", place, mirror)
    return part


def make_caster(name, fine):
    """Two wheels behind the stem, under one guard. The origin is where the stem turns."""
    part = Part(name)
    grain, around = TILE["plastic"], 20 if fine else 12
    radius, trail, axle = 0.0275, 0.020, 0.0275 - CASTER_Z
    for side in (-1, 1):
        tyre = [(0.017, 0.0045), (radius, 0.0045), (radius, 0.0215), (0.017, 0.0215)]
        disc = [(0.006, 0.0055), (0.0182, 0.0055), (0.0182, 0.0195), (0.0125, 0.0195), (0.0095, 0.0222), (0.004, 0.0222)]
        if side < 0:
            tyre, disc = ([(r, -x) for r, x in reversed(line)] for line in (tyre, disc))
        inner = [0, 0, 0.0015, 0.0015] if side > 0 else [0.0015, 0.0015, 0, 0]
        part.add(turned(bevelled(tyre, 0.0045, fine, 2), around, TILE["rubber"]), "rubber", along_x(0, trail, axle))
        if fine:
            part.add(turned(bevelled(disc, inner, True, 1), 14, grain), "plastic", along_x(0, trail, axle))
    angles = np.radians(np.linspace(-8, 172, 11 if fine else 5))
    guard = [(0, trail - 0.0308 * math.cos(a), axle + 0.0308 * math.sin(a)) for a in angles]
    part.add(sweep(guard, (1, 0, 0), [0.030, 0.045, 0.047, 0.045, 0.030], 0.0036, 0.0016, grain, 0.0015 if fine else 0, 1, 1), "plastic")
    if fine:
        web = [(0.004, -0.0035), (0.0290, -0.0035), (0.0290, 0.0035), (0.004, 0.0035)]
        part.add(turned(web, 14, grain), "plastic", along_x(0, trail, axle))
    stem = [(0.0075, axle + 0.018), (0.0125, axle + 0.018), (0.0125, -0.012), (0.0075, -0.0105), (0.0075, 0.004)]
    part.add(turned(bevelled(stem, [0, 0.002, 0], fine, 2), 16 if fine else 6, grain), "plastic")
    if fine:
        pin = [(0.0058, -0.014), (0.0058, 0.006)]
        part.add(turned(pin, 12, TILE["brushed_metal"]), "brushed_metal")
    return part


def make_chair(fine):
    """The parts, without the casters, then the caster: the five are the same."""
    parts = [
        make_frame(fine),
        make_gas_lift(fine),
        make_seat(fine),
        make_back(fine),
        make_armrest("armrest_left", fine, False),
        make_armrest("armrest_right", fine, True),
    ]
    return parts, make_caster("caster", fine)


# ---------------------------------------------------------------- the simplified chair


def make_simple(parts, caster, textures, folder):
    """One mesh, one material: every chart of every part gets its own place in one atlas."""
    points, normals, faces, uvs, charts, materials = [], [], [], [], [], []
    count = chart_count = 0
    placed = [(part, None) for part in parts] + [(caster, moved(*at, turn)) for at, turn in caster_places()]
    for part, place in placed:
        p, n, f, uv = part.arrays()
        if place:
            n = place(n) - place(np.zeros((1, 3)))
            p = place(p)
        points.append(p)
        normals.append(n)
        faces.append(f + count)
        uvs.append(uv)
        charts.append(np.concatenate(part.charts) + chart_count)
        materials += part.materials
        count += len(p)
        chart_count += part.chart_count
    points, normals, faces, uvs, charts = (np.concatenate(v) for v in (points, normals, faces, uvs, charts))
    materials = np.array(materials)

    boxes = []
    for chart in range(chart_count):
        mine = charts == chart
        low, high = uvs[mine].min(axis=(0, 1)), uvs[mine].max(axis=(0, 1))
        boxes.append((low, high - low, str(materials[mine][0])))
    order = sorted(range(chart_count), key=lambda c: (-boxes[c][1][1], c))
    gap = 3

    def pack(scale):
        """Shelves, the tallest first. None when it does not fit."""
        x = y = shelf = 0
        at = {}
        for chart in order:
            w, h = (int(math.ceil(side * scale)) + 1 + 2 * gap for side in boxes[chart][1])
            if x + w > ATLAS:
                x, y, shelf = 0, y + shelf, 0
            if w > ATLAS or y + h > ATLAS:
                return None
            at[chart] = (x, y, w, h)
            x, shelf = x + w, max(shelf, h)
        return at

    low, high = 50.0, 2000.0
    for _ in range(24):
        middle = (low + high) / 2
        low, high = (middle, high) if pack(middle) else (low, middle)
    scale, at = low, pack(low)

    color, normal = np.zeros((ATLAS, ATLAS, 3)), np.zeros((ATLAS, ATLAS, 3))
    normal[..., 2] = 1
    roughness, metal = np.ones((ATLAS, ATLAS)), np.zeros((ATLAS, ATLAS))
    placed_uvs = np.zeros_like(uvs)
    # A thread is as wide as a texel: each texel looks at two of them, or the weave would beat.
    fine = 8
    spread = ((np.arange(fine) + 0.5) / fine - 0.5) * 2 + 0.5
    for chart in range(chart_count):
        corner, _, material = boxes[chart]
        x, y, w, h = at[chart]
        mine = charts == chart
        placed_uvs[mine] = ((uvs[mine] - corner) * scale + (x + gap + 0.5, y + gap + 0.5)) / ATLAS
        size = textures[material][0].shape[0]
        us = ((np.arange(w)[:, None] + spread).reshape(-1) - gap - 0.5) / scale + corner[0]
        vs = ((np.arange(h)[:, None] + spread).reshape(-1) - gap - 0.5) / scale + corner[1]
        columns = np.floor(us / TILE[material] * size).astype(int) % size
        rows = np.floor(vs / TILE[material] * size).astype(int) % size

        def sample(texture):
            block = texture[np.ix_(rows, columns)]
            return block.reshape(h, fine, w, fine, *texture.shape[2:]).mean(axis=(1, 3))

        place = np.s_[y : y + h, x : x + w]
        color[place], normal[place], roughness[place] = (sample(t) for t in textures[material])
        metal[place] = METAL[material]
    normal /= np.linalg.norm(normal, axis=2, keepdims=True)
    save_png(folder / "chair_simple_basecolor.png", to_bytes(srgb(color)))
    save_png(folder / "chair_simple_normal.png", to_bytes(normal * 0.5 + 0.5))
    save_png(folder / "chair_simple_roughness.png", to_bytes(roughness))
    save_png(folder / "chair_simple_metallic.png", to_bytes(metal))
    return points, normals, faces, placed_uvs


# ---------------------------------------------------------------- Blender


def make_material(name, folder, metallic=0.0, textured=True, metallic_map=False):
    material = bpy.data.materials.new(name)
    material.use_backface_culling = True
    nodes, links = material.node_tree.nodes, material.node_tree.links
    shader = nodes["Principled BSDF"]
    shader.inputs["Metallic"].default_value = metallic

    def picture(kind, colors):
        node = nodes.new("ShaderNodeTexImage")
        node.image = bpy.data.images.load(str(folder / f"{name}_{kind}.png"))
        node.image.colorspace_settings.name = colors
        return node.outputs["Color"]

    if not textured:
        shader.inputs["Base Color"].default_value = (*RUBBER_COLOR, 1)
        shader.inputs["Roughness"].default_value = RUBBER_ROUGHNESS
        return material
    links.new(picture("basecolor", "sRGB"), shader.inputs["Base Color"])
    links.new(picture("roughness", "Non-Color"), shader.inputs["Roughness"])
    if metallic_map:
        links.new(picture("metallic", "Non-Color"), shader.inputs["Metallic"])
    bump = nodes.new("ShaderNodeNormalMap")
    links.new(picture("normal", "Non-Color"), bump.inputs["Color"])
    links.new(bump.outputs["Normal"], shader.inputs["Normal"])
    return material


def make_mesh(name, points, normals, faces, uvs, names, materials):
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(points.tolist(), [], faces.tolist())
    used = [m for m in materials if m in set(names)]
    for used_name in used:
        mesh.materials.append(materials[used_name])
    mesh.polygons.foreach_set("material_index", [used.index(n) for n in names])
    mesh.uv_layers.new(name="UVMap").data.foreach_set("uv", uvs.reshape(-1).astype(np.float32))
    mesh.polygons.foreach_set("use_smooth", [True] * len(faces))
    mesh.normals_split_custom_set_from_vertices(normals.tolist())
    if mesh.validate(verbose=True):
        raise RuntimeError(f"{name}: broken mesh")
    return mesh


def make_object(name, mesh, parent=None, location=(0, 0, 0), turn=0.0):
    thing = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(thing)
    thing.parent = parent
    thing.location = location
    thing.rotation_euler = (0, 0, turn)
    return thing


def part_mesh(part, materials):
    points, normals, faces, uvs = part.arrays()
    tiles = np.array([TILE[m] for m in part.materials])[:, None, None]
    return make_mesh(part.name, points - part.origin, normals, faces, uvs / tiles, part.materials, materials)


def empty_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.context.scene.unit_settings.system = "METRIC"


def make_repeatable():
    """The FBX exporter writes the date, ids that change at each run and the folder it runs in."""
    import datetime

    from io_scene_fbx import export_fbx_bin, fbx_utils

    class Clock:
        @staticmethod
        def now():
            return datetime.datetime(2000, 1, 1)

    export_fbx_bin.datetime = type("datetime", (), {"datetime": Clock})
    fbx_utils.hash = lambda key: int.from_bytes(hashlib.sha256(repr(key).encode()).digest()[:7], "big")
    original = export_fbx_bin._gen_vid_path
    export_fbx_bin._gen_vid_path = lambda image, scene: (original(image, scene)[1],) * 2


def export(name):
    bpy.ops.export_scene.gltf(filepath=str(OUT / f"{name}.glb"), export_format="GLB", export_yup=True)
    bpy.ops.export_scene.fbx(
        filepath=str(OUT / f"{name}.fbx"),
        object_types={"EMPTY", "MESH"},
        apply_scale_options="FBX_SCALE_ALL",
        mesh_smooth_type="OFF",
        path_mode="RELATIVE",
        bake_anim=False,
    )


def main():
    make_repeatable()
    folder = OUT / "textures"
    textures = make_textures(folder)

    empty_scene()
    materials = {
        name: make_material(name, folder, METAL[name], textured=name != "rubber") for name in TILE
    }
    parts, caster = make_chair(fine=True)
    root = make_object("chair", None)
    objects = {}
    for part in parts:
        parent = objects.get("frame", root)
        origin = part.origin - (parts[0].origin if parent != root else 0)
        objects[part.name] = make_object(part.name, part_mesh(part, materials), parent, origin)
    wheels = part_mesh(caster, materials)
    for number, (at, turn) in enumerate(caster_places(), 1):
        make_object(f"caster_{number}", wheels, objects["frame"], at, turn)
    export("chair")

    empty_scene()
    parts, caster = make_chair(fine=False)
    points, normals, faces, uvs = make_simple(parts, caster, textures, folder)
    material = make_material("chair_simple", folder, metallic_map=True)
    mesh = make_mesh("chair_simple", points, normals, faces, uvs, ["chair_simple"] * len(faces), {"chair_simple": material})
    make_object("chair_simple", mesh)
    export("chair_simple")


main()
