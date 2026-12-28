//! The trial of #465, on a branch that is never merged: the models of scripts in one picture and one
//! material, measured. It writes its pictures and its figures in `target/image-tests/one-picture/`.
//! See docs/one-picture.md.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use glam::{Affine2, Vec2, Vec3, Vec4};
use kassets_core::masks::Masks;
use kassets_core::model::{Channel, Map, Material, Texture, TextureSource, Transparency, Wrap};
use kassets_core::trust::Runnable;
use kassets_core::{Folder, Limits, Model, pictures};
use kassets_render::{Picture, Prepared};
use kassets_script::{Asked, Files, Stop};

use crate::compare::{self, Difference};
use crate::model::{draw, three_quarters};

/// Around each island, in texels of its picture.
const MARGIN: i32 = 4;
/// An island starts and ends on a block of 4 x 4 texels: the blocks of a compressed picture.
const BLOCK: i32 = 4;
/// The longest side of a picture.
const LONGEST: u32 = 8192;
/// The picture of the distances has a texel where the other one has so many on a side.
const COARSER: f32 = 4.0;

fn out() -> PathBuf {
    let folder = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap())
        .join("../../target/image-tests/one-picture");
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn root() -> PathBuf {
    Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..")
}

/// A model made by a script with some settings, and the folder it was made in.
struct Run {
    label: String,
    folder: Folder,
    model: Model,
}

fn run(folder: &Path, script: &str, typed: &[(&str, &str)]) -> Run {
    let folder = Folder::open(folder).unwrap();
    let runnable = Runnable::named(&folder, &folder.root().join(script)).unwrap();
    let asked = Asked {
        typed: typed
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        ..Asked::default()
    };
    let limits = kassets_script::Limits::default();
    let mut files = Files::default();
    let made = kassets_script::model(&runnable, &asked, &limits, &Stop::default(), &mut files);
    let made = made.unwrap_or_else(|error| panic!("{script}: {error}"));
    let label = if typed.is_empty() {
        "as written".to_owned()
    } else {
        let said: Vec<String> = typed.iter().map(|(n, v)| format!("{n}={v}")).collect();
        said.join(" ")
    };
    Run {
        label,
        folder,
        model: made.reading.model,
    }
}

/// Triangles of a surface that share their corners: a piece of the surface laid flat in metres.
struct Island {
    mesh: usize,
    surface: usize,
    /// Their ranks in the surface.
    triangles: Vec<u32>,
    vertices: Vec<u32>,
    low: Vec2,
    high: Vec2,
    /// The name of its material: the same name is the same material in a script.
    look: String,
}

fn islands(model: &Model) -> Vec<Island> {
    let mut found = Vec::new();
    for (m, mesh) in model.meshes.iter().enumerate() {
        for (s, surface) in mesh.surfaces.iter().enumerate() {
            let count = surface.positions.len();
            let mut parent: Vec<u32> = (0..count as u32).collect();
            fn root(parent: &mut [u32], mut at: u32) -> u32 {
                while parent[at as usize] != at {
                    parent[at as usize] = parent[parent[at as usize] as usize];
                    at = parent[at as usize];
                }
                at
            }
            for &[a, b, c] in &surface.triangles {
                for other in [b, c] {
                    let (x, y) = (root(&mut parent, a), root(&mut parent, other));
                    if x != y {
                        parent[x.max(y) as usize] = x.min(y);
                    }
                }
            }
            let mut by_root: HashMap<u32, usize> = HashMap::new();
            let first = found.len();
            let look = surface
                .material
                .map_or(String::new(), |at| model.materials[at].name.clone());
            for (t, triangle) in surface.triangles.iter().enumerate() {
                let r = root(&mut parent, triangle[0]);
                let at = *by_root.entry(r).or_insert_with(|| {
                    found.push(Island {
                        mesh: m,
                        surface: s,
                        triangles: Vec::new(),
                        vertices: Vec::new(),
                        low: Vec2::splat(f32::MAX),
                        high: Vec2::splat(f32::MIN),
                        look: look.clone(),
                    });
                    found.len() - 1
                });
                found[at].triangles.push(t as u32);
            }
            let uvs = &surface.uv_sets[0];
            let mut seen = vec![false; count];
            for island in &mut found[first..] {
                for &t in &island.triangles {
                    for corner in surface.triangles[t as usize] {
                        if !seen[corner as usize] {
                            seen[corner as usize] = true;
                            island.vertices.push(corner);
                            let uv = uvs[corner as usize];
                            island.low = island.low.min(uv);
                            island.high = island.high.max(uv);
                        }
                    }
                }
            }
        }
    }
    found
}

/// The place of an island in texels of the metres, its margin included: `origin` is the texel of the
/// metres where it starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Rect {
    origin: (i32, i32),
    size: (i32, i32),
}

impl Rect {
    fn of(low: Vec2, high: Vec2, density: f32) -> Self {
        let lo = (low * density).floor().as_ivec2() - MARGIN;
        let hi = (high * density).ceil().as_ivec2() + MARGIN;
        let up = |n: i32| (n + BLOCK - 1) / BLOCK * BLOCK;
        Self {
            origin: (lo.x, lo.y),
            size: (up(hi.x - lo.x), up(hi.y - lo.y)),
        }
    }

    fn holds(&self, other: &Self) -> bool {
        self.origin.0 <= other.origin.0
            && self.origin.1 <= other.origin.1
            && other.origin.0 + other.size.0 <= self.origin.0 + self.size.0
            && other.origin.1 + other.size.1 <= self.origin.1 + self.size.1
    }

    fn area(&self) -> i64 {
        i64::from(self.size.0) * i64::from(self.size.1)
    }
}

/// Where each rectangle is in a picture of `width` x `height`: the highest first, each where it ends
/// lowest over those before, then leftmost. Of the widths that are powers of two, the one that gives
/// the smallest picture. None when it would be wider or higher than `LONGEST`.
/// Where each rectangle starts, and the width and the height of the picture.
type Packed = (Vec<(i32, i32)>, u32, u32);

fn pack(sizes: &[(i32, i32)]) -> Option<Packed> {
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_by_key(|&at| (-sizes[at].1, -sizes[at].0, at));
    let widest = sizes.iter().map(|s| s.0).max().unwrap_or(BLOCK);
    let mut side = (widest as u32).max(BLOCK as u32).next_power_of_two();
    let mut best: Option<Packed> = None;
    while side <= LONGEST {
        let columns = (side as i32 / BLOCK) as usize;
        let mut tops = vec![0i32; columns];
        let mut places = vec![(0, 0); sizes.len()];
        for &at in &order {
            let (w, h) = sizes[at];
            let wide = (w / BLOCK) as usize;
            let mut chosen = (i32::MAX, 0);
            for x in 0..=columns - wide {
                let y = *tops[x..x + wide].iter().max().unwrap();
                if y < chosen.0 {
                    chosen = (y, x);
                }
            }
            let (y, x) = chosen;
            tops[x..x + wide].fill(y + h);
            places[at] = (x as i32 * BLOCK, y);
        }
        let height = (*tops.iter().max().unwrap_or(&0) as u32)
            .max(1)
            .next_power_of_two();
        let area = u64::from(side) * u64::from(height);
        let better = best
            .as_ref()
            .is_none_or(|(_, w, h)| area < u64::from(*w) * u64::from(*h));
        if height <= LONGEST && better {
            best = Some((places, side, height));
        }
        if height < side {
            break;
        }
        side *= 2;
    }
    best
}

/// The islands of several runs in one picture.
struct Laid {
    width: u32,
    height: u32,
    /// For each island of each run: where its rectangle starts in the picture.
    places: Vec<Vec<(i32, i32)>>,
    rects: Vec<Vec<Rect>>,
    /// The runs and islands that have pixels of their own.
    owners: Vec<(usize, usize)>,
    same: usize,
    inside: usize,
}

fn lay(runs: &[(&Model, Vec<Island>)], density: f32) -> Option<Laid> {
    let rects: Vec<Vec<Rect>> = runs
        .iter()
        .map(|(_, islands)| {
            let rect = |i: &Island| Rect::of(i.low, i.high, density);
            islands.iter().map(rect).collect()
        })
        .collect();
    let mut all: Vec<(usize, usize)> = runs
        .iter()
        .enumerate()
        .flat_map(|(r, (_, islands))| (0..islands.len()).map(move |i| (r, i)))
        .collect();
    let look = |(r, i): (usize, usize)| runs[r].1[i].look.as_str();
    all.sort_by(|&a, &b| {
        let (ra, rb) = (rects[a.0][a.1], rects[b.0][b.1]);
        (rb.area(), look(a), ra, a).cmp(&(ra.area(), look(b), rb, b))
    });
    let mut owners: Vec<(usize, usize)> = Vec::new();
    let mut of_look: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut owner_of = HashMap::new();
    let (mut same, mut inside) = (0, 0);
    for &island in &all {
        let rect = rects[island.0][island.1];
        let candidates = of_look.entry(look(island)).or_default();
        let found = candidates.iter().copied().find(|&o| {
            let (r, i) = owners[o];
            rects[r][i].holds(&rect)
        });
        match found {
            Some(o) => {
                let (r, i) = owners[o];
                if rects[r][i] == rect {
                    same += 1;
                } else {
                    inside += 1;
                }
                owner_of.insert(island, o);
            }
            None => {
                candidates.push(owners.len());
                owner_of.insert(island, owners.len());
                owners.push(island);
            }
        }
    }
    let sizes: Vec<(i32, i32)> = owners.iter().map(|&(r, i)| rects[r][i].size).collect();
    let (spots, width, height) = pack(&sizes)?;
    let places = runs
        .iter()
        .enumerate()
        .map(|(r, (_, islands))| {
            (0..islands.len())
                .map(|i| {
                    let o = owner_of[&(r, i)];
                    let (or, oi) = owners[o];
                    let (own, theirs) = (rects[r][i], rects[or][oi]);
                    let spot = spots[o];
                    (
                        spot.0 + own.origin.0 - theirs.origin.0,
                        spot.1 + own.origin.1 - theirs.origin.1,
                    )
                })
                .collect()
        })
        .collect();
    Some(Laid {
        width,
        height,
        places,
        rects,
        owners,
        same,
        inside,
    })
}

/// A decoded picture and its levels, each half the one before, as a card makes them.
struct Source {
    levels: Vec<(u32, u32, Vec<Vec4>)>,
}

impl Source {
    fn new(width: u32, height: u32, rgba: &[u8]) -> Self {
        let first: Vec<Vec4> = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| Vec4::from_array(std::array::from_fn(|c| f32::from(p[c]) / 255.0)))
            .collect();
        let mut levels = vec![(width, height, first)];
        while let Some(&(w, h, ref last)) = levels.last()
            && (w > 1 || h > 1)
        {
            let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
            let at = |x: u32, y: u32| last[(y.min(h - 1) * w + x.min(w - 1)) as usize];
            let next = (0..nw * nh)
                .map(|i| {
                    let (x, y) = (i % nw * 2, i / nw * 2);
                    (at(x, y) + at(x + 1, y) + at(x, y + 1) + at(x + 1, y + 1)) / 4.0
                })
                .collect();
            levels.push((nw, nh, next));
        }
        Self { levels }
    }

    /// Mixed between the four nearest pixels of the two nearest levels, repeated past its edges.
    fn at(&self, uv: Vec2, lod: f32) -> Vec4 {
        let lod = lod.clamp(0.0, (self.levels.len() - 1) as f32);
        let low = lod.floor() as usize;
        let high = (low + 1).min(self.levels.len() - 1);
        self.level(low, uv)
            .lerp(self.level(high, uv), lod - low as f32)
    }

    fn level(&self, level: usize, uv: Vec2) -> Vec4 {
        let (width, height, pixels) = &self.levels[level];
        let (w, h) = (*width as f32, *height as f32);
        let (x, y) = (uv.x * w - 0.5, uv.y * h - 0.5);
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let texel = |x: f32, y: f32| {
            let x = (x as i64).rem_euclid(i64::from(*width)) as usize;
            let y = (y as i64).rem_euclid(i64::from(*height)) as usize;
            pixels[y * *width as usize + x]
        };
        let top = texel(x0, y0).lerp(texel(x0 + 1.0, y0), fx);
        let bottom = texel(x0, y0 + 1.0).lerp(texel(x0 + 1.0, y0 + 1.0), fx);
        top.lerp(bottom, fy)
    }
}

/// A picture of a material, how it lies on the metres, its channel, and the level that has a pixel
/// for each texel of the one picture.
type Sampled = (Rc<Source>, Affine2, Channel, f32);

#[derive(Default)]
struct Sources(HashMap<PathBuf, Option<Rc<Source>>>);

impl Sources {
    fn of(&mut self, model: &Model, map: Option<&Map>, density: f32) -> Option<Sampled> {
        let map = map?;
        let TextureSource::File(path) = &model.textures[map.texture].source else {
            panic!("a script names its pictures by their files");
        };
        let source = self.0.entry(path.clone()).or_insert_with(|| {
            let bytes = fs::read(path).ok()?;
            let header = pictures::header(&bytes, false).ok()?;
            let rgba = pictures::decode(&bytes, &header).ok()?;
            Some(Rc::new(Source::new(header.width, header.height, &rgba)))
        });
        let source = source.clone()?;
        let (w, h, _) = &source.levels[0];
        let per_metre = map.uv_transform.matrix2.x_axis.length() * *w.max(h) as f32;
        let lod = (per_metre / density).max(1.0).log2();
        Some((source, map.uv_transform, map.channel, lod))
    }
}

fn linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn channel(v: Vec4, channel: Channel) -> f32 {
    match channel {
        Channel::Rgb | Channel::Red => v.x,
        Channel::Green => v.y,
        Channel::Blue => v.z,
        Channel::Alpha => v.w,
    }
}

/// What a material is at a place in metres: the colour in sRGB with its opacity, the normal, and
/// occlusion, roughness and metal.
struct Painter {
    material: Material,
    color: Option<Sampled>,
    normal: Option<Sampled>,
    roughness: Option<Sampled>,
    metallic: Option<Sampled>,
}

impl Painter {
    fn new(model: &Model, material: Option<usize>, sources: &mut Sources, density: f32) -> Self {
        let material = material.map_or_else(Material::default, |at| model.materials[at].clone());
        Self {
            color: sources.of(model, material.base_color_map.as_ref(), density),
            normal: sources.of(model, material.normal_map.as_ref(), density),
            roughness: sources.of(model, material.roughness_map.as_ref(), density),
            metallic: sources.of(model, material.metallic_map.as_ref(), density),
            material,
        }
    }

    fn at(&self, metres: Vec2) -> [[u8; 4]; 3] {
        let m = &self.material;
        let sample = |map: &Option<Sampled>| {
            map.as_ref().map(|(source, place, channel, lod)| {
                (source.at(place.transform_point2(metres), *lod), *channel)
            })
        };
        let mut colour = m.base_color.extend(m.opacity);
        if let Some((texel, _)) = sample(&self.color) {
            colour *= Vec4::new(linear(texel.x), linear(texel.y), linear(texel.z), texel.w);
        }
        let normal = sample(&self.normal).map_or(Vec4::new(0.5, 0.5, 1.0, 1.0), |(t, _)| t);
        let rough = m.roughness * sample(&self.roughness).map_or(1.0, |(t, c)| channel(t, c));
        let metal = m.metallic * sample(&self.metallic).map_or(1.0, |(t, c)| channel(t, c));
        [
            [
                byte(srgb(colour.x)),
                byte(srgb(colour.y)),
                byte(srgb(colour.z)),
                byte(colour.w),
            ],
            [byte(normal.x), byte(normal.y), byte(normal.z), 255],
            [255, byte(rough), byte(metal), 255],
        ]
    }
}

/// What no island has takes the mean of what is near, from nearer and nearer, so that no level of a
/// card mixes an island with a colour that is not of the model.
fn fill(rgba: &mut [u8], w: usize, h: usize, painted: &[bool]) {
    let mut levels: Vec<(usize, usize, Vec<Vec4>, Vec<bool>)> = Vec::new();
    let first = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| Vec4::from_array(std::array::from_fn(|c| f32::from(p[c]))))
        .collect();
    levels.push((w, h, first, painted.to_vec()));
    while let Some((lw, lh, colours, known)) = levels.last()
        && (*lw > 1 || *lh > 1)
    {
        let (nw, nh) = ((lw / 2).max(1), (lh / 2).max(1));
        let mut next = vec![Vec4::ZERO; nw * nh];
        let mut has = vec![false; nw * nh];
        for y in 0..nh {
            for x in 0..nw {
                let (mut sum, mut count) = (Vec4::ZERO, 0.0);
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (sx, sy) = ((x * 2 + dx).min(lw - 1), (y * 2 + dy).min(lh - 1));
                    if known[sy * lw + sx] {
                        sum += colours[sy * lw + sx];
                        count += 1.0;
                    }
                }
                if count > 0.0 {
                    next[y * nw + x] = sum / count;
                    has[y * nw + x] = true;
                }
            }
        }
        levels.push((nw, nh, next, has));
    }
    for level in (0..levels.len() - 1).rev() {
        let (upper, lower) = levels.split_at_mut(level + 1);
        let (lw, lh, colours, known) = &mut upper[level];
        let (nw, nh, coarse, _) = &lower[0];
        for y in 0..*lh {
            for x in 0..*lw {
                if !known[y * *lw + x] {
                    colours[y * *lw + x] = coarse[(y / 2).min(nh - 1) * nw + (x / 2).min(nw - 1)];
                    known[y * *lw + x] = true;
                }
            }
        }
    }
    for (pixel, colour) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(&levels[0].2) {
        for c in 0..4 {
            pixel[c] = colour[c].round() as u8;
        }
    }
}

/// The colour, the normals, and occlusion, roughness and metal in one picture each.
struct Painted {
    width: u32,
    height: u32,
    pictures: [Vec<u8>; 3],
    /// Texels whose middle is on a triangle.
    used: usize,
}

fn paint(runs: &[(&Model, Vec<Island>)], laid: &Laid, density: f32) -> Painted {
    let (w, h) = (laid.width as usize, laid.height as usize);
    let mut pictures: [Vec<u8>; 3] = std::array::from_fn(|_| vec![0; w * h * 4]);
    let mut sources = Sources::default();
    let mut painted = vec![false; w * h];
    for &(r, i) in &laid.owners {
        let (model, islands) = &runs[r];
        let island = &islands[i];
        let material = model.meshes[island.mesh].surfaces[island.surface].material;
        let painter = Painter::new(model, material, &mut sources, density);
        let rect = laid.rects[r][i];
        let spot = laid.places[r][i];
        // Every texel of the rectangle, its margin too, is the material at its metres: the margin is
        // what comes next on the surface, and the picture is the same for whatever shape covers it.
        for y in 0..rect.size.1 {
            for x in 0..rect.size.0 {
                let metres = Vec2::new(
                    (rect.origin.0 + x) as f32 + 0.5,
                    (rect.origin.1 + y) as f32 + 0.5,
                ) / density;
                let texels = painter.at(metres);
                let at = (spot.1 + y) as usize * w + (spot.0 + x) as usize;
                painted[at] = true;
                let at = at * 4;
                for (picture, texel) in pictures.iter_mut().zip(texels) {
                    picture[at..at + 4].copy_from_slice(&texel);
                }
            }
        }
    }
    for picture in &mut pictures {
        fill(picture, w, h, &painted);
    }
    let mut covered = vec![false; w * h];
    for (r, (model, islands)) in runs.iter().enumerate() {
        for (i, island) in islands.iter().enumerate() {
            let surface = &model.meshes[island.mesh].surfaces[island.surface];
            let shift = shift(laid.rects[r][i], laid.places[r][i]);
            for &t in &island.triangles {
                let corners = surface.triangles[t as usize]
                    .map(|c| surface.uv_sets[0][c as usize] * density + shift);
                near(corners, 0.0, |x, y, _, _| {
                    if (0..w as i32).contains(&x) && (0..h as i32).contains(&y) {
                        covered[y as usize * w + x as usize] = true;
                    }
                });
            }
        }
    }
    Painted {
        width: laid.width,
        height: laid.height,
        pictures,
        used: covered.iter().filter(|&&c| c).count(),
    }
}

/// From texels of the metres to texels of the picture.
fn shift(rect: Rect, place: (i32, i32)) -> Vec2 {
    Vec2::new(
        (place.0 - rect.origin.0) as f32,
        (place.1 - rect.origin.1) as f32,
    )
}

/// Each texel whose middle is within `reach` of a triangle in texels: how far it is (0 on it), and
/// the weights of the corners at the nearest place.
fn near(t: [Vec2; 3], reach: f32, mut each: impl FnMut(i32, i32, f32, [f32; 3])) {
    let low = t[0].min(t[1]).min(t[2]) - reach;
    let high = t[0].max(t[1]).max(t[2]) + reach;
    let (v0, v1) = (t[1] - t[0], t[2] - t[0]);
    let (d00, d01, d11) = (v0.dot(v0), v0.dot(v1), v1.dot(v1));
    let denominator = d00 * d11 - d01 * d01;
    for y in (low.y - 0.5).floor() as i32..=(high.y - 0.5).ceil() as i32 {
        for x in (low.x - 0.5).floor() as i32..=(high.x - 0.5).ceil() as i32 {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            if denominator.abs() > 1e-12 {
                let v2 = p - t[0];
                let (d20, d21) = (v2.dot(v0), v2.dot(v1));
                let b = (d11 * d20 - d01 * d21) / denominator;
                let c = (d00 * d21 - d01 * d20) / denominator;
                let a = 1.0 - b - c;
                if a >= 0.0 && b >= 0.0 && c >= 0.0 {
                    each(x, y, 0.0, [a, b, c]);
                    continue;
                }
            }
            if reach <= 0.0 {
                continue;
            }
            let mut best = (f32::MAX, [0.0; 3]);
            for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                let along = t[j] - t[i];
                let long = along.length_squared().max(1e-12);
                let s = ((p - t[i]).dot(along) / long).clamp(0.0, 1.0);
                let away = p.distance(t[i] + along * s);
                if away < best.0 {
                    let mut weights = [0.0; 3];
                    weights[i] = 1.0 - s;
                    weights[j] = s;
                    best = (away, weights);
                }
            }
            if best.0 <= reach {
                each(x, y, best.0, best.1);
            }
        }
    }
}

/// The distances of the islands of each part, one byte for the edge and one for the hollow, and how
/// many texels two of its triangles both cover.
struct Far {
    part: usize,
    mesh: usize,
    rect: Rect,
    texels: Vec<u8>,
    twice: usize,
}

fn distances(model: &Model, islands: &[Island], masks: &Masks, density: f32) -> Vec<Far> {
    let reach = masks.reach();
    let mut found = Vec::new();
    for (p, part) in model.parts.iter().enumerate() {
        let Some(mesh) = part.mesh else { continue };
        for island in islands {
            if island.mesh != mesh {
                continue;
            }
            let Some(first) = masks.first_face(p, island.surface) else {
                continue;
            };
            let surface = &model.meshes[mesh].surfaces[island.surface];
            let rect = Rect::of(island.low, island.high, density);
            let (w, h) = (rect.size.0 as usize, rect.size.1 as usize);
            let mut best = vec![f32::MAX; w * h];
            let mut texels = vec![255; w * h * 2];
            let mut twice = 0;
            let shift = shift(rect, (0, 0));
            for &t in &island.triangles {
                let corners = surface.triangles[t as usize];
                let flat = corners.map(|c| surface.uv_sets[0][c as usize] * density + shift);
                let places =
                    corners.map(|c| part.world.transform_point3(surface.positions[c as usize]));
                near(flat, MARGIN as f32 * 1.5, |x, y, away, weights| {
                    if !(0..w as i32).contains(&x) || !(0..h as i32).contains(&y) {
                        return;
                    }
                    let at = y as usize * w + x as usize;
                    if away == 0.0 && best[at] == 0.0 {
                        twice += 1;
                    }
                    if away < best[at] {
                        best[at] = away;
                        let place: Vec3 = places[0] * weights[0]
                            + places[1] * weights[1]
                            + places[2] * weights[2];
                        let [edge, hollow] = masks.away(first + t as usize, place, weights);
                        texels[at * 2] = byte(edge / reach);
                        texels[at * 2 + 1] = byte(hollow / reach);
                    }
                });
            }
            found.push(Far {
                part: p,
                mesh,
                rect,
                texels,
                twice,
            });
        }
    }
    found
}

fn png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = ::png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(::png::ColorType::Rgba);
    encoder.set_depth(::png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(rgba).unwrap();
    writer.finish().unwrap();
    bytes
}

/// The model of a run with the picture: one material for what is opaque, and one for each other way
/// of being seen through.
fn baked(
    model: &Model,
    islands: &[Island],
    laid: &Laid,
    r: usize,
    density: f32,
    textures: &[Texture],
) -> Model {
    let mut baked = model.clone();
    baked.textures = textures.to_vec();
    let map = |texture, channel| Map {
        texture,
        channel,
        uv_set: 0,
        uv_transform: Affine2::IDENTITY,
        wrap: [Wrap::Clamp; 2],
    };
    let mut materials: Vec<Material> = Vec::new();
    let mut of_kind: HashMap<String, usize> = HashMap::new();
    let mut kind_of = |material: Option<usize>| {
        let transparency =
            material.map_or(Transparency::Opaque, |at| model.materials[at].transparency);
        let key = format!("{transparency:?}");
        *of_kind.entry(key.clone()).or_insert_with(|| {
            materials.push(Material {
                name: format!("one picture ({key})"),
                rank: 1,
                base_color: Vec3::ONE,
                base_color_map: Some(map(0, Channel::Rgb)),
                opacity_map: (transparency != Transparency::Opaque).then(|| map(0, Channel::Alpha)),
                transparency,
                normal_map: Some(map(1, Channel::Rgb)),
                roughness: 1.0,
                roughness_map: Some(map(2, Channel::Green)),
                metallic: 1.0,
                metallic_map: Some(map(2, Channel::Blue)),
                ..Material::default()
            });
            materials.len() - 1
        })
    };
    let size = Vec2::new(laid.width as f32, laid.height as f32);
    for (m, mesh) in baked.meshes.iter_mut().enumerate() {
        for (s, surface) in mesh.surfaces.iter_mut().enumerate() {
            let metres = surface.uv_sets[0].clone();
            let mut atlas = vec![Vec2::ZERO; metres.len()];
            for (i, island) in islands.iter().enumerate() {
                if (island.mesh, island.surface) != (m, s) {
                    continue;
                }
                let shift = shift(laid.rects[r][i], laid.places[r][i]);
                for &v in &island.vertices {
                    atlas[v as usize] = (metres[v as usize] * density + shift) / size;
                }
            }
            surface.uv_sets = vec![atlas, metres];
            surface.material = Some(kind_of(surface.material));
        }
    }
    baked.materials = materials;
    baked
}

fn write(path: &Path, picture: &Picture) {
    fs::write(path, png(picture.width, picture.height, &picture.rgba)).unwrap();
}

/// The bytes the process held at most, from the kernel.
fn most_held() -> u64 {
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = status.lines().find(|l| l.starts_with("VmHWM:"));
    let kib = line.and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok());
    kib.unwrap_or(0) * 1024
}

/// One script and the settings that share its picture. The first one is drawn.
struct Trial {
    name: &'static str,
    runs: Vec<Run>,
    /// Others to draw with the shared picture, by their rank in `runs`.
    drawn: Vec<usize>,
}

fn trials() -> (Vec<Trial>, tempfile::TempDir) {
    let root = root();
    let demo = root.join("assets/demo");
    let docs = root.join("docs/scripts");
    let crate_folder = tempfile::tempdir().unwrap();
    fs::copy(
        root.join("crates/kassets-render/tests/images/one_picture/crate.luau"),
        crate_folder.path().join("crate.luau"),
    )
    .unwrap();
    fs::create_dir_all(crate_folder.path().join("textures")).unwrap();
    for file in fs::read_dir(demo.join("textures")).unwrap() {
        let file = file.unwrap();
        fs::copy(
            file.path(),
            crate_folder.path().join("textures").join(file.file_name()),
        )
        .unwrap();
    }
    let chair = |typed: &[(&str, &str)]| run(&demo, "chair.luau", typed);
    let shelf = |typed: &[(&str, &str)]| run(&docs, "shelf.luau", typed);
    let corner = |typed: &[(&str, &str)]| run(&demo, "corner/corner.luau", typed);
    let crated = |typed: &[(&str, &str)]| run(crate_folder.path(), "crate.luau", typed);
    let trials = vec![
        Trial {
            name: "chair",
            runs: vec![
                chair(&[]),
                chair(&[("arms", "false")]),
                chair(&[("base", "legs")]),
                chair(&[("width", "0.6")]),
                chair(&[("lean", "20"), ("back_height", "0.7")]),
            ],
            drawn: vec![2],
        },
        Trial {
            name: "crate",
            runs: vec![crated(&[]), crated(&[("state", "broken")])],
            drawn: vec![1],
        },
        Trial {
            name: "shelf",
            runs: vec![
                shelf(&[]),
                shelf(&[("boards", "6")]),
                shelf(&[("width", "1.0")]),
                shelf(&[("height", "2.0")]),
            ],
            drawn: vec![],
        },
        Trial {
            name: "corner",
            runs: vec![
                corner(&[]),
                corner(&[("seed", "2")]),
                corner(&[("lamp", "false")]),
            ],
            drawn: vec![],
        },
    ];
    (trials, crate_folder)
}

fn seconds(d: Duration) -> String {
    format!("{:.3} s", d.as_secs_f64())
}

#[test]
#[ignore = "a trial: it runs only when it is asked for"]
fn one_picture_trial() {
    let out = out();
    let mut said = String::new();
    let mut say = |line: String| {
        println!("{line}");
        said.push_str(&line);
        said.push('\n');
    };
    let (trials, _crate_folder) = trials();
    for trial in &trials {
        let name = trial.name;
        let start = Instant::now();
        let runs: Vec<(&Model, Vec<Island>)> = trial
            .runs
            .iter()
            .map(|run| (&run.model, islands(&run.model)))
            .collect();
        let took_islands = start.elapsed();
        let triangles: usize = trial
            .runs
            .iter()
            .map(|run| run.model.triangle_count())
            .sum();
        let count: usize = runs.iter().map(|(_, i)| i.len()).sum();
        say(format!(
            "## {name}: {} settings, {triangles} triangles, {count} islands, found in {}",
            runs.len(),
            seconds(took_islands)
        ));
        for (run, (_, islands)) in trial.runs.iter().zip(&runs) {
            let area: f32 = islands
                .iter()
                .map(|i| (i.high - i.low).x * (i.high - i.low).y)
                .sum();
            say(format!(
                "- {}: {} triangles, {} islands, {area:.3} m² of their boxes",
                run.label,
                run.model.triangle_count(),
                islands.len()
            ));
        }

        // The distances, for each setting, at a quarter of the density of the middle one.
        let mut far_all: Vec<Far> = Vec::new();
        let mut far_runs = Vec::new();
        let start = Instant::now();
        let mut took_masks = Duration::ZERO;
        let far_density = 256.0 / COARSER;
        for (r, (model, islands)) in runs.iter().enumerate() {
            let begun = Instant::now();
            let masks = Masks::new(model, &|| true).unwrap();
            took_masks += begun.elapsed();
            for far in distances(model, islands, &masks, far_density) {
                far_runs.push(r);
                far_all.push(far);
            }
        }
        let took_far = start.elapsed() - took_masks;
        let mut owner: HashMap<((i32, i32), &[u8]), usize> = HashMap::new();
        let mut owners = Vec::new();
        for (at, far) in far_all.iter().enumerate() {
            owner
                .entry((far.rect.size, &far.texels[..]))
                .or_insert_with(|| {
                    owners.push(at);
                    at
                });
        }
        let twice: usize = far_all.iter().map(|f| f.twice).sum();
        // A mesh that parts share is written once for each list of distances that its parts have.
        let mut lists: HashMap<(usize, usize), HashMap<usize, Vec<usize>>> = HashMap::new();
        for (at, far) in far_all.iter().enumerate() {
            let list = lists.entry((far_runs[at], far.mesh)).or_default();
            list.entry(far.part)
                .or_default()
                .push(owner[&(far.rect.size, &far.texels[..])]);
        }
        let meshes: usize = lists.len();
        let written: usize = lists
            .values()
            .map(|parts| {
                let mut distinct: Vec<&Vec<usize>> = parts.values().collect();
                distinct.sort();
                distinct.dedup();
                distinct.len()
            })
            .sum();
        let sizes: Vec<(i32, i32)> = owners.iter().map(|&at| far_all[at].rect.size).collect();
        match pack(&sizes) {
            Some((spots, width, height)) => {
                let (w, h) = (width as usize, height as usize);
                let mut rgba = vec![0; w * h * 4];
                for (o, &at) in owners.iter().enumerate() {
                    let far = &far_all[at];
                    let (sx, sy) = spots[o];
                    for y in 0..far.rect.size.1 {
                        for x in 0..far.rect.size.0 {
                            let from = (y * far.rect.size.0 + x) as usize * 2;
                            let to = ((sy + y) as usize * w + (sx + x) as usize) * 4;
                            rgba[to] = far.texels[from];
                            rgba[to + 1] = far.texels[from + 1];
                            rgba[to + 3] = 255;
                        }
                    }
                }
                fs::write(
                    out.join(format!("{name}-distances.png")),
                    png(width, height, &rgba),
                )
                .unwrap();
                say(format!(
                    "- distances at {far_density} texels/m: {} islands of parts, {} with texels of their own, \
                     {width} x {height}; edges and hollows in {}, the picture in {}; {twice} texels covered twice \
                     in one island; {meshes} meshes of the settings are written {written} times",
                    far_all.len(),
                    owners.len(),
                    seconds(took_masks),
                    seconds(took_far),
                ));
            }
            None => say(format!("- distances: more than {LONGEST} on a side")),
        }

        for density in [128.0, 256.0, 512.0] {
            let held = most_held();
            let start = Instant::now();
            let Some(laid) = lay(&runs, density) else {
                say(format!(
                    "- {density} texels/m: more than {LONGEST} on a side"
                ));
                continue;
            };
            let took_lay = start.elapsed();
            let start = Instant::now();
            let painted = paint(&runs, &laid, density);
            let took_paint = start.elapsed();
            let total = f64::from(painted.width) * f64::from(painted.height);
            let rect_area: i64 = laid
                .owners
                .iter()
                .map(|&(r, i)| laid.rects[r][i].area())
                .sum();
            // Each setting alone, as if it had a picture of its own.
            let alone: Vec<String> = runs
                .iter()
                .map(|run| {
                    let one = lay(std::slice::from_ref(run), density).unwrap();
                    format!("{} x {}", one.width, one.height)
                })
                .collect();
            let turned = {
                let sizes: Vec<(i32, i32)> = laid
                    .owners
                    .iter()
                    .map(|&(r, i)| {
                        let (a, b) = laid.rects[r][i].size;
                        (a.max(b), a.min(b))
                    })
                    .collect();
                pack(&sizes).map_or("none".to_owned(), |(_, w, h)| format!("{w} x {h}"))
            };
            say(format!("  with islands turned to lie: {turned}"));
            say(format!(
                "- {density} texels/m: {} x {}, {:.1} % of it on a triangle, {:.1} % in islands; {} islands, \
                 {} the same as one before, {} inside one before, {} with texels of their own; laid in {}, \
                 painted in {}; {:.1} MB of pictures, the process held {:.1} MB more at most; each alone: {}",
                painted.width,
                painted.height,
                100.0 * painted.used as f64 / total,
                100.0 * rect_area as f64 / total,
                count,
                laid.same,
                laid.inside,
                laid.owners.len(),
                seconds(took_lay),
                seconds(took_paint),
                3.0 * total * 4.0 / 1e6,
                (most_held().saturating_sub(held)) as f64 / 1e6,
                alone.join(", "),
            ));
            let file = |what: &str| format!("{name}-{density}-{what}");
            let textures: Vec<Texture> = painted
                .pictures
                .iter()
                .zip(["colour", "normal", "orm"])
                .map(|(rgba, what)| {
                    let bytes = png(painted.width, painted.height, rgba);
                    fs::write(out.join(file(what)).with_extension("png"), &bytes).unwrap();
                    Texture {
                        name: what.to_owned(),
                        source: TextureSource::Embedded(bytes),
                        found: None,
                    }
                })
                .collect();

            for &r in std::iter::once(&0).chain(&trial.drawn) {
                let run = &trial.runs[r];
                let limits = Limits::default();
                let today = Prepared::new(&run.folder, &run.model, &limits);
                let model = baked(&run.model, &runs[r].1, &laid, r, density, &textures);
                let one = Prepared::new(&run.folder, &model, &limits);
                if !one.findings.is_empty() {
                    say(format!("  findings of the one picture: {:?}", one.findings));
                }
                for side in [384, 96] {
                    let request = three_quarters(today.bounds, side, side);
                    let (a, b) = (draw(&today, &request), draw(&one, &request));
                    let difference = Difference::between(&a, &b).unwrap();
                    let total = side * side;
                    say(format!(
                        "  {} at {side} px: {difference}; {:.2} % of the pixels changed",
                        run.label,
                        100.0 * difference.changed as f64 / f64::from(total)
                    ));
                    let stem = format!("{name}-{density}-{r}-{side}");
                    write(&out.join(format!("{stem}-today.png")), &a);
                    write(&out.join(format!("{stem}-one.png")), &b);
                    write(
                        &out.join(format!("{stem}-difference.png")),
                        &compare::map(&a, &b),
                    );
                }
            }
        }
    }
    fs::write(out.join("figures.md"), said).unwrap();
}
