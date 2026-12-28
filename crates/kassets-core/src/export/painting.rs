//! The pictures of a model in one picture, painted on the processor: see `docs/one-picture.md`. A
//! texel is its material at its metres, read at the level of its pictures that has about one pixel for
//! it. What no island has is filled from the nearest ones.
//!
//! # The same bytes
//!
//! Nothing is painted by a graphics card, and nothing in the order of a thread or of the memory: each
//! rectangle is painted by the first island that lies in it, the islands in their order. What is not
//! an addition or a product of two numbers, the light of a colour and a level, is found by `libm`,
//! which gives the same bits on every machine.

use std::collections::{BTreeMap, HashMap};
use std::io::Cursor;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::LazyLock;

use glam::{Affine2, DVec2, Vec2, Vec3};
use image::{DynamicImage, ImageBuffer, ImageFormat};

use super::one::Pictures;
use super::pictures::decoded;
use crate::distances::Distances;
use crate::folder::read_at_most;
use crate::layout::{Island, Picture};
use crate::model::{Channel, Map, Material, Model, TextureSource, Wrap};
use crate::report::quoted;
use crate::{Limits, has_extension};

/// What a texel holds while it is painted, in bytes: the three pictures, whether it is painted, and
/// the levels that the filling makes, a third more.
const BYTES_BY_TEXEL: u64 = 16;

/// The normal that bends nothing.
const FLAT: [f32; 3] = [0.5, 0.5, 1.0];

/// A run of a script that shares the picture: its model, and its islands among those of the picture.
#[derive(Clone, Debug)]
pub struct Run<'a> {
    pub model: &'a Model,
    pub islands: Range<usize>,
}

/// The pictures of one material, row after row from the top.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Painted {
    pub width: u32,
    pub height: u32,
    /// sRGB.
    pub colour: Vec<[u8; 3]>,
    /// As glTF reads them.
    pub normals: Vec<[u8; 3]>,
    /// Occlusion, roughness and metal, linear, and the number for the engine. None in place of the
    /// numbers when no material has one: the picture has no alpha then.
    pub orm: Vec<[u8; 4]>,
    pub has_numbers: bool,
    /// What the pictures do not hold as the model does, one sentence each.
    pub lost: Vec<String>,
}

/// Paints the rectangles of a picture that is laid, from the materials of the runs. `numbers` are
/// those that the materials give the engine, by their keys. The memory is counted before anything is
/// made: the pictures, then each picture of a material as it is read.
pub fn paint(
    runs: &[Run],
    picture: &Picture,
    numbers: &BTreeMap<String, f32>,
    limits: &Limits,
    still_wanted: &dyn Fn() -> bool,
) -> Result<Painted, String> {
    let layout = picture.layout.as_ref().map_err(ToString::to_string)?;
    let (width, height) = (layout.width as usize, layout.height as usize);
    let texels = width as u64 * height as u64;
    let needed = texels.saturating_mul(BYTES_BY_TEXEL);
    let left = limits.memory.checked_sub(needed).ok_or_else(|| {
        format!(
            "its pictures of {} x {} texels need more memory than allowed",
            layout.width, layout.height
        )
    })?;
    let mut sources = Sources {
        limits,
        left,
        decoded: HashMap::new(),
        known: HashMap::new(),
        lost: Vec::new(),
    };
    let mut painted = Painted {
        width: layout.width,
        height: layout.height,
        colour: vec![[0; 3]; width * height],
        normals: vec![[0; 3]; width * height],
        orm: vec![[0; 4]; width * height],
        has_numbers: false,
        lost: Vec::new(),
    };
    let mut known = vec![false; width * height];
    // Each rectangle, by its first island: those that lie there are the same texels.
    let mut firsts: BTreeMap<[u32; 2], (usize, usize)> = BTreeMap::new();
    for (rank, run) in runs.iter().enumerate() {
        for at in run.islands.clone() {
            let place = &layout.places[at];
            firsts.entry(place.at).or_insert((rank, at));
        }
    }
    let mut painters: HashMap<(String, u64), Rc<Painter>> = HashMap::new();
    let mut glowing = Vec::new();
    for (rank, at) in firsts.into_values() {
        if !still_wanted() {
            return Err("it is not wanted any more".to_owned());
        }
        let island: &Island = &picture.islands[at];
        let place = &layout.places[at];
        let model = runs[rank].model;
        let material = island_material(model, island);
        let key = (island.material.clone(), place.by_metre.to_bits());
        let painter = match painters.get(&key) {
            Some(painter) => Rc::clone(painter),
            None => {
                let number = numbers.get(&island.material).copied();
                let painter = Rc::new(Painter::new(
                    model,
                    rank,
                    material,
                    number,
                    place.by_metre,
                    &mut sources,
                ));
                painters.insert(key, Rc::clone(&painter));
                painter
            }
        };
        painted.has_numbers |= painter.number.is_some();
        if material.emissive != Vec3::ZERO && !glowing.contains(&material.name) {
            glowing.push(material.name.clone());
        }
        let moved = DVec2::new(place.moved[0] as f64, place.moved[1] as f64);
        let [x0, y0] = place.at.map(|it| it as usize);
        let [wide, tall] = place.size.map(|it| it as usize);
        for y in y0..(y0 + tall).min(height) {
            for x in x0..(x0 + wide).min(width) {
                // Its middle, in metres: the margin is what comes next on the surface.
                let middle = DVec2::new(x as f64 + 0.5, y as f64 + 0.5);
                let metres = ((middle - moved) / place.by_metre).as_vec2();
                let (colour, normal, orm) = painter.at(metres);
                let at = y * width + x;
                painted.colour[at] = colour;
                painted.normals[at] = normal;
                painted.orm[at] = orm;
                known[at] = true;
            }
        }
    }
    for name in glowing {
        painted.lost.push(format!(
            "the light that the material {} gives off is not in one picture",
            quoted(&name)
        ));
    }
    fill(&mut painted.colour, width, height, &known);
    fill(&mut painted.normals, width, height, &known);
    fill(&mut painted.orm, width, height, &known);
    painted.lost.extend(sources.lost);
    Ok(painted)
}

impl Painted {
    /// The pictures as PNG files, with those of the distances: red the edge, green the hollow.
    pub fn pictures(&self, distances: &Distances) -> Result<Pictures, String> {
        let (width, height) = (self.width, self.height);
        let orm = match self.has_numbers {
            true => png(width, height, self.orm.as_flattened().to_vec(), 4)?,
            false => {
                let three = self.orm.iter().flat_map(|[o, r, m, _]| [*o, *r, *m]);
                png(width, height, three.collect(), 3)?
            }
        };
        let far = distances
            .texels
            .iter()
            .flat_map(|[edge, hollow]| [*edge, *hollow, 0]);
        Ok(Pictures {
            colour: png(width, height, self.colour.as_flattened().to_vec(), 3)?,
            normals: png(width, height, self.normals.as_flattened().to_vec(), 3)?,
            orm,
            distances: png(distances.width, distances.height, far.collect(), 3)?,
        })
    }
}

fn png(width: u32, height: u32, bytes: Vec<u8>, channels: usize) -> Result<Vec<u8>, String> {
    let wrong = || "a picture could not be made".to_owned();
    let picture = match channels {
        3 => {
            DynamicImage::ImageRgb8(ImageBuffer::from_raw(width, height, bytes).ok_or_else(wrong)?)
        }
        _ => {
            DynamicImage::ImageRgba8(ImageBuffer::from_raw(width, height, bytes).ok_or_else(wrong)?)
        }
    };
    let mut written = Vec::new();
    let made = picture.write_to(&mut Cursor::new(&mut written), ImageFormat::Png);
    made.map_err(|_| wrong())?;
    Ok(written)
}

/// The material of the surface an island is on: the neutral one when it has none.
fn island_material<'a>(model: &'a Model, island: &Island) -> &'a Material {
    let surface = &model.meshes[island.mesh].surfaces[island.surface];
    super::material_of(model, surface.material)
}

/// What a material is at each place of its metres.
struct Painter {
    colour: Vec3,
    roughness: f32,
    metallic: f32,
    occlusion: f32,
    normal_scale: f32,
    number: Option<f32>,
    colour_map: Option<Read>,
    normal_map: Option<Read>,
    roughness_map: Option<Read>,
    metallic_map: Option<Read>,
    occlusion_map: Option<Read>,
}

/// A picture of a material, at the level that has about one pixel for each texel.
struct Read {
    levels: Rc<Levels>,
    place: Affine2,
    channel: Channel,
    wrap: [Wrap; 2],
}

impl Read {
    fn at(&self, metres: Vec2) -> [f32; 4] {
        self.levels
            .at(self.place.transform_point2(metres), self.wrap)
    }

    /// The one channel it reads.
    fn one(&self, metres: Vec2) -> f32 {
        let value = self.at(metres);
        match self.channel {
            Channel::Rgb | Channel::Red => value[0],
            Channel::Green => value[1],
            Channel::Blue => value[2],
            Channel::Alpha => value[3],
        }
    }
}

impl Painter {
    fn new(
        model: &Model,
        run: usize,
        material: &Material,
        number: Option<f32>,
        by_metre: f64,
        sources: &mut Sources,
    ) -> Self {
        let mut read = |map: &Option<Map>, is_colour: bool| {
            let map = map.as_ref()?;
            sources.read(model, run, map, is_colour, by_metre)
        };
        Self {
            colour: material.base_color,
            roughness: material.roughness,
            metallic: material.metallic,
            occlusion: material.occlusion_strength,
            normal_scale: material.normal_scale,
            number,
            colour_map: read(&material.base_color_map, true),
            normal_map: read(&material.normal_map, false),
            roughness_map: read(&material.roughness_map, false),
            metallic_map: read(&material.metallic_map, false),
            occlusion_map: read(&material.occlusion_map, false),
        }
    }

    /// The colour, the normal, and occlusion, roughness, metal and the number, as bytes.
    fn at(&self, metres: Vec2) -> ([u8; 3], [u8; 3], [u8; 4]) {
        let mut colour = self.colour.to_array();
        if let Some(read) = &self.colour_map {
            let light = match read.channel {
                Channel::Rgb => {
                    let [red, green, blue, _] = read.at(metres);
                    [red, green, blue]
                }
                _ => [read.one(metres); 3],
            };
            for (colour, light) in colour.iter_mut().zip(light) {
                *colour *= light;
            }
        }
        let normal = match &self.normal_map {
            Some(read) => {
                let [x, y, z, _] = read.at(metres);
                // As the material bends them: the picture is copied, its strength is in it.
                let bent = |value: f32| (value * 2.0 - 1.0) * self.normal_scale * 0.5 + 0.5;
                [bent(x), bent(y), z]
            }
            None => FLAT,
        };
        let times = |read: &Option<Read>| read.as_ref().map_or(1.0, |read| read.one(metres));
        let occlusion = 1.0 + self.occlusion * (times(&self.occlusion_map) - 1.0);
        let roughness = self.roughness * times(&self.roughness_map);
        let metallic = self.metallic * times(&self.metallic_map);
        let number = self.number.unwrap_or(1.0);
        (
            colour.map(srgb),
            normal.map(byte),
            [occlusion, roughness, metallic, number].map(byte),
        )
    }
}

/// Who a picture of a material is: a file, or a picture held by the model of a run.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Identity {
    File(PathBuf),
    Held { run: usize, texture: usize },
}

/// A picture of a material, decoded: 4 bytes a pixel.
struct Decoded {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

/// The pictures of the materials, each read once, and its levels once for each that is read.
struct Sources<'a> {
    limits: &'a Limits,
    /// The memory they may still take.
    left: u64,
    /// None for one that cannot be read, which is said.
    decoded: HashMap<Identity, Option<Rc<Decoded>>>,
    /// By the picture, whether it is a colour, and the bits of the level.
    known: HashMap<(Identity, bool, u64), Rc<Levels>>,
    lost: Vec<String>,
}

impl Sources<'_> {
    fn read(
        &mut self,
        model: &Model,
        run: usize,
        map: &Map,
        is_colour: bool,
        by_metre: f64,
    ) -> Option<Read> {
        let texture = model.textures.get(map.texture)?;
        let identity = match &texture.source {
            TextureSource::File(path) => Identity::File(path.clone()),
            TextureSource::Embedded(_) => Identity::Held {
                run,
                texture: map.texture,
            },
            TextureSource::Missing(_) => {
                self.say(&texture.name, "it is missing");
                return None;
            }
        };
        let decoded = match self.decoded.get(&identity) {
            Some(known) => known.clone()?,
            None => {
                let read = self.decode(&texture.source, &texture.name);
                let read = read.map_err(|why| self.say(&texture.name, &why)).ok();
                let read = read.map(Rc::new);
                self.decoded.insert(identity.clone(), read.clone());
                read?
            }
        };
        let (width, height) = (f64::from(decoded.width), f64::from(decoded.height));
        // The pixels of the picture along a metre, each way: the level that has one for each texel.
        let [across, down] = [
            map.uv_transform.matrix2.x_axis,
            map.uv_transform.matrix2.y_axis,
        ];
        let along = |axis: Vec2| {
            let pixels = DVec2::new(f64::from(axis.x) * width, f64::from(axis.y) * height);
            pixels.length()
        };
        let pixels = along(across).max(along(down));
        let last = libm::floor(libm::log2(width.max(height)));
        let level = match pixels / by_metre {
            ratio if ratio > 1.0 => libm::log2(ratio).min(last),
            _ => 0.0,
        };
        let key = (identity, is_colour, level.to_bits());
        let levels = match self.known.get(&key) {
            Some(known) => Rc::clone(known),
            None => {
                // Its first level and the next one are made from the whole picture.
                let first = u64::from(decoded.width) * u64::from(decoded.height) * 16;
                if self.left < first * 2 {
                    self.say(&texture.name, "it needs more memory than allowed");
                    return None;
                }
                let levels = Levels::of(&decoded, is_colour, level);
                self.left -= levels.memory();
                let levels = Rc::new(levels);
                self.known.insert(key, Rc::clone(&levels));
                levels
            }
        };
        Some(Read {
            levels,
            place: map.uv_transform,
            channel: map.channel,
            wrap: map.wrap,
        })
    }

    /// Within the memory that is left, which it takes.
    fn decode(&mut self, source: &TextureSource, name: &str) -> Result<Decoded, String> {
        let (bytes, is_tga) = match source {
            TextureSource::File(path) => {
                let bytes = read_at_most(path, self.limits.file);
                let bytes = bytes.map_err(|error| error.to_string())?;
                (bytes, has_extension(path, "tga"))
            }
            TextureSource::Embedded(bytes) => {
                (bytes.clone(), has_extension(Path::new(name), "tga"))
            }
            TextureSource::Missing(_) => return Err("it is missing".to_owned()),
        };
        let left = self.left.saturating_sub(bytes.len() as u64);
        let picture = decoded(&bytes, is_tga, None, left)?.into_rgba8();
        let (width, height) = picture.dimensions();
        let rgba = picture.into_raw();
        self.left = self.left.saturating_sub(rgba.len() as u64);
        Ok(Decoded {
            width,
            height,
            rgba,
        })
    }

    fn say(&mut self, name: &str, why: &str) {
        let what = format!(
            "the picture {} is not painted in one picture: {why}",
            quoted(name)
        );
        if !self.lost.contains(&what) {
            self.lost.push(what);
        }
    }
}

/// One level of a picture: red, green, blue and alpha, linear, from 0 to 1.
#[derive(Clone)]
struct Level {
    width: usize,
    height: usize,
    pixels: Vec<[f32; 4]>,
}

/// The two levels of a picture that a place is read between, as a graphics card reads them.
struct Levels {
    first: Level,
    next: Level,
    /// How far towards the next one.
    between: f32,
}

impl Levels {
    /// A colour is made linear before its levels are made: light is added, not its bytes.
    fn of(decoded: &Decoded, is_colour: bool, level: f64) -> Self {
        let pixels = decoded.rgba.as_chunks::<4>().0.iter();
        let pixels = pixels.map(|&[red, green, blue, alpha]| {
            let light = |byte: u8| match is_colour {
                true => LIGHT[usize::from(byte)],
                false => f32::from(byte) / 255.0,
            };
            [
                light(red),
                light(green),
                light(blue),
                f32::from(alpha) / 255.0,
            ]
        });
        let mut first = Level {
            width: decoded.width as usize,
            height: decoded.height as usize,
            pixels: pixels.collect(),
        };
        let lower = libm::floor(level);
        for _ in 0..lower as usize {
            first = first.half();
        }
        let between = (level - lower) as f32;
        let next = match between > 0.0 && (first.width > 1 || first.height > 1) {
            true => first.half(),
            false => first.clone(),
        };
        Self {
            first,
            next,
            between,
        }
    }

    fn memory(&self) -> u64 {
        ((self.first.pixels.len() + self.next.pixels.len()) * size_of::<[f32; 4]>()) as u64
    }

    fn at(&self, uv: Vec2, wrap: [Wrap; 2]) -> [f32; 4] {
        let first = self.first.at(uv, wrap);
        if self.between == 0.0 {
            return first;
        }
        mix(first, self.next.at(uv, wrap), self.between)
    }
}

impl Level {
    /// Each pixel the mean of four.
    fn half(&self) -> Self {
        let (width, height) = ((self.width / 2).max(1), (self.height / 2).max(1));
        let mut pixels = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                let mut sum = [0.0_f32; 4];
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (from_x, from_y) = (
                        (x * 2 + dx).min(self.width - 1),
                        (y * 2 + dy).min(self.height - 1),
                    );
                    let pixel = self.pixels[from_y * self.width + from_x];
                    for (sum, value) in sum.iter_mut().zip(pixel) {
                        *sum += value;
                    }
                }
                pixels.push(sum.map(|sum| sum / 4.0));
            }
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    /// Mixed between the four nearest pixels.
    fn at(&self, uv: Vec2, wrap: [Wrap; 2]) -> [f32; 4] {
        let x = f64::from(uv.x) * self.width as f64 - 0.5;
        let y = f64::from(uv.y) * self.height as f64 - 0.5;
        let (left, top) = (libm::floor(x), libm::floor(y));
        let (across, down) = ((x - left) as f32, (y - top) as f32);
        let (left, top) = (left as i64, top as i64);
        let pixel = |x: i64, y: i64| {
            let x = wrapped(x, self.width, wrap[0]);
            let y = wrapped(y, self.height, wrap[1]);
            self.pixels[y * self.width + x]
        };
        let upper = mix(pixel(left, top), pixel(left + 1, top), across);
        let lower = mix(pixel(left, top + 1), pixel(left + 1, top + 1), across);
        mix(upper, lower, down)
    }
}

fn wrapped(at: i64, size: usize, wrap: Wrap) -> usize {
    let size = size as i64;
    let at = match wrap {
        Wrap::Repeat => at.rem_euclid(size),
        Wrap::Clamp => at.clamp(0, size - 1),
        Wrap::Mirror => match at.rem_euclid(size * 2) {
            back if back >= size => size * 2 - 1 - back,
            ahead => ahead,
        },
    };
    at as usize
}

fn mix(a: [f32; 4], b: [f32; 4], towards: f32) -> [f32; 4] {
    std::array::from_fn(|at| a[at] + (b[at] - a[at]) * towards)
}

/// The light of each byte of a colour.
static LIGHT: LazyLock<[f32; 256]> = LazyLock::new(|| {
    std::array::from_fn(|byte| {
        let value = byte as f64 / 255.0;
        let light = match value {
            value if value <= 0.04045 => value / 12.92,
            value => libm::pow((value + 0.055) / 1.055, 2.4),
        };
        light as f32
    })
});

/// The byte of a light.
fn srgb(light: f32) -> u8 {
    let light = f64::from(light.clamp(0.0, 1.0));
    let value = match light {
        light if light <= 0.003_130_8 => light * 12.92,
        light => 1.055 * libm::pow(light, 1.0 / 2.4) - 0.055,
    };
    (value * 255.0).round().clamp(0.0, 255.0) as u8
}

fn byte(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// What no island has takes the mean of the nearest that are painted, from coarser and coarser levels:
/// from afar, a card mixes the islands with colours of the model, and not with black.
fn fill<const N: usize>(pixels: &mut [[u8; N]], width: usize, height: usize, known: &[bool]) {
    // The levels above the first, each half the one before.
    let mut levels: Vec<Filling<N>> = Vec::new();
    let (mut wide, mut tall) = (width, height);
    while wide > 1 || tall > 1 {
        let (below, has_below): (&[[u8; N]], &[bool]) = match levels.last() {
            Some(level) => (&level.values, &level.has),
            None => (&*pixels, known),
        };
        let (next_wide, next_tall) = ((wide / 2).max(1), (tall / 2).max(1));
        let mut next = vec![[0; N]; next_wide * next_tall];
        let mut has = vec![false; next_wide * next_tall];
        for y in 0..next_tall {
            for x in 0..next_wide {
                let (mut sum, mut count) = ([0_u32; N], 0_u32);
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let at = (y * 2 + dy).min(tall - 1) * wide + (x * 2 + dx).min(wide - 1);
                    if has_below[at] {
                        for (sum, value) in sum.iter_mut().zip(below[at]) {
                            *sum += u32::from(value);
                        }
                        count += 1;
                    }
                }
                if count > 0 {
                    next[y * next_wide + x] = sum.map(|sum| ((sum + count / 2) / count) as u8);
                    has[y * next_wide + x] = true;
                }
            }
        }
        levels.push(Filling {
            wide: next_wide,
            tall: next_tall,
            values: next,
            has,
        });
        (wide, tall) = (next_wide, next_tall);
    }
    for at in (0..levels.len().saturating_sub(1)).rev() {
        let (upper, lower) = levels.split_at_mut(at + 1);
        let level = &mut upper[at];
        let coarse = &lower[0];
        for y in 0..level.tall {
            for x in 0..level.wide {
                let at = y * level.wide + x;
                if !level.has[at] {
                    level.values[at] = coarse.at(x, y);
                    level.has[at] = true;
                }
            }
        }
    }
    if let Some(coarse) = levels.first() {
        for y in 0..height {
            for x in 0..width {
                if !known[y * width + x] {
                    pixels[y * width + x] = coarse.at(x, y);
                }
            }
        }
    }
}

/// A level of the filling: its texels, and whether each one has a value yet.
struct Filling<const N: usize> {
    wide: usize,
    tall: usize,
    values: Vec<[u8; N]>,
    has: Vec<bool>,
}

impl<const N: usize> Filling<N> {
    /// What is under a texel of the level below, twice as large.
    fn at(&self, x: usize, y: usize) -> [u8; N] {
        self.values[(y / 2).min(self.tall - 1) * self.wide + (x / 2).min(self.wide - 1)]
    }
}
