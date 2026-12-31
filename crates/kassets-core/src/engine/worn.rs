//! What the materials of an output wear: their values, and the pictures that these multiply, each under
//! a name that stays when what it holds changes.

use std::path::Path;

use glam::{Affine2, Vec2, Vec3};

use super::text::{self, Holds, Maps, numbers};
use crate::Model;
use crate::glb::WriteError;
use crate::glb::materials::{called, colour_and_opacity, in_range};
use crate::glb::pictures::{Images, Source};
use crate::made_of::{encoded_path, path_from};
use crate::model::{Channel, Map, Material, Surface, TextureSource, Transparency, Wrap};

/// A picture of the build.
#[derive(Clone, PartialEq)]
pub(super) struct Picture {
    pub id: String,
    pub holds: Holds,
    pub extension: &'static str,
    pub bytes: Vec<u8>,
    /// Whether it is a file of the project as it is. The others go by the material they are made for.
    pub is_of_file: bool,
}

/// How the pictures of a material lie on what wears it.
#[derive(Clone, Copy)]
pub(super) struct Laid {
    /// The set of coordinates that they are read with.
    pub set: usize,
    /// From those to the places on the picture.
    pub to_picture: Affine2,
    pub is_repeated: bool,
}

impl Laid {
    /// The place on the pictures of each corner of a surface. None of them when it has not that set.
    pub fn on(&self, surface: &Surface) -> Vec<Vec2> {
        let uvs = surface.uv_sets.get(self.set).into_iter().flatten();
        let uvs = uvs.map(|uv| self.to_picture.transform_point2(*uv));
        uvs.collect()
    }
}

/// A material as the build says it.
pub(super) struct Described {
    pub material: text::Material,
    pub pictures: Vec<Picture>,
    /// None when it wears no picture.
    pub laid: Option<Laid>,
}

/// The material `at` of a model, held by `id` and read as `name`. What the build does not say of it is
/// added to what is lost.
pub(super) fn described(
    images: &mut Images,
    (model, at): (&Model, usize),
    (id, name): (&str, &str),
    root: &Path,
) -> Result<Described, WriteError> {
    let material = in_range(&model.materials[at], &mut images.lost)?;
    let called = called(&material);
    let mut wearing = Wearing {
        images,
        model,
        id,
        root,
        called: &called,
        laid: None,
        pictures: Vec::new(),
    };
    let (base, opacity) = colour_and_opacity(wearing.images, &material, &called)?;
    let mut maps = Maps::default();
    if wearing.takes(base.or(opacity), "colour")?.is_some() {
        maps.color = wearing.colour(&material, base, opacity)?;
    }
    if let Some(map) = wearing.takes(material.normal_map.as_ref(), "normal")? {
        maps.normal = wearing.three(map, Holds::Normal, "normal")?;
        if material.normal_scale != 1.0 {
            wearing.say("has bumps of another strength than its picture");
        }
    }
    maps.orm = wearing.packed(&material)?;
    // A light that is out shows nothing of its picture.
    let light = material.emissive_map.as_ref();
    let light = light.filter(|_| material.emissive != Vec3::ZERO);
    if let Some(map) = wearing.takes(light, "light")? {
        maps.emissive = wearing.three(map, Holds::Color, "emissive")?;
    }
    if material.transmission > 0.0 {
        wearing.say("lets light through");
    }
    let (transparency, cutoff) = match material.transparency {
        Transparency::Opaque => ("opaque", None),
        Transparency::Cutout(cutoff) => ("mask", Some(text::Number(cutoff))),
        Transparency::Blend => ("blend", None),
    };
    let [red, green, blue] = material.base_color.to_array();
    Ok(Described {
        material: text::Material {
            id: id.to_owned(),
            name: name.to_owned(),
            color: numbers([red, green, blue, material.opacity]),
            metallic: text::Number(material.metallic),
            roughness: text::Number(material.roughness),
            emissive: numbers(material.emissive.to_array()),
            transparency,
            cutoff,
            double_sided: material.double_sided,
            maps,
        },
        laid: wearing.laid,
        pictures: wearing.pictures,
    })
}

struct Wearing<'a, 'm> {
    images: &'a mut Images<'m>,
    model: &'a Model,
    /// The identity of the material.
    id: &'a str,
    root: &'a Path,
    called: &'a str,
    laid: Option<Laid>,
    pictures: Vec<Picture>,
}

impl Wearing<'_, '_> {
    fn say(&mut self, what: &str) {
        let called = self.called;
        self.images.lost.push(format!(
            "{called} {what}: the description of a build does not say it"
        ));
    }

    /// A map whose picture is there, and lies as those before it: an engine reads all the pictures of a
    /// material at one place.
    fn takes<'b>(
        &mut self,
        map: Option<&'b Map>,
        what: &str,
    ) -> Result<Option<&'b Map>, WriteError> {
        let Some(map) = map else {
            return Ok(None);
        };
        if !self.images.load(map.texture)? {
            return Ok(None);
        }
        let called = self.called;
        if !map.uv_transform.is_finite() {
            let what = format!("the place of a picture of {called} is not a number");
            return Err(WriteError::Model(what));
        }
        let own = Laid {
            set: map.uv_set,
            to_picture: map.uv_transform,
            is_repeated: map.wrap == [Wrap::Repeat; 2],
        };
        let laid = *self.laid.get_or_insert(own);
        if (laid.set, laid.to_picture) != (own.set, own.to_picture) {
            self.images.lost.push(format!(
                "the {what} picture of {called} does not lie as its other pictures: it is left out"
            ));
            return Ok(None);
        }
        Ok(Some(map))
    }

    /// The picture of the colour, whose alpha is the opacity when it is looked at.
    fn colour(
        &mut self,
        material: &Material,
        base: Option<&Map>,
        opacity: Option<&Map>,
    ) -> Result<Option<String>, WriteError> {
        let is_seen_through = material.transparency != Transparency::Opaque;
        let as_it_is = base.filter(|base| {
            base.channel == Channel::Rgb
                && match opacity {
                    Some(it) => it.texture == base.texture && it.channel == Channel::Alpha,
                    None => !is_seen_through || !self.images.kind(base.texture).alpha,
                }
        });
        if let Some(base) = as_it_is {
            return self.copied(base.texture, Holds::Color, "color");
        }
        let [r, g, b] = base.map_or([Source::Whole; 3], |it| {
            Source::colour(it.texture, it.channel)
        });
        let a = opacity.map_or(Source::Whole, |it| Source::one(it.texture, it.channel));
        self.composed([r, g, b, a], Holds::Color, "color")
    }

    /// A map of a colour or a direction.
    fn three(&mut self, map: &Map, holds: Holds, role: &str) -> Result<Option<String>, WriteError> {
        if map.channel == Channel::Rgb {
            return self.copied(map.texture, holds, role);
        }
        let [r, g, b] = Source::colour(map.texture, map.channel);
        self.composed([r, g, b, Source::Whole], holds, role)
    }

    /// The occlusion in red, the roughness in green and the metal in blue. What has no picture is whole
    /// there: the value of the material is then the one that is seen.
    fn packed(&mut self, material: &Material) -> Result<Option<String>, WriteError> {
        let occlusion = material.occlusion_map.as_ref();
        let occlusion = occlusion.filter(|_| material.occlusion_strength > 0.0);
        let occlusion = self.takes(occlusion, "occlusion")?;
        let rough = self.takes(material.roughness_map.as_ref(), "roughness")?;
        let metal = self.takes(material.metallic_map.as_ref(), "metal")?;
        if occlusion.is_some() && material.occlusion_strength != 1.0 {
            self.say("has an occlusion of another strength than its picture");
        }
        if let (Some(occlusion), Some(rough), Some(metal)) = (occlusion, rough, metal) {
            let channels = [occlusion.channel, rough.channel, metal.channel];
            let is_one = occlusion.texture == rough.texture && rough.texture == metal.texture;
            if is_one && channels == [Channel::Red, Channel::Green, Channel::Blue] {
                return self.copied(rough.texture, Holds::Data, "orm");
            }
        }
        if occlusion.is_none() && rough.is_none() && metal.is_none() {
            return Ok(None);
        }
        let of =
            |map: Option<&Map>| map.map_or(Source::Whole, |it| Source::one(it.texture, it.channel));
        let channels = [of(occlusion), of(rough), of(metal), Source::Whole];
        self.composed(channels, Holds::Data, "orm")
    }

    /// A picture as it is. That of a file of the project goes by its path, so that it keeps its name when
    /// it is painted again, and is there once whatever wears it. A WebP is made a PNG: few engines read
    /// one. None when it cannot be decoded, which is said.
    fn copied(
        &mut self,
        texture: usize,
        holds: Holds,
        role: &str,
    ) -> Result<Option<String>, WriteError> {
        let at = if self.images.is_webp(texture) {
            let [r, g, b] = Source::colour(texture, Channel::Rgb);
            let a = match self.images.kind(texture).alpha {
                true => Source::one(texture, Channel::Alpha),
                false => Source::Whole,
            };
            let Some(made) = self.images.compose([r, g, b, a])? else {
                return Ok(None);
            };
            made
        } else {
            self.images.copy(texture)
        };
        let of_file = match &self.model.textures[texture].source {
            TextureSource::File(file) if file.starts_with(self.root) => {
                let path = encoded_path(&path_from(self.root, file));
                Some(match holds {
                    Holds::Color => path,
                    Holds::Normal => format!("{path}~as_normal"),
                    Holds::Data => format!("{path}~as_data"),
                })
            }
            _ => None,
        };
        Ok(Some(self.put(at, holds, role, of_file)))
    }

    /// One that is made of others, or that a file holds.
    fn composed(
        &mut self,
        channels: [Source; 4],
        holds: Holds,
        role: &str,
    ) -> Result<Option<String>, WriteError> {
        let made = self.images.compose(channels)?;
        Ok(made.map(|at| self.put(at, holds, role, None)))
    }

    fn put(&mut self, at: usize, holds: Holds, role: &str, of_file: Option<String>) -> String {
        let image = &self.images.list[at];
        let is_of_file = of_file.is_some();
        let id = of_file.unwrap_or_else(|| format!("{}~{role}", self.id));
        self.pictures.push(Picture {
            id: id.clone(),
            holds,
            extension: image.format.extension(),
            bytes: image.bytes.clone(),
            is_of_file,
        });
        id
    }
}
