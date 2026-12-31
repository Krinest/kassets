//! The pictures of a written model. One that glTF takes as it is keeps its bytes. Another is
//! decoded, and written as a PNG: the values are those Kassets draws with.

use std::collections::HashMap;
use std::fs;
use std::io::Cursor;

use image::{DynamicImage, ImageBuffer, ImageFormat, Rgba};
use sha2::{Digest, Sha256};

use super::WriteError;
use crate::Model;
use crate::model::{Channel, TextureSource};
use crate::report::quoted;

type Rgba16Image = ImageBuffer<Rgba<u16>, Vec<u16>>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    Png,
    Jpeg,
    Webp,
}

impl Format {
    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
        }
    }
}

/// A picture of the file that is written.
pub(crate) struct Image {
    pub name: String,
    pub format: Format,
    pub bytes: Vec<u8>,
}

impl Image {
    /// A name a file may have anywhere, that of another content being another.
    pub fn file_name(&self) -> String {
        let kept = |c: char| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        };
        let name: String = self.name.chars().take(48).map(kept).collect();
        let name = if name.is_empty() { "picture" } else { &name };
        let number = Sha256::digest(&self.bytes);
        let number: String = number.iter().take(6).map(|b| format!("{b:02x}")).collect();
        format!("{name}-{number}.{}", self.format.extension())
    }
}

/// What the channels of a composed picture are multiplied by, from 0 to 1.
#[derive(Clone, Copy)]
pub(crate) struct Times {
    pub by: [f32; 4],
    /// Whether red, green and blue are a colour: it is multiplied as light is.
    pub is_colour: bool,
}

impl Times {
    const ONE: Self = Self {
        by: [1.0; 4],
        is_colour: false,
    };

    /// What each value of a channel becomes. None when it stays.
    fn table(self, channel: usize) -> Option<Vec<u16>> {
        let by = f64::from(self.by[channel]);
        let is_colour = self.is_colour && channel < 3;
        let most = f64::from(u16::MAX);
        let made = |value: u16| {
            let value = f64::from(value) / most;
            // By `libm`: the same bytes on every machine.
            let value = if !is_colour {
                value * by
            } else {
                let light = match value {
                    v if v <= 0.04045 => v / 12.92,
                    v => libm::pow((v + 0.055) / 1.055, 2.4),
                };
                match light * by {
                    v if v <= 0.003_130_8 => v * 12.92,
                    v => 1.055 * libm::pow(v, 1.0 / 2.4) - 0.055,
                }
            };
            (value * most).round() as u16
        };
        (by != 1.0).then(|| (0..=u16::MAX).map(made).collect())
    }
}

/// Where one channel of a composed picture comes from: a channel of a texture of the model, or
/// nothing, which is the whole value.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Source {
    Whole,
    Of { texture: usize, channel: usize },
}

impl Source {
    /// The one channel a map reads. For three, see [`Self::colour`].
    pub fn one(texture: usize, channel: Channel) -> Self {
        let channel = match channel {
            Channel::Rgb | Channel::Red => 0,
            Channel::Green => 1,
            Channel::Blue => 2,
            Channel::Alpha => 3,
        };
        Self::Of { texture, channel }
    }

    /// Red, green and blue of a map of a colour or a direction.
    pub fn colour(texture: usize, channel: Channel) -> [Self; 3] {
        match channel {
            Channel::Rgb => [0, 1, 2].map(|channel| Self::Of { texture, channel }),
            one => [Self::one(texture, one); 3],
        }
    }
}

/// What a picture holds, as far as it matters to copy it.
#[derive(Clone, Copy)]
pub(crate) struct Kind {
    /// Red, green and blue are the same.
    pub grey: bool,
    pub alpha: bool,
}

pub(crate) struct Images<'a> {
    model: &'a Model,
    pub list: Vec<Image>,
    /// By texture of the model: its place in the list, None when it cannot be written.
    copied: HashMap<usize, Option<usize>>,
    /// By their channels, and the bits of what these are multiplied by.
    composed: HashMap<([Source; 4], [u32; 4], bool), usize>,
    /// The bytes of each texture, read once, as glTF takes them.
    loaded: HashMap<usize, Option<(Format, Vec<u8>)>>,
    pub lost: Vec<String>,
}

impl<'a> Images<'a> {
    pub fn new(model: &'a Model) -> Self {
        Self {
            model,
            list: Vec::new(),
            copied: HashMap::new(),
            composed: HashMap::new(),
            loaded: HashMap::new(),
            lost: Vec::new(),
        }
    }

    fn name(&self, texture: usize) -> &str {
        &self.model.textures[texture].name
    }

    /// Whether the texture can be written. Why not is said once.
    pub fn load(&mut self, texture: usize) -> Result<bool, WriteError> {
        if let Some(known) = self.loaded.get(&texture) {
            return Ok(known.is_some());
        }
        let Some(found) = self.model.textures.get(texture) else {
            let what = format!("a material uses texture {texture}, which does not exist");
            return Err(WriteError::Model(what));
        };
        let bytes = match &found.source {
            TextureSource::Embedded(bytes) => Some(bytes.to_vec()),
            TextureSource::File(path) => {
                Some(fs::read(path).map_err(|error| WriteError::Io(path.clone(), error))?)
            }
            TextureSource::Missing(written) => {
                let name = if written.is_empty() {
                    &found.name
                } else {
                    written
                };
                let what = format!("the picture {} is missing", quoted(name));
                self.lost.push(what);
                None
            }
        };
        let picture = bytes.and_then(|bytes| {
            let picture = as_gltf_takes_it(bytes);
            if picture.is_none() {
                let name = quoted(&found.name);
                let what = format!("the picture {name} is of a kind that cannot be written");
                self.lost.push(what);
            }
            picture
        });
        let is_there = picture.is_some();
        self.loaded.insert(texture, picture);
        Ok(is_there)
    }

    /// Of a texture that was loaded.
    pub fn kind(&self, texture: usize) -> Kind {
        let unknown = Kind {
            grey: false,
            alpha: true,
        };
        let Some(Some((_, bytes))) = self.loaded.get(&texture) else {
            return unknown;
        };
        let decoder = image::ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .ok()
            .and_then(|reader| reader.into_decoder().ok());
        decoder.map_or(unknown, |decoder| {
            let color = image::ImageDecoder::color_type(&decoder);
            Kind {
                grey: !color.has_color(),
                alpha: color.has_alpha(),
            }
        })
    }

    /// Whether a loaded texture is one that Kassets does not decode: it is copied, or left out.
    pub fn is_webp(&self, texture: usize) -> bool {
        matches!(self.loaded.get(&texture), Some(Some((Format::Webp, _))))
    }

    /// Whether red, green and blue are the same at each pixel of a loaded texture.
    pub fn is_grey(&self, texture: usize) -> bool {
        if self.kind(texture).grey {
            return true;
        }
        let Some(Some((_, bytes))) = self.loaded.get(&texture) else {
            return false;
        };
        image::load_from_memory(bytes).is_ok_and(|picture| {
            let picture = picture.into_rgb16();
            picture.pixels().all(|it| it.0 == [it.0[0]; 3])
        })
    }

    /// The picture of a loaded texture, with its bytes.
    pub fn copy(&mut self, texture: usize) -> usize {
        if let Some(&Some(at)) = self.copied.get(&texture) {
            return at;
        }
        let (format, bytes) = self.loaded[&texture].clone().expect("loaded");
        let at = self.list.len();
        self.list.push(Image {
            name: self.name(texture).to_owned(),
            format,
            bytes,
        });
        self.copied.insert(texture, Some(at));
        at
    }

    /// A picture made of channels of loaded textures, of the size of the largest of them. None when
    /// one of them cannot be decoded, which is said.
    pub fn compose(&mut self, channels: [Source; 4]) -> Result<Option<usize>, WriteError> {
        self.compose_times(channels, Times::ONE)
    }

    /// The same, multiplied.
    pub fn compose_times(
        &mut self,
        channels: [Source; 4],
        times: Times,
    ) -> Result<Option<usize>, WriteError> {
        let key = (channels, times.by.map(f32::to_bits), times.is_colour);
        if let Some(&at) = self.composed.get(&key) {
            return Ok(Some(at));
        }
        let mut sources: HashMap<usize, Rgba16Image> = HashMap::new();
        let mut deep = false;
        let mut first = None;
        let mut without_alpha = None;
        for from in channels {
            let Source::Of { texture, .. } = from else {
                continue;
            };
            first.get_or_insert(texture);
            if sources.contains_key(&texture) {
                continue;
            }
            let (_, bytes) = self.loaded[&texture].as_ref().expect("loaded");
            let Ok(decoded) = image::load_from_memory(bytes) else {
                let name = quoted(self.name(texture));
                let what = format!("the picture {name} cannot be decoded");
                self.lost.push(what);
                return Ok(None);
            };
            let [red, green, blue] = Source::colour(texture, Channel::Rgb);
            if channels == [red, green, blue, Source::Whole]
                && times.by == [1.0; 4]
                && matches!(decoded, DynamicImage::ImageRgba8(_))
            {
                // Nothing to work out, and the one picture of a model is too large to be held in 16 bits.
                without_alpha = Some(DynamicImage::ImageRgb8(decoded.into_rgb8()));
                break;
            }
            let color = decoded.color();
            deep |= color.bytes_per_pixel() / color.channel_count() > 1;
            sources.insert(texture, decoded.into_rgba16());
        }
        let worked_out = || {
            let width = sources.values().map(|s| s.width()).max().unwrap_or(1);
            let height = sources.values().map(|s| s.height()).max().unwrap_or(1);
            let tables = [0, 1, 2, 3].map(|channel| times.table(channel));
            let value = |from: Source, x: u32, y: u32| {
                match from {
                    Source::Whole => u16::MAX,
                    Source::Of { texture, channel } => {
                        let source = &sources[&texture];
                        // The nearest pixel: no value is made up.
                        let near = |at: u32, here: u32, there: u32| {
                            (u64::from(at) * u64::from(there) / u64::from(here)) as u32
                        };
                        let x = near(x, width, source.width());
                        let y = near(y, height, source.height());
                        source.get_pixel(x, y).0[channel]
                    }
                }
            };
            let pixels: Rgba16Image = ImageBuffer::from_fn(width, height, |x, y| {
                Rgba([0, 1, 2, 3].map(|at| {
                    let value = value(channels[at], x, y);
                    let table = tables[at].as_ref();
                    table.map_or(value, |table| table[usize::from(value)])
                }))
            });
            let picture = DynamicImage::ImageRgba16(pixels);
            let is_whole = channels[3] == Source::Whole && times.by[3] == 1.0;
            match (deep, is_whole) {
                (false, false) => DynamicImage::ImageRgba8(picture.to_rgba8()),
                (false, true) => DynamicImage::ImageRgb8(picture.to_rgb8()),
                (true, false) => picture,
                (true, true) => DynamicImage::ImageRgb16(picture.to_rgb16()),
            }
        };
        let picture = without_alpha.unwrap_or_else(worked_out);
        let Some(bytes) = png(&picture) else {
            let what = "a picture could not be made".to_owned();
            return Err(WriteError::Model(what));
        };
        let at = self.list.len();
        self.list.push(Image {
            name: first.map_or_else(String::new, |texture| self.name(texture).to_owned()),
            format: Format::Png,
            bytes,
        });
        self.composed.insert(key, at);
        Ok(Some(at))
    }
}

fn png(picture: &DynamicImage) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let written = picture.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png);
    written.ok().map(|()| bytes)
}

/// PNG, JPEG and WebP as they are. A TGA, which has nothing to be told by, as a PNG.
fn as_gltf_takes_it(bytes: Vec<u8>) -> Option<(Format, Vec<u8>)> {
    match image::guess_format(&bytes) {
        Ok(ImageFormat::Png) => Some((Format::Png, bytes)),
        Ok(ImageFormat::Jpeg) => Some((Format::Jpeg, bytes)),
        Ok(ImageFormat::WebP) => Some((Format::Webp, bytes)),
        Ok(_) => None,
        Err(_) => {
            let picture = image::load_from_memory_with_format(&bytes, ImageFormat::Tga).ok()?;
            Some((Format::Png, png(&picture)?))
        }
    }
}
