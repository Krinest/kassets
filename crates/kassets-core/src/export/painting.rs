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

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{BufReader, Cursor};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::LazyLock;
use std::time::UNIX_EPOCH;

use glam::{Affine2, DVec2, Vec2, Vec3};
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ColorType, DynamicImage, ExtendedColorType, ImageBuffer, ImageEncoder, ImageFormat};
use sha2::{Digest, Sha256};

use super::one::{Drawn, Pictures};
use super::pictures::{decoded, measured};
use crate::distances::Distances;
use crate::folder::read_at_most;
use crate::layout::{self, Island, Layout, Picture, Place, Signed, Signs, Texels};
use crate::model::{Channel, Map, Material, Model, Surface, TextureSource, Wrap};
use crate::report::quoted;
use crate::{Limits, has_extension, pictures as headers};

/// What a texel holds at the worst moment, in bytes. While it is painted: its colour and opacity, its
/// normal, its occlusion, roughness, metal and number (11), whether it is painted (1), and the levels
/// that fill one of them, a third of 5, or, when a material is seen through, the nearest texel painted
/// of each (4) once those levels are let go. Then the PNG files are made one after the other, the
/// occlusion, roughness and metal first, and what each is made from is let go once it is made: at the
/// worst, the colour and the normals (4 + 3), their own file made (4) and that of the occlusion,
/// roughness and metal (4), each file an eighth larger than what it is made from when nothing in it
/// compresses, by estimate. The pictures of the materials are counted apart, as they are read.
const BYTES_BY_TEXEL: u64 = 16;

/// Said when the export is stopped.
const NOT_WANTED: &str = "it is not wanted any more";

/// Why the image of a sign is not painted: it is not the size it had when the script ran.
const CHANGED: &str = "it changed since the script laid it";

/// The normal that bends nothing.
const FLAT: [f32; 3] = [0.5, 0.5, 1.0];

/// A run of a script that shares the picture: its model, its islands among those of the picture, the
/// numbers that its materials give the engine, by their keys, and the images that its signs lay.
#[derive(Clone, Debug)]
pub struct Run<'a> {
    pub model: &'a Model,
    pub islands: Range<usize>,
    pub numbers: &'a BTreeMap<String, f32>,
    pub signs: &'a Signs,
}

/// The pictures of one material, row after row from the top.
#[derive(Clone, Debug, PartialEq)]
pub struct Painted {
    pub width: u32,
    pub height: u32,
    /// sRGB, and the opacity, linear: 1 where nothing is seen through.
    pub colour: Vec<[u8; 4]>,
    /// Whether a material is seen through or cut out: the picture of the colour has an alpha then.
    pub has_alpha: bool,
    /// As glTF reads them.
    pub normals: Vec<[u8; 3]>,
    /// Occlusion, roughness and metal, linear, and the number for the engine. None in place of the
    /// numbers when no material has one: the picture has no alpha then.
    pub orm: Vec<[u8; 4]>,
    pub has_numbers: bool,
    /// How the materials that are painted are drawn, each once, in the order they are written.
    pub drawn: Vec<Drawn>,
    /// What the pictures do not hold as the model does, one sentence each.
    pub lost: Vec<String>,
}

/// What the materials of the runs of a script paint, by their keys, in the order they come. Two
/// materials of one key that paint otherwise, a tint, a picture or a number for the engine, never
/// share texels: their islands are told apart by [`Island::painted`].
#[derive(Clone, Debug, Default)]
pub struct Contents(BTreeMap<String, Vec<[u8; 32]>>);

impl Contents {
    /// Tells the islands of one run, `islands`, which of the materials of their key they are painted
    /// from. `numbers` are those that its materials give the engine, by their keys, and `signs` the
    /// images they lay: a sign is painted from its image and from what it lies on.
    pub fn tell(
        &mut self,
        model: &Model,
        islands: &mut [Island],
        numbers: &BTreeMap<String, f32>,
        signs: &Signs,
    ) {
        let mut known: HashMap<Option<usize>, u32> = HashMap::new();
        for island in islands {
            let surface = &model.meshes[island.mesh].surfaces[island.surface];
            let key = &island.material;
            let painted = *known.entry(surface.material).or_insert_with(|| {
                let material = super::material_of(model, surface.material);
                let mut content = content(model, material, numbers.get(key).copied());
                if let Some(signed) = surface.material.and_then(|at| signs.get(&at)) {
                    let under = super::material_of(model, signed.under);
                    let number = numbers.get(&under.key()).copied();
                    let mut both = Sha256::new();
                    both.update(content);
                    both.update(self::content(model, under, number));
                    content.copy_from_slice(&both.finalize());
                }
                let all = self.0.entry(key.clone()).or_default();
                let rank = all.iter().position(|it| *it == content);
                let rank = rank.unwrap_or_else(|| {
                    all.push(content);
                    all.len() - 1
                });
                rank as u32
            });
            island.painted = painted;
        }
    }
}

/// What is painted from a material, as one number: what a [`Painter`] reads of it, who each of its
/// pictures is, the path of a file or the bytes of one held in memory, its number for the engine, and
/// how it is drawn.
fn content(model: &Model, material: &Material, number: Option<f32>) -> [u8; 32] {
    let mut said = Sha256::new();
    let (drawn, threshold) = match Drawn::of(material) {
        Drawn::Opaque => (0, 0.0),
        Drawn::SeenThrough => (1, 0.0),
        Drawn::CutOut(threshold) => (2, threshold),
    };
    let numbers = [
        material.base_color.x,
        material.base_color.y,
        material.base_color.z,
        material.roughness,
        material.metallic,
        material.occlusion_strength,
        material.normal_scale,
        number.unwrap_or(1.0),
        material.opacity,
        threshold,
    ];
    for number in numbers {
        said.update(number.to_bits().to_le_bytes());
    }
    said.update([u8::from(number.is_some()), drawn]);
    let maps = [
        &material.base_color_map,
        &material.normal_map,
        &material.roughness_map,
        &material.metallic_map,
        &material.occlusion_map,
        &material.opacity_map,
    ];
    for map in maps {
        let Some(map) = map else {
            said.update([0]);
            continue;
        };
        let wrap = |wrap: Wrap| match wrap {
            Wrap::Repeat => 0,
            Wrap::Clamp => 1,
            Wrap::Mirror => 2,
        };
        let channel = match map.channel {
            Channel::Rgb => 0,
            Channel::Red => 1,
            Channel::Green => 2,
            Channel::Blue => 3,
            Channel::Alpha => 4,
        };
        said.update([1, channel, wrap(map.wrap[0]), wrap(map.wrap[1])]);
        for number in map.uv_transform.to_cols_array() {
            said.update(number.to_bits().to_le_bytes());
        }
        let mut text = |kind: u8, bytes: &[u8]| {
            said.update([kind]);
            said.update((bytes.len() as u64).to_le_bytes());
            said.update(bytes);
        };
        match model.textures.get(map.texture).map(|it| &it.source) {
            Some(TextureSource::File(path)) => text(1, path.as_os_str().as_encoded_bytes()),
            Some(TextureSource::Embedded(bytes)) => {
                text(2, Sha256::digest(bytes.as_slice()).as_slice())
            }
            Some(TextureSource::Missing(name)) => text(3, name.as_bytes()),
            None => text(4, &[][..]),
        }
    }
    let mut number = [0; 32];
    number.copy_from_slice(&said.finalize());
    number
}

/// Paints the rectangles of a picture that is laid, from the materials of the runs. The memory is
/// counted before anything is made: the pictures, then each picture of a material as it is read. One
/// that does not fit any more refuses it all, with its name.
pub fn paint(
    runs: &[Run],
    picture: &Picture,
    limits: &Limits,
    still_wanted: &dyn Fn() -> bool,
) -> Result<Painted, String> {
    let layout = picture.layout.as_ref().map_err(ToString::to_string)?;
    let (width, height) = (layout.width as usize, layout.height as usize);
    let texels = width as u64 * height as u64;
    // And a byte for each row of each file.
    let needed = texels
        .saturating_mul(BYTES_BY_TEXEL)
        .saturating_add(u64::from(layout.height) * 4);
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
        pyramids: HashMap::new(),
        lost: Vec::new(),
        still_wanted,
    };
    let mut painted = Painted {
        width: layout.width,
        height: layout.height,
        colour: vec![[0; 4]; width * height],
        has_alpha: false,
        normals: vec![[0; 3]; width * height],
        orm: vec![[0; 4]; width * height],
        has_numbers: false,
        drawn: Vec::new(),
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
    let mut painters: HashMap<(String, u32, u64), Rc<Painter>> = HashMap::new();
    let mut glowing = Vec::new();
    for (rank, at) in firsts.into_values() {
        let island: &Island = &picture.islands[at];
        let place = &layout.places[at];
        let run = &runs[rank];
        let material = island_material(run.model, island);
        if let Texels::ByPixel(by_pixel) = island.texels {
            let surface = &run.model.meshes[island.mesh].surfaces[island.surface];
            let signed = surface.material.and_then(|at| run.signs.get(&at));
            // Only the faces of a sign are laid in pixels.
            let signed = signed.ok_or_else(|| "a sign is not known".to_owned())?;
            let sign = Sign {
                run,
                island,
                place,
                signed,
                by_pixel,
            };
            let has_number = sign.paint(&mut painted, &mut known, layout, &mut sources)?;
            painted.has_numbers |= has_number;
            // It hides what is under it.
            if !painted.drawn.contains(&Drawn::Opaque) {
                painted.drawn.push(Drawn::Opaque);
            }
            continue;
        }
        let key = (
            island.material.clone(),
            island.painted,
            place.by_metre.to_bits(),
        );
        let painter = match painters.get(&key) {
            Some(painter) => Rc::clone(painter),
            None => {
                let number = run.numbers.get(&island.material).copied();
                let painter =
                    Painter::new(run.model, material, number, place.by_metre, &mut sources)?;
                let painter = Rc::new(painter);
                painters.insert(key, Rc::clone(&painter));
                painter
            }
        };
        painted.has_numbers |= painter.number.is_some();
        let drawn = Drawn::of(material);
        painted.has_alpha |= drawn != Drawn::Opaque;
        if !painted.drawn.contains(&drawn) {
            painted.drawn.push(drawn);
        }
        if material.emissive != Vec3::ZERO && !glowing.contains(&material.name) {
            glowing.push(material.name.clone());
        }
        let moved = DVec2::new(place.moved[0] as f64, place.moved[1] as f64);
        let [x0, y0] = place.at.map(|it| it as usize);
        let [wide, tall] = place.size.map(|it| it as usize);
        for y in y0..(y0 + tall).min(height) {
            if !still_wanted() {
                return Err(NOT_WANTED.to_owned());
            }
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
    // The pictures of the materials are let go before the filling.
    drop(painters);
    let lost = std::mem::take(&mut sources.lost);
    drop(sources);
    for name in glowing {
        painted.lost.push(format!(
            "the light that the material {} gives off is not in one picture",
            quoted(&name)
        ));
    }
    fill(&mut painted.colour, width, height, &known, still_wanted)?;
    if painted.has_alpha {
        nearest_alpha(&mut painted.colour, width, height, &known, still_wanted)?;
    }
    fill(&mut painted.normals, width, height, &known, still_wanted)?;
    fill(&mut painted.orm, width, height, &known, still_wanted)?;
    painted.lost.extend(lost);
    painted.drawn.sort_by(Drawn::order);
    Ok(painted)
}

impl Painted {
    /// The pictures as PNG files, with those of the distances: red the edge, green the hollow. Each is
    /// let go as soon as its file is made.
    pub fn into_pictures(
        self,
        distances: &Distances,
        still_wanted: &dyn Fn() -> bool,
    ) -> Result<Pictures, String> {
        let Self {
            width,
            height,
            colour,
            has_alpha,
            normals,
            orm,
            has_numbers,
            drawn,
            ..
        } = self;
        let wanted = || match still_wanted() {
            true => Ok(()),
            false => Err(NOT_WANTED.to_owned()),
        };
        // Four channels, or the first three of them alone.
        let made = |pixels: Vec<[u8; 4]>, has_fourth: bool| match has_fourth {
            true => png(width, height, pixels.into_flattened(), 4),
            false => {
                let three: Vec<u8> = pixels.iter().flat_map(|it| [it[0], it[1], it[2]]).collect();
                drop(pixels);
                png(width, height, three, 3)
            }
        };
        wanted()?;
        let orm = made(orm, has_numbers)?;
        wanted()?;
        let colour = made(colour, has_alpha)?;
        wanted()?;
        let normals = png(width, height, normals.into_flattened(), 3)?;
        wanted()?;
        let far = distances
            .texels
            .iter()
            .flat_map(|[edge, hollow]| [*edge, *hollow, 0]);
        Ok(Pictures {
            colour,
            normals,
            orm,
            distances: png(distances.width, distances.height, far.collect(), 3)?,
            drawn,
        })
    }
}

fn png(width: u32, height: u32, bytes: Vec<u8>, channels: usize) -> Result<Vec<u8>, String> {
    let wrong = || "a picture could not be made".to_owned();
    // At its worst, as it is counted: what does not compress, an eighth more, and a byte a row.
    let mut written = Vec::with_capacity(bytes.len() + bytes.len() / 8 + height as usize + 1024);
    let picture = match channels {
        3 => {
            DynamicImage::ImageRgb8(ImageBuffer::from_raw(width, height, bytes).ok_or_else(wrong)?)
        }
        _ => {
            DynamicImage::ImageRgba8(ImageBuffer::from_raw(width, height, bytes).ok_or_else(wrong)?)
        }
    };
    let made = picture.write_to(&mut Cursor::new(&mut written), ImageFormat::Png);
    made.map_err(|_| wrong())?;
    Ok(written)
}

/// A sign to paint: its image, a texel to a pixel, over the material it lies on, which shows where the
/// image is seen through and is its margin. What is under it is read at the metres of the surface
/// there: its relief, roughness and metal are those of the surface.
struct Sign<'a> {
    run: &'a Run<'a>,
    island: &'a Island,
    place: &'a Place,
    signed: &'a Signed,
    by_pixel: f64,
}

impl Sign<'_> {
    /// Whether what is under it has a number for the engine.
    fn paint(
        &self,
        painted: &mut Painted,
        known: &mut [bool],
        layout: &Layout,
        sources: &mut Sources,
    ) -> Result<bool, String> {
        let model = self.run.model;
        let surface = &model.meshes[self.island.mesh].surfaces[self.island.surface];
        let metres = Metres::of(self.island, surface);
        // The texels by metre of the surface under it, for the level its pictures are read at.
        let by_metre = match self.by_pixel / metres.per_pixel() {
            by_metre if by_metre.is_finite() && by_metre > 0.0 => by_metre,
            _ => self.by_pixel,
        };
        let under = super::material_of(model, self.signed.under);
        let number = self.run.numbers.get(&under.key()).copied();
        let mut painter = Painter::new(model, under, number, by_metre, sources)?;
        // Its texels are along the image, where those of the surface are along the metres.
        painter.turn = metres.turn();
        let sign = island_material(model, self.island);
        let image = match &sign.base_color_map {
            // Its first level alone: a texel of a halved sign is the mean of its pixels.
            Some(map) => {
                let pixels = Some(self.signed.pixels);
                sources.read(model, map, true, f64::INFINITY, pixels)?
            }
            None => None,
        };
        let moved = DVec2::new(self.place.moved[0] as f64, self.place.moved[1] as f64);
        let (width, height) = (layout.width as usize, layout.height as usize);
        let [x0, y0] = self.place.at.map(|it| it as usize);
        let [wide, tall] = self.place.size.map(|it| it as usize);
        for y in y0..(y0 + tall).min(height) {
            if !(sources.still_wanted)() {
                return Err(NOT_WANTED.to_owned());
            }
            for x in x0..(x0 + wide).min(width) {
                let middle = DVec2::new(x as f64 + 0.5, y as f64 + 0.5);
                // Its middle on the image, in pixels: out of it is the margin.
                let pixel = (middle - moved) / self.by_pixel;
                let (under, normal, orm) = painter.at(metres.at(pixel));
                let colour = match &image {
                    Some(read) => over(read, pixel, under, self.by_pixel),
                    None => [under[0], under[1], under[2], u8::MAX],
                };
                let at = y * width + x;
                painted.colour[at] = colour;
                painted.normals[at] = normal;
                painted.orm[at] = orm;
                known[at] = true;
            }
        }
        Ok(painter.number.is_some())
    }
}

/// The image over what is under it, at the middle of a texel on the image, in pixels. A pixel for a
/// texel, it is the pixel as the file has it where it is opaque, and what is under where it is not
/// there at all. A texel of a halved sign is the mean, in light, of the pixels it holds, each over
/// what is under it: a clear pixel gives nothing of the colour it hides. Out of the image, it is
/// what is under.
fn over(read: &Read, middle: DVec2, under: [u8; 4], by_pixel: f64) -> [u8; 4] {
    let none = [under[0], under[1], under[2], u8::MAX];
    let decoded = &read.decoded;
    let (wide, high) = (i64::from(decoded.width), i64::from(decoded.height));
    // The pixels on a side of the texel: a power of two.
    let side = libm::round(1.0 / by_pixel).max(1.0);
    let first = (middle - DVec2::splat(side / 2.0)).floor();
    let side = side as i64;
    let [x0, y0] = [first.x as i64, first.y as i64];
    if x0 >= wide || y0 >= high || x0 + side <= 0 || y0 + side <= 0 {
        return none;
    }
    if side == 1 {
        match read.raw(x0 as usize, y0 as usize) {
            [red, green, blue, 255] => return [red, green, blue, 255],
            [_, _, _, 0] => return none,
            _ => {}
        }
    }
    let below = [0, 1, 2].map(|at| LIGHT[usize::from(under[at])]);
    let mut sum = [0.0_f32; 3];
    for y in y0..y0 + side {
        for x in x0..x0 + side {
            let is_in = (0..wide).contains(&x) && (0..high).contains(&y);
            let light = match is_in {
                true => decoded.pixel(x as usize, y as usize, true),
                false => [0.0; 4],
            };
            let alpha = light[3].clamp(0.0, 1.0);
            for (sum, (light, below)) in sum.iter_mut().zip(light.into_iter().zip(below)) {
                *sum += light * alpha + below * (1.0 - alpha);
            }
        }
    }
    let count = (side * side) as f32;
    let [red, green, blue] = sum.map(|sum| srgb(sum / count));
    [red, green, blue, u8::MAX]
}

/// A sign of a model whose script asks for one picture, to be drawn over what is under it: see
/// [`signs_to_draw`].
#[derive(Clone, Debug)]
pub struct ToDraw {
    /// The material of the sign.
    pub material: usize,
    /// What it is painted from, as one number: its image and what is under it, their files as they
    /// are now, and its place in metres when what is under it has a picture of its colour. Two of
    /// one number are the same picture.
    pub key: [u8; 32],
    island: Island,
}

/// The signs of a model whose script asks for one picture, `asked`, that show what is under them:
/// what is drawn of the script before it is exported. A material that several signs share is
/// painted over what is under the first of them. One whose image has no alpha hides all that is
/// under it, and is not there: only the beginning of its image is read.
pub fn signs_to_draw(model: &Model, signs: &Signs, asked: layout::Asked) -> Vec<ToDraw> {
    let mut tried = Vec::new();
    let mut found = Vec::new();
    for island in layout::islands(model, asked, signs) {
        let surface = &model.meshes[island.mesh].surfaces[island.surface];
        let Some(material) = surface.material else {
            continue;
        };
        let Some(signed) = signs.get(&material) else {
            continue;
        };
        if tried.contains(&material) || !matches!(island.texels, Texels::ByPixel(_)) {
            continue;
        }
        tried.push(material);
        let header = File::open(&signed.image).map_err(|error| error.to_string());
        let header = header.and_then(|file| headers::header_in(BufReader::new(file), false));
        if !header.is_ok_and(|header| header.alpha) {
            continue;
        }
        let mut said = Sha256::new();
        let under = super::material_of(model, signed.under);
        for material in [island_material(model, &island), under] {
            said.update(content(model, material, None));
            stamps(model, material, &mut said);
        }
        // What is under a sign is the same wherever it lies, but for a picture of its colour.
        if under.base_color_map.is_some() {
            let metres = Metres::of(&island, surface);
            for place in [metres.from, metres.at, metres.across, metres.down] {
                said.update(place.x.to_bits().to_le_bytes());
                said.update(place.y.to_bits().to_le_bytes());
            }
        }
        said.update(signed.pixels[0].to_le_bytes());
        said.update(signed.pixels[1].to_le_bytes());
        let mut key = [0; 32];
        key.copy_from_slice(&said.finalize());
        found.push(ToDraw {
            material,
            key,
            island,
        });
    }
    found
}

/// The image of a sign over what is under it, a pixel each, as [`paint`] lays a sign that is not
/// halved: a PNG of the size of its image, opaque, made to be read soon. None when its image or what
/// is under it is not read: it is drawn as the script made it.
pub fn sign_drawn(model: &Model, signs: &Signs, sign: &ToDraw, limits: &Limits) -> Option<Vec<u8>> {
    let signed = signs.get(&sign.material)?;
    let still_wanted = || true;
    let mut sources = Sources {
        limits,
        left: limits.memory,
        decoded: HashMap::new(),
        pyramids: HashMap::new(),
        lost: Vec::new(),
        still_wanted: &still_wanted,
    };
    sign_over(model, &sign.island, signed, &mut sources).ok()?
}

/// The same for all of them, by their materials: see [`signs_to_draw`].
pub fn signs_over(
    model: &Model,
    signs: &Signs,
    asked: layout::Asked,
    limits: &Limits,
) -> Vec<(usize, Vec<u8>)> {
    let to_draw = signs_to_draw(model, signs, asked);
    let drawn = to_draw.iter().filter_map(|sign| {
        let png = sign_drawn(model, signs, sign, limits)?;
        Some((sign.material, png))
    });
    drawn.collect()
}

/// When the files of the pictures of a material were last written, and their sizes.
fn stamps(model: &Model, material: &Material, said: &mut Sha256) {
    let maps = [
        &material.base_color_map,
        &material.normal_map,
        &material.roughness_map,
        &material.metallic_map,
        &material.occlusion_map,
        &material.opacity_map,
    ];
    for map in maps.into_iter().flatten() {
        let source = model.textures.get(map.texture).map(|it| &it.source);
        let Some(TextureSource::File(path)) = source else {
            continue;
        };
        let found = std::fs::metadata(path).ok();
        let size = found.as_ref().map_or(0, std::fs::Metadata::len);
        let written = found.and_then(|it| it.modified().ok());
        let written = written.and_then(|it| it.duration_since(UNIX_EPOCH).ok());
        said.update(size.to_le_bytes());
        said.update(written.map_or(0, |it| it.as_nanos()).to_le_bytes());
    }
}

/// The image of the sign of `island` over what is under it, as [`Sign::paint`] paints it a pixel for a
/// texel. None when its image is not read.
fn sign_over(
    model: &Model,
    island: &Island,
    signed: &Signed,
    sources: &mut Sources,
) -> Result<Option<Vec<u8>>, String> {
    let surface = &model.meshes[island.mesh].surfaces[island.surface];
    let metres = Metres::of(island, surface);
    let by_metre = match 1.0 / metres.per_pixel() {
        by_metre if by_metre.is_finite() && by_metre > 0.0 => by_metre,
        _ => 1.0,
    };
    // Its colour alone is drawn: the pictures of the rest are not read.
    let under = Material {
        normal_map: None,
        roughness_map: None,
        metallic_map: None,
        occlusion_map: None,
        ..super::material_of(model, signed.under).clone()
    };
    let painter = Painter::new(model, &under, None, by_metre, sources)?;
    let Some(map) = &island_material(model, island).base_color_map else {
        return Ok(None);
    };
    let Some(image) = sources.read(model, map, true, f64::INFINITY, Some(signed.pixels))? else {
        return Ok(None);
    };
    let [width, height] = signed.pixels;
    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for y in 0..height {
        for x in 0..width {
            let middle = DVec2::new(f64::from(x) + 0.5, f64::from(y) + 0.5);
            // What is under an opaque pixel is not looked at.
            let under = match image.raw(x as usize, y as usize) {
                [_, _, _, 255] => [0; 4],
                _ => painter.at(metres.at(middle)).0,
            };
            let [red, green, blue, _] = over(&image, middle, under, 1.0);
            rgb.extend([red, green, blue]);
        }
    }
    // Read once, soon after: it is made fast rather than small.
    let mut written = Vec::new();
    let encoder =
        PngEncoder::new_with_quality(&mut written, CompressionType::Fast, FilterType::NoFilter);
    let made = encoder.write_image(&rgb, width, height, ExtendedColorType::Rgb8);
    made.map_err(|_| "a picture could not be made".to_owned())?;
    Ok(Some(written))
}

/// Where a place of the image of a sign is on the surface, in metres: as on its largest triangle, which
/// holds for all on a flat face and round a shape that is as wide everywhere.
struct Metres {
    from: DVec2,
    at: DVec2,
    across: DVec2,
    down: DVec2,
}

impl Metres {
    fn of(island: &Island, surface: &Surface) -> Self {
        let metres = &surface.uv_sets[0];
        let mut best: Option<(f64, Self)> = None;
        for &t in &island.triangles {
            let corners = surface.triangles[t as usize];
            let [a, b, c] = corners.map(|at| island.spot(surface, at).as_dvec2());
            let [ma, mb, mc] = corners.map(|at| metres[at as usize].as_dvec2());
            let (one, other) = (b - a, c - a);
            let whole = one.perp_dot(other);
            let largest = best.as_ref().map_or(0.0, |it| it.0);
            if whole.is_nan() || whole.abs() <= largest {
                continue;
            }
            // A pixel along the image, then down it, on the triangle.
            let across = DVec2::new(other.y, -one.y) / whole;
            let down = DVec2::new(-other.x, one.x) / whole;
            let metres = Self {
                from: a,
                at: ma,
                across: (mb - ma) * across.x + (mc - ma) * across.y,
                down: (mb - ma) * down.x + (mc - ma) * down.y,
            };
            best = Some((whole.abs(), metres));
        }
        let first = island
            .triangles
            .first()
            .map(|&t| surface.triangles[t as usize][0]);
        best.map_or_else(
            || Self {
                from: DVec2::ZERO,
                at: first.map_or(DVec2::ZERO, |at| metres[at as usize].as_dvec2()),
                across: DVec2::ZERO,
                down: DVec2::ZERO,
            },
            |(_, metres)| metres,
        )
    }

    fn at(&self, pixel: DVec2) -> Vec2 {
        let from = pixel - self.from;
        (self.at + self.across * from.x + self.down * from.y).as_vec2()
    }

    /// The metres that a pixel is long, along the image.
    fn per_pixel(&self) -> f64 {
        self.across.length()
    }

    /// Which ways the image goes across and down, in metres, each of one length. None when one of them
    /// has none.
    fn turn(&self) -> Option<[Vec2; 2]> {
        let [across, down] = [self.across, self.down].map(|it| it.normalize_or_zero().as_vec2());
        (across != Vec2::ZERO && down != Vec2::ZERO).then_some([across, down])
    }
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
    /// 1 for a material that nothing is seen through.
    opacity: f32,
    opacity_map: Option<Read>,
    colour_map: Option<Read>,
    normal_map: Option<Read>,
    roughness_map: Option<Read>,
    metallic_map: Option<Read>,
    occlusion_map: Option<Read>,
    /// For a sign, which ways its image goes across and down in metres: its normals are turned from the
    /// metres to the image. None for any other island, whose texels are along the metres.
    turn: Option<[Vec2; 2]>,
}

/// A picture of a material, read at the level that has about one pixel for each texel: between the
/// two nearest, as a graphics card reads them.
struct Read {
    decoded: Rc<Decoded>,
    /// The levels above the first, when one is read.
    above: Option<Rc<[Level]>>,
    level: f64,
    is_colour: bool,
    place: Affine2,
    channel: Channel,
    wrap: [Wrap; 2],
}

impl Read {
    fn at(&self, metres: Vec2) -> [f32; 4] {
        let uv = self.place.transform_point2(metres);
        let lower = libm::floor(self.level);
        let first = self.level_at(lower as usize, uv);
        let between = (self.level - lower) as f32;
        if between == 0.0 {
            return first;
        }
        mix(first, self.level_at(lower as usize + 1, uv), between)
    }

    /// The first level is read from the pixels as they were decoded.
    fn level_at(&self, level: usize, uv: Vec2) -> [f32; 4] {
        let above = self.above.as_deref().unwrap_or_default();
        match level
            .checked_sub(1)
            .and_then(|at| above.get(at).or(above.last()))
        {
            Some(level) => level.at(uv, self.wrap),
            None => {
                let decoded = &self.decoded;
                let (width, height) = (decoded.width as usize, decoded.height as usize);
                let pixel = |x, y| decoded.pixel(x, y, self.is_colour);
                bilinear(width, height, uv, self.wrap, pixel)
            }
        }
    }

    /// The bytes of a pixel of the first level, as the file has them.
    fn raw(&self, x: usize, y: usize) -> [u8; 4] {
        let decoded = &self.decoded;
        let x = x.min(decoded.width as usize - 1);
        let y = y.min(decoded.height as usize - 1);
        let at = (y * decoded.width as usize + x) * 4;
        [0, 1, 2, 3].map(|it| decoded.rgba[at + it])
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
        material: &Material,
        number: Option<f32>,
        by_metre: f64,
        sources: &mut Sources,
    ) -> Result<Self, String> {
        let mut read = |map: &Option<Map>, is_colour: bool| match map {
            Some(map) => sources.read(model, map, is_colour, by_metre, None),
            None => Ok(None),
        };
        let is_opaque = Drawn::of(material) == Drawn::Opaque;
        let opacity_map = match is_opaque {
            true => &None,
            false => &material.opacity_map,
        };
        Ok(Self {
            colour: material.base_color,
            roughness: material.roughness,
            metallic: material.metallic,
            occlusion: material.occlusion_strength,
            normal_scale: material.normal_scale,
            number,
            opacity: if is_opaque { 1.0 } else { material.opacity },
            // Read as the colour is, whose alpha stays linear: the two share their levels.
            opacity_map: read(opacity_map, true)?,
            colour_map: read(&material.base_color_map, true)?,
            normal_map: read(&material.normal_map, false)?,
            roughness_map: read(&material.roughness_map, false)?,
            metallic_map: read(&material.metallic_map, false)?,
            occlusion_map: read(&material.occlusion_map, false)?,
            turn: None,
        })
    }

    /// The colour and the opacity, the normal, and occlusion, roughness, metal and the number, as
    /// bytes.
    fn at(&self, metres: Vec2) -> ([u8; 4], [u8; 3], [u8; 4]) {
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
                let mut bent = [x, y].map(|value| (value * 2.0 - 1.0) * self.normal_scale);
                if let Some([across, down]) = self.turn {
                    // Along the metres, which go down the picture as the image does: green is up.
                    let along = Vec2::new(bent[0], -bent[1]);
                    bent = [along.dot(across), -along.dot(down)];
                }
                let [x, y] = bent.map(|value| value * 0.5 + 0.5);
                [x, y, z]
            }
            None => FLAT,
        };
        let times = |read: &Option<Read>| read.as_ref().map_or(1.0, |read| read.one(metres));
        let occlusion = 1.0 + self.occlusion * (times(&self.occlusion_map) - 1.0);
        let roughness = self.roughness * times(&self.roughness_map);
        let metallic = self.metallic * times(&self.metallic_map);
        let number = self.number.unwrap_or(1.0);
        let opacity = self.opacity * times(&self.opacity_map);
        let [red, green, blue] = colour.map(srgb);
        (
            [red, green, blue, byte(opacity)],
            normal.map(byte),
            [occlusion, roughness, metallic, number].map(byte),
        )
    }
}

/// Who a picture of a material is: a file, or the bytes of one held by the model of a run.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Identity {
    File(PathBuf),
    Held([u8; 32]),
}

/// A picture of a material, as it was decoded: 4 bytes a pixel.
struct Decoded {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl Decoded {
    /// Red, green, blue and alpha, linear, from 0 to 1. A colour is made linear before it is mixed:
    /// light is added, not its bytes.
    fn pixel(&self, x: usize, y: usize, is_colour: bool) -> [f32; 4] {
        let at = (y * self.width as usize + x) * 4;
        let light = |byte: u8| match is_colour {
            true => LIGHT[usize::from(byte)],
            false => f32::from(byte) / 255.0,
        };
        let [red, green, blue, alpha] = [0, 1, 2, 3].map(|it| self.rgba[at + it]);
        [
            light(red),
            light(green),
            light(blue),
            f32::from(alpha) / 255.0,
        ]
    }
}

/// The pictures of the materials, each decoded once, and the levels above its first made once for
/// each way it is read, whatever the patterns it is read at.
struct Sources<'a> {
    limits: &'a Limits,
    /// The memory they may still take.
    left: u64,
    /// None for one that cannot be read, which is said.
    decoded: HashMap<Identity, Option<Rc<Decoded>>>,
    /// By the picture, and whether it is read as a colour.
    pyramids: HashMap<(Identity, bool), Rc<[Level]>>,
    lost: Vec<String>,
    still_wanted: &'a dyn Fn() -> bool,
}

impl Sources<'_> {
    /// None for a picture that is missing or that cannot be read, which is said. An error refuses the
    /// export: the picture does not fit in the memory, or it is not wanted any more. The image of a sign
    /// is not painted when it has not its `pixels` any more, which are looked at before it is decoded.
    fn read(
        &mut self,
        model: &Model,
        map: &Map,
        is_colour: bool,
        by_metre: f64,
        pixels: Option<[u32; 2]>,
    ) -> Result<Option<Read>, String> {
        let Some(texture) = model.textures.get(map.texture) else {
            return Ok(None);
        };
        let identity = match &texture.source {
            TextureSource::File(path) => Identity::File(path.clone()),
            TextureSource::Embedded(bytes) => {
                let mut number = [0; 32];
                number.copy_from_slice(&Sha256::digest(bytes.as_slice()));
                Identity::Held(number)
            }
            TextureSource::Missing(_) => {
                self.say(&texture.name, "it is missing");
                return Ok(None);
            }
        };
        let decoded = match self.decoded.get(&identity) {
            Some(Some(known)) => Rc::clone(known),
            Some(None) => return Ok(None),
            None => {
                let read = match self.decode(&texture.source, &texture.name, pixels)? {
                    Ok(read) => Some(Rc::new(read)),
                    Err(why) => {
                        self.say(&texture.name, &why);
                        None
                    }
                };
                self.decoded.insert(identity.clone(), read.clone());
                let Some(read) = read else {
                    return Ok(None);
                };
                read
            }
        };
        // Decoded already for a material.
        if pixels.is_some_and(|pixels| pixels != [decoded.width, decoded.height]) {
            self.say(&texture.name, CHANGED);
            return Ok(None);
        }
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
        let above = match level > 0.0 {
            true => Some(self.pyramid(identity, &decoded, is_colour, &texture.name)?),
            false => None,
        };
        Ok(Some(Read {
            decoded,
            above,
            level,
            is_colour,
            place: map.uv_transform,
            channel: map.channel,
            wrap: map.wrap,
        }))
    }

    /// Within the memory that is left, which it takes. The outer error refuses the export: the picture
    /// does not fit. The inner one says why it cannot be read.
    fn decode(
        &mut self,
        source: &TextureSource,
        name: &str,
        pixels: Option<[u32; 2]>,
    ) -> Result<Result<Decoded, String>, String> {
        let (bytes, is_tga) = match source {
            TextureSource::File(path) => match read_at_most(path, self.limits.file) {
                Ok(bytes) => (Cow::Owned(bytes), has_extension(path, "tga")),
                Err(error) => return Ok(Err(error.to_string())),
            },
            TextureSource::Embedded(bytes) => (
                Cow::Borrowed(bytes.as_slice()),
                has_extension(Path::new(name), "tga"),
            ),
            TextureSource::Missing(_) => return Ok(Err("it is missing".to_owned())),
        };
        let (width, height, given, colours) = match measured(&bytes, is_tga) {
            Ok(measured) => measured,
            Err(why) => return Ok(Err(why)),
        };
        if pixels.is_some_and(|pixels| pixels != [width, height]) {
            return Ok(Err(CHANGED.to_owned()));
        }
        let rgba = u64::from(width) * u64::from(height) * 4;
        // At the worst moment: the file read, what its decoder gives, and its pixels as they are kept.
        let file = match &bytes {
            Cow::Owned(bytes) => bytes.len() as u64,
            Cow::Borrowed(_) => 0,
        };
        let kept = if colours == ColorType::Rgba8 { 0 } else { rgba };
        if file.saturating_add(given).saturating_add(kept) > self.left {
            return Err(too_large(name));
        }
        let picture = match decoded(&bytes, is_tga, None, self.left) {
            Ok(picture) => picture,
            Err(why) => return Ok(Err(why)),
        };
        drop(bytes);
        let picture = picture.into_rgba8();
        self.left = self.left.saturating_sub(rgba);
        let (width, height) = picture.dimensions();
        Ok(Ok(Decoded {
            width,
            height,
            rgba: picture.into_raw(),
        }))
    }

    /// The levels above the first, each half the one before, down to one pixel: counted before they
    /// are made.
    fn pyramid(
        &mut self,
        identity: Identity,
        decoded: &Decoded,
        is_colour: bool,
        name: &str,
    ) -> Result<Rc<[Level]>, String> {
        let key = (identity, is_colour);
        if let Some(known) = self.pyramids.get(&key) {
            return Ok(Rc::clone(known));
        }
        let (mut width, mut height) = (decoded.width as usize, decoded.height as usize);
        let mut needed = 0_u64;
        while width > 1 || height > 1 {
            (width, height) = ((width / 2).max(1), (height / 2).max(1));
            needed = needed.saturating_add((width * height * size_of::<[f32; 4]>()) as u64);
        }
        self.left = self
            .left
            .checked_sub(needed)
            .ok_or_else(|| too_large(name))?;
        let (width, height) = (decoded.width as usize, decoded.height as usize);
        let mut levels: Vec<Level> = Vec::new();
        loop {
            if !(self.still_wanted)() {
                return Err(NOT_WANTED.to_owned());
            }
            let next = match levels.last() {
                Some(last) if last.width > 1 || last.height > 1 => last.half(),
                Some(_) => break,
                None if width > 1 || height > 1 => {
                    half(width, height, |x, y| decoded.pixel(x, y, is_colour))
                }
                None => break,
            };
            levels.push(next);
        }
        let levels: Rc<[Level]> = levels.into();
        self.pyramids.insert(key, Rc::clone(&levels));
        Ok(levels)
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

/// Why the export is refused for a picture of a material.
fn too_large(name: &str) -> String {
    format!(
        "the picture {} does not fit in the memory that is left to paint one picture",
        quoted(name)
    )
}

/// One level of a picture: red, green, blue and alpha, linear, from 0 to 1.
struct Level {
    width: usize,
    height: usize,
    pixels: Vec<[f32; 4]>,
}

impl Level {
    fn half(&self) -> Self {
        half(self.width, self.height, |x, y| {
            self.pixels[y * self.width + x]
        })
    }

    fn at(&self, uv: Vec2, wrap: [Wrap; 2]) -> [f32; 4] {
        let pixel = |x, y| self.pixels[y * self.width + x];
        bilinear(self.width, self.height, uv, wrap, pixel)
    }
}

/// The level above one of these pixels: each the mean of four.
fn half(width: usize, height: usize, pixel: impl Fn(usize, usize) -> [f32; 4]) -> Level {
    let (half_width, half_height) = ((width / 2).max(1), (height / 2).max(1));
    let mut pixels = Vec::with_capacity(half_width * half_height);
    for y in 0..half_height {
        for x in 0..half_width {
            let mut sum = [0.0_f32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (from_x, from_y) = ((x * 2 + dx).min(width - 1), (y * 2 + dy).min(height - 1));
                for (sum, value) in sum.iter_mut().zip(pixel(from_x, from_y)) {
                    *sum += value;
                }
            }
            pixels.push(sum.map(|sum| sum / 4.0));
        }
    }
    Level {
        width: half_width,
        height: half_height,
        pixels,
    }
}

/// Mixed between the four nearest pixels.
fn bilinear(
    width: usize,
    height: usize,
    uv: Vec2,
    wrap: [Wrap; 2],
    pixel: impl Fn(usize, usize) -> [f32; 4],
) -> [f32; 4] {
    let x = f64::from(uv.x) * width as f64 - 0.5;
    let y = f64::from(uv.y) * height as f64 - 0.5;
    let (left, top) = (libm::floor(x), libm::floor(y));
    let (across, down) = ((x - left) as f32, (y - top) as f32);
    let (left, top) = (left as i64, top as i64);
    let at = |x: i64, y: i64| pixel(wrapped(x, width, wrap[0]), wrapped(y, height, wrap[1]));
    let upper = mix(at(left, top), at(left + 1, top), across);
    let lower = mix(at(left, top + 1), at(left + 1, top + 1), across);
    mix(upper, lower, down)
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
fn fill<const N: usize>(
    pixels: &mut [[u8; N]],
    width: usize,
    height: usize,
    known: &[bool],
    still_wanted: &dyn Fn() -> bool,
) -> Result<(), String> {
    let wanted = || match still_wanted() {
        true => Ok(()),
        false => Err(NOT_WANTED.to_owned()),
    };
    // The levels above the first, each half the one before.
    let mut levels: Vec<Filling<N>> = Vec::new();
    let (mut wide, mut tall) = (width, height);
    while wide > 1 || tall > 1 {
        wanted()?;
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
        wanted()?;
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
    Ok(())
}

/// What no island has takes the opacity of the nearest texel painted. Filled as the colour is, from
/// cells of a power of two, a texel beside glass would mix it with the opaque islands of a larger cell,
/// and a card would read glass made opaque from afar, or the reverse. Found in two passes over the
/// picture, each texel from its neighbours: the same on every machine. Between two islands about as far,
/// it may be the one a little farther.
fn nearest_alpha(
    colour: &mut [[u8; 4]],
    width: usize,
    height: usize,
    known: &[bool],
    still_wanted: &dyn Fn() -> bool,
) -> Result<(), String> {
    const NONE: u32 = u32::MAX;
    let mut nearest: Vec<u32> = (0..width * height)
        .map(|at| if known[at] { at as u32 } else { NONE })
        .collect();
    let far = |at: usize, from: u32| {
        let from = from as usize;
        let dx = (at % width).abs_diff(from % width) as u64;
        let dy = (at / width).abs_diff(from / width) as u64;
        dx * dx + dy * dy
    };
    let look = |nearest: &mut [u32], at: usize, x: usize, y: usize, [dx, dy]: [isize; 2]| {
        let (Some(x), Some(y)) = (x.checked_add_signed(dx), y.checked_add_signed(dy)) else {
            return;
        };
        if x >= width || y >= height {
            return;
        }
        let from = nearest[y * width + x];
        let here = nearest[at];
        if from != NONE && (here == NONE || (far(at, from), from) < (far(at, here), here)) {
            nearest[at] = from;
        }
    };
    let wanted = || match still_wanted() {
        true => Ok(()),
        false => Err(NOT_WANTED.to_owned()),
    };
    for y in 0..height {
        wanted()?;
        for x in (0..width).filter(|x| !known[y * width + x]) {
            for step in [[-1, 0], [-1, -1], [0, -1], [1, -1]] {
                look(&mut nearest, y * width + x, x, y, step);
            }
        }
    }
    for y in (0..height).rev() {
        wanted()?;
        for x in (0..width).rev().filter(|x| !known[y * width + x]) {
            for step in [[1, 0], [1, 1], [0, 1], [-1, 1]] {
                look(&mut nearest, y * width + x, x, y, step);
            }
        }
    }
    for at in (0..width * height).filter(|&at| !known[at]) {
        if nearest[at] != NONE {
            colour[at][3] = colour[nearest[at] as usize][3];
        }
    }
    Ok(())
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
