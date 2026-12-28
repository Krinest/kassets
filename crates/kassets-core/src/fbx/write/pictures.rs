//! The pictures of the materials: a `Texture` for each way one is put on a surface, a `Video` for its
//! file, which goes in the folder beside.
//!
//! Many tools take a picture in place of the value it is put on, read its colour whatever the channel,
//! and leave out how it lies on the surface. So a picture is written with its value in it, grey for
//! what is one number, and the coordinates of the corners say how it lies.

use glam::{Affine2, DAffine2, DVec3, Vec3};

use super::records::{Record, record};
use super::{Tree, WriteError, link, model, named, properties, property};
use crate::export::one;
pub(crate) use crate::fbx::material::OCCLUSION;
use crate::glb::materials::{called, colour_and_opacity, turned};
use crate::glb::pictures::{Images, Source, Times};
use crate::model::{Channel, Map, Material, Wrap};

/// A picture on a property of a material.
pub(crate) struct Worn {
    pub property: &'static str,
    pub image: usize,
    /// How it lies once the corners say what they can.
    map: Map,
    has_opacity: bool,
}

/// A material whose pictures hold what it said over them.
pub(super) struct Dressed {
    pub material: Material,
    pub worn: Vec<Worn>,
    /// What the corners that wear it do to their coordinates, by set.
    pub laid: Vec<(usize, Affine2)>,
}

/// `material` has its values as a file holds them.
pub(super) fn dressed(images: &mut Images, material: Material) -> Result<Dressed, WriteError> {
    let called = called(&material);
    let whole = one::kept_whole(&material).cloned();
    let material = if whole.is_some() {
        Material {
            occlusion_map: None,
            roughness_map: None,
            metallic_map: None,
            ..material
        }
    } else {
        material
    };
    let (material, mut worn) = pictured(images, material)?;
    // One file for the three, as the GLB of one picture holds it: three of grey would be other
    // pictures, without the number for the engine.
    if let Some(map) = whole
        && images.load(map.texture)?
    {
        let image = images.copy(map.texture);
        for property in ["ShininessExponent", "ReflectionFactor", OCCLUSION] {
            worn.push(Worn {
                property,
                image,
                map: map.clone(),
                has_opacity: false,
            });
        }
        images.lost.push(format!(
            "{called} has its occlusion, roughness and metal in the red, green and blue of one \
             picture, as glTF reads them: an FBX cannot say it"
        ));
    }
    if worn.iter().any(|it| it.property == OCCLUSION) {
        images.lost.push(format!(
            "only Kassets reads in an FBX that {called} has an occlusion picture"
        ));
    }
    let laid = laid(&mut worn, &called, &mut images.lost)?;
    Ok(Dressed {
        material,
        worn,
        laid,
    })
}

/// The pictures of a material, each with what it was multiplied by in it, and the material without what
/// is in them. A look is written so too.
pub(crate) fn pictured(
    images: &mut Images,
    material: Material,
) -> Result<(Material, Vec<Worn>), WriteError> {
    let called = called(&material);
    let mut made = material.clone();
    let mut worn: Vec<Worn> = Vec::new();
    let mut wear = |property, image: Option<usize>, map: &Map, has_opacity| {
        let map = map.clone();
        worn.extend(image.map(|image| Worn {
            property,
            image,
            map,
            has_opacity,
        }));
        image.is_some()
    };

    let (base, opacity) = colour_and_opacity(images, &material, &called)?;
    if let Some(map) = base.or(opacity) {
        let through = opacity.map_or(1.0, |_| material.opacity);
        let by = material.base_color.extend(through).to_array();
        // One that has holes nobody asked for would be seen with them.
        let is_as_it_is = by == [1.0; 4]
            && base.is_some_and(|base| {
                base.channel == Channel::Rgb
                    && match opacity {
                        Some(o) => o.texture == base.texture && o.channel == Channel::Alpha,
                        None => images.is_webp(base.texture) || !images.kind(base.texture).alpha,
                    }
            });
        let image = if is_as_it_is {
            Some(images.copy(map.texture))
        } else {
            let colour = base.map_or([Source::Whole; 3], |m| Source::colour(m.texture, m.channel));
            let through = opacity.map_or(Source::Whole, |m| Source::one(m.texture, m.channel));
            composed(images, colour, through, by, true)?
        };
        if wear("DiffuseColor", image, map, opacity.is_some()) {
            made.base_color = Vec3::ONE;
            if opacity.is_some() {
                wear("TransparentColor", image, map, true);
                made.opacity = 1.0;
            }
        }
    }

    // A light that is out shows nothing of its picture.
    let strength = material.emissive.max_element().max(1.0);
    if let Some(map) = &material.emissive_map
        && material.emissive != Vec3::ZERO
        && images.load(map.texture)?
    {
        let by = (material.emissive / strength).extend(1.0).to_array();
        let image = if by == [1.0; 4] && map.channel == Channel::Rgb {
            Some(images.copy(map.texture))
        } else {
            let colour = Source::colour(map.texture, map.channel);
            composed(images, colour, Source::Whole, by, true)?
        };
        if wear("EmissiveColor", image, map, false) {
            made.emissive = Vec3::splat(strength);
        }
    }

    if let Some(map) = &material.normal_map
        && images.load(map.texture)?
    {
        let image = if map.channel == Channel::Rgb {
            Some(images.copy(map.texture))
        } else {
            let colour = Source::colour(map.texture, map.channel);
            images.compose([colour[0], colour[1], colour[2], Source::Whole])?
        };
        wear("NormalMap", image, map, false);
    }

    for (property, map, value) in [
        (
            "ShininessExponent",
            &material.roughness_map,
            &mut made.roughness,
        ),
        (
            "ReflectionFactor",
            &material.metallic_map,
            &mut made.metallic,
        ),
    ] {
        // What is multiplied by 0 is 0 everywhere.
        if let Some(map) = map
            && *value > 0.0
            && images.load(map.texture)?
            && wear(property, grey(images, map, *value)?, map, false)
        {
            *value = 1.0;
        }
    }
    if let Some(map) = &material.occlusion_map
        && material.occlusion_strength > 0.0
        && images.load(map.texture)?
    {
        wear(OCCLUSION, grey(images, map, 1.0)?, map, false);
    }
    Ok((made, worn))
}

fn composed(
    images: &mut Images,
    [r, g, b]: [Source; 3],
    through: Source,
    by: [f32; 4],
    is_colour: bool,
) -> Result<Option<usize>, WriteError> {
    images.compose_times([r, g, b, through], Times { by, is_colour })
}

/// The picture of one number, multiplied, as a tool reads it in any of the three channels.
fn grey(images: &mut Images, map: &Map, by: f32) -> Result<Option<usize>, WriteError> {
    if by == 1.0
        && map.channel != Channel::Alpha
        && (images.is_grey(map.texture) || images.is_webp(map.texture))
    {
        return Ok(Some(images.copy(map.texture)));
    }
    let one = Source::one(map.texture, map.channel);
    let by = [by, by, by, 1.0];
    composed(images, [one; 3], Source::Whole, by, false)
}

/// How the pictures lie is put on the corners, set by set. Where those of one set do not lie the same
/// way, each keeps its own, which fewer tools read.
fn laid(
    worn: &mut [Worn],
    called: &str,
    lost: &mut Vec<String>,
) -> Result<Vec<(usize, Affine2)>, WriteError> {
    let mut laid: Vec<(usize, Affine2)> = Vec::new();
    for it in worn.iter_mut() {
        let map = &mut it.map;
        if !map.uv_transform.is_finite() {
            let what = format!("the place of a picture of {called} is not a number");
            return Err(model(what));
        }
        if map.wrap.contains(&Wrap::Mirror) {
            lost.push(format!(
                "a picture of {called} is mirrored past its edges: it is repeated"
            ));
            for wrap in map.wrap.iter_mut().filter(|it| **it == Wrap::Mirror) {
                *wrap = Wrap::Repeat;
            }
        }
        let set = map.uv_set;
        if !laid.iter().any(|(known, _)| *known == set) {
            laid.push((set, map.uv_transform));
        }
    }
    laid.retain(|&(set, transform)| {
        let mut of_set = worn.iter().filter(|it| it.map.uv_set == set);
        of_set.all(|it| it.map.uv_transform == transform)
    });
    for it in worn {
        let map = &mut it.map;
        if laid.iter().any(|(set, _)| *set == map.uv_set) {
            map.uv_transform = Affine2::IDENTITY;
        } else if place(map.uv_transform).is_none() {
            lost.push(format!(
                "a picture of {called} is sheared: it is put straight"
            ));
            map.uv_transform = Affine2::IDENTITY;
        }
    }
    laid.retain(|(_, transform)| *transform != Affine2::IDENTITY);
    Ok(laid)
}

/// The move, the turn in degrees and the size of a picture on the surface, where the model says from
/// the surface to the picture. None for what these cannot say.
fn place(to_picture: Affine2) -> Option<[DVec3; 3]> {
    // V goes up in FBX, and down in the model.
    let flip = DAffine2::from_cols_array(&[1.0, 0.0, 0.0, -1.0, 0.0, 1.0]);
    let on_surface = flip * to_picture.as_daffine2().inverse() * flip;
    let (turn, size) = turned(on_surface.as_affine2())?;
    Some([
        on_surface.translation.extend(0.0),
        DVec3::Z * f64::from(turn).to_degrees(),
        size.as_dvec2().extend(1.0),
    ])
}

/// A `Texture` that is written, and all that tells it from the others.
pub(super) struct Known {
    image: usize,
    map: Map,
    has_opacity: bool,
    number: i64,
}

impl Tree<'_> {
    /// Puts the pictures of a material on it.
    pub(super) fn wear(&mut self, worn: &[Worn], material: i64) -> Result<(), WriteError> {
        for it in worn {
            let texture = self.texture(it)?;
            let on = record("C").value("OP").value(texture).value(material);
            self.links.push(on.value(it.property));
        }
        Ok(())
    }

    fn texture(&mut self, worn: &Worn) -> Result<i64, WriteError> {
        let place_of = |map: &Map| (map.uv_set, map.uv_transform, map.wrap);
        let known = self.known.iter().find(|it| {
            (it.image, it.has_opacity) == (worn.image, worn.has_opacity)
                && place_of(&it.map) == place_of(&worn.map)
        });
        if let Some(known) = known {
            return Ok(known.number);
        }
        let (video, address) = self.video(worn.image)?;
        let number = self.next();
        let name = self.images.list[worn.image].name.clone();
        let map = &worn.map;
        let wraps = map.wrap.map(|wrap| i32::from(wrap == Wrap::Clamp));
        let mut held = vec![
            // Where the opacity is, if it is looked at: in the alpha.
            property("AlphaSource", "enum", "").value(if worn.has_opacity { 2 } else { 0 }),
            property("UVSet", "KString", "").value(format!("UV{}", map.uv_set)),
            property("WrapModeU", "enum", "").value(wraps[0]),
            property("WrapModeV", "enum", "").value(wraps[1]),
            property("UseMaterial", "bool", "").value(1),
        ];
        if map.uv_transform != Affine2::IDENTITY {
            let place = place(map.uv_transform).expect("it was looked at");
            for (name, value) in ["Translation", "Rotation", "Scaling"]
                .into_iter()
                .zip(place)
            {
                let value = value + DVec3::ZERO;
                let values = value.to_array().into_iter();
                held.push(values.fold(property(name, "Vector", ""), Record::value));
            }
        }
        // The same path twice: a whole one, which some tools look for, would be one of this machine.
        let texture = named("Texture", number, &name, "")?.holds([
            record("Type").value("TextureVideoClip"),
            record("Version").value(202),
            record("TextureName").value(format!("{name}\0\x01Texture")),
            record("Media").value(format!("{name}\0\x01Video")),
            record("FileName").value(&*address),
            record("RelativeFilename").value(&*address),
            properties(held),
        ]);
        self.textures.push(texture);
        self.links.push(link(video, number));
        self.known.push(Known {
            image: worn.image,
            map: map.clone(),
            has_opacity: worn.has_opacity,
            number,
        });
        Ok(number)
    }

    /// The number of a picture, and its path from the file.
    fn video(&mut self, image: usize) -> Result<(i64, String), WriteError> {
        if let Some(known) = self.files.get(&image) {
            return Ok(known.clone());
        }
        let number = self.next();
        let picture = &self.images.list[image];
        let address = format!("{}/{}", self.folder, picture.file_name());
        let path = property("Path", "KString", "XRefUrl").value(&*address);
        let video = named("Video", number, &picture.name, "Clip")?.holds([
            record("Type").value("Clip"),
            properties([path]),
            record("UseMipMap").value(0),
            record("Filename").value(&*address),
            record("RelativeFilename").value(&*address),
        ]);
        self.videos.push(video);
        self.files.insert(image, (number, address.clone()));
        Ok((number, address))
    }

    /// The pictures that are named, each once.
    pub(super) fn beside(&mut self) -> Vec<(String, Vec<u8>)> {
        let mut beside: Vec<(String, Vec<u8>)> = Vec::new();
        for (at, image) in std::mem::take(&mut self.images.list)
            .into_iter()
            .enumerate()
        {
            let name = image.file_name();
            if self.files.contains_key(&at) && beside.iter().all(|(known, _)| *known != name) {
                beside.push((name, image.bytes));
            }
        }
        beside
    }
}
