//! The materials of a written model. glTF holds roughness and metal in one picture, and the
//! opacity in that of the colour: what a model holds apart is put together.

use std::collections::BTreeSet;

use glam::{Affine2, Vec2, Vec3};
use serde_json::{Map as Object, Value, json};

use super::WriteError;
use super::pictures::{Format, Images, Source};
use crate::Model;
use crate::model::{Channel, Map, Material, Transparency, Wrap};
use crate::report::quoted;

/// What the materials put in the JSON.
pub(super) struct Materials<'a> {
    pub images: Images<'a>,
    pub materials: Vec<Value>,
    pub textures: Vec<Value>,
    pub samplers: Vec<Value>,
    pub used: BTreeSet<&'static str>,
    pub required: BTreeSet<&'static str>,
    /// For each material, how many sets of texture coordinates its surfaces need.
    pub uv_sets: Vec<usize>,
    /// The map each material bends its normals with, when it is written.
    pub normal_maps: Vec<Option<Map>>,
    known: Vec<(usize, [Wrap; 2])>,
    wraps: Vec<[Wrap; 2]>,
}

/// glTF asks for a number of sets of coordinates that a surface has. More than this is a mistake.
const MOST_UV_SETS: usize = 8;

fn same_place(a: &Map, b: &Map) -> bool {
    (a.uv_set, a.uv_transform, a.wrap) == (b.uv_set, b.uv_transform, b.wrap)
}

pub(crate) fn called(material: &Material) -> String {
    format!("the material {}", quoted(&material.name))
}

/// The material with every value as a file holds it. What is changed is said in `lost`; one that is
/// not a number is refused.
pub(crate) fn in_range(
    material: &Material,
    lost: &mut Vec<String>,
) -> Result<Material, WriteError> {
    let called = called(material);
    let numbers = [
        material.opacity,
        material.transmission,
        material.metallic,
        material.roughness,
        material.normal_scale,
        material.occlusion_strength,
    ];
    let cutoff = match material.transparency {
        Transparency::Cutout(cutoff) => cutoff,
        _ => 0.0,
    };
    if !(numbers.iter().chain([&cutoff]).all(|v| v.is_finite())
        && material.base_color.is_finite()
        && material.emissive.is_finite())
    {
        let what = format!("{called} holds a value that is not a number");
        return Err(WriteError::Model(what));
    }
    let mut share = |value: f32, what: &str| {
        let kept = value.clamp(0.0, 1.0);
        if kept != value {
            lost.push(format!("the {what} of {called} is brought between 0 and 1"));
        }
        kept
    };
    let base_color = material.base_color.to_array().map(|v| share(v, "colour"));
    let kept = Material {
        base_color: base_color.into(),
        opacity: match material.transparency {
            Transparency::Opaque => 1.0,
            _ => share(material.opacity, "opacity"),
        },
        transparency: match material.transparency {
            Transparency::Cutout(cutoff) => Transparency::Cutout(cutoff.max(0.0)),
            other => other,
        },
        metallic: share(material.metallic, "metal"),
        roughness: share(material.roughness, "roughness"),
        transmission: share(material.transmission, "transmission"),
        occlusion_strength: share(material.occlusion_strength, "occlusion"),
        emissive: material.emissive.max(Vec3::ZERO),
        ..material.clone()
    };
    if kept.emissive != material.emissive {
        lost.push(format!("light that {called} gives off is under 0: it is 0"));
    }
    Ok(kept)
}

/// The maps of the colour and of the opacity that are there, for a file that holds the two in one
/// picture.
pub(crate) fn colour_and_opacity<'m>(
    images: &mut Images,
    material: &'m Material,
    called: &str,
) -> Result<(Option<&'m Map>, Option<&'m Map>), WriteError> {
    let seen_through = material.transparency != Transparency::Opaque;
    let mut base = material.base_color_map.as_ref();
    let mut opacity = material.opacity_map.as_ref().filter(|_| seen_through);
    if let Some(map) = base
        && !images.load(map.texture)?
    {
        base = None;
    }
    if let Some(map) = opacity
        && !images.load(map.texture)?
    {
        opacity = None;
    }
    if let (Some(a), Some(b)) = (base, opacity)
        && !same_place(a, b)
    {
        let said =
            format!("the opacity picture of {called} is not placed as its colour: it is left out");
        images.lost.push(said);
        opacity = None;
    }
    Ok((base, opacity))
}

/// A picture and how it is put on a surface.
struct Placed<'a> {
    image: usize,
    map: &'a Map,
}

impl<'a> Materials<'a> {
    pub fn of(model: &'a Model) -> Result<Self, WriteError> {
        let mut all = Self {
            images: Images::new(model),
            materials: Vec::new(),
            textures: Vec::new(),
            samplers: Vec::new(),
            used: BTreeSet::new(),
            required: BTreeSet::new(),
            uv_sets: Vec::new(),
            normal_maps: Vec::new(),
            known: Vec::new(),
            wraps: Vec::new(),
        };
        for material in &model.materials {
            all.material(material)?;
        }
        Ok(all)
    }

    fn material(&mut self, material: &Material) -> Result<(), WriteError> {
        let called = called(material);
        let material = &in_range(material, &mut self.images.lost)?;
        let [red, green, blue] = material.base_color.to_array();
        let (metallic, roughness) = (material.metallic, material.roughness);
        let (opacity, transmission) = (material.opacity, material.transmission);

        let mut uv_sets = 0;
        let mut pbr = Object::new();
        pbr.insert("baseColorFactor".into(), json!([red, green, blue, opacity]));
        pbr.insert("metallicFactor".into(), json!(metallic));
        pbr.insert("roughnessFactor".into(), json!(roughness));
        if let Some(placed) = self.colour(material, &called)? {
            let info = self.info(&placed, &called, &mut uv_sets)?;
            pbr.insert("baseColorTexture".into(), info);
        }
        if let Some(placed) = self.packed(material, metallic, roughness, &called)? {
            let info = self.info(&placed, &called, &mut uv_sets)?;
            pbr.insert("metallicRoughnessTexture".into(), info);
        }

        let mut written = Object::new();
        if !material.name.is_empty() {
            written.insert("name".into(), json!(material.name));
        }
        written.insert("pbrMetallicRoughness".into(), pbr.into());

        let mut normal_map = None;
        if let Some(map) = &material.normal_map
            && let Some(image) = self.three(map)?
        {
            let mut info = self.info(&Placed { image, map }, &called, &mut uv_sets)?;
            info["scale"] = json!(material.normal_scale);
            written.insert("normalTexture".into(), info);
            normal_map = Some(map.clone());
        }
        if let Some(map) = &material.occlusion_map
            && let Some(image) = self.red(map)?
        {
            let mut info = self.info(&Placed { image, map }, &called, &mut uv_sets)?;
            info["strength"] = json!(material.occlusion_strength);
            written.insert("occlusionTexture".into(), info);
        }
        if let Some(map) = &material.emissive_map
            && let Some(image) = self.three(map)?
        {
            let info = self.info(&Placed { image, map }, &called, &mut uv_sets)?;
            written.insert("emissiveTexture".into(), info);
        }

        let mut extensions = Object::new();
        let emissive = material.emissive;
        let strength = emissive.max_element();
        if strength > 1.0 {
            written.insert(
                "emissiveFactor".into(),
                json!((emissive / strength).to_array()),
            );
            let name = "KHR_materials_emissive_strength";
            extensions.insert(name.into(), json!({ "emissiveStrength": strength }));
            self.used.insert(name);
        } else if strength > 0.0 {
            written.insert("emissiveFactor".into(), json!(emissive.to_array()));
        }
        if transmission > 0.0 {
            let name = "KHR_materials_transmission";
            extensions.insert(name.into(), json!({ "transmissionFactor": transmission }));
            self.used.insert(name);
        }
        match material.transparency {
            Transparency::Opaque => {}
            Transparency::Cutout(cutoff) => {
                written.insert("alphaMode".into(), json!("MASK"));
                written.insert("alphaCutoff".into(), json!(cutoff));
            }
            Transparency::Blend => {
                written.insert("alphaMode".into(), json!("BLEND"));
            }
        }
        if material.double_sided {
            written.insert("doubleSided".into(), json!(true));
        }
        if !extensions.is_empty() {
            written.insert("extensions".into(), extensions.into());
        }
        self.materials.push(written.into());
        self.uv_sets.push(uv_sets);
        self.normal_maps.push(normal_map);
        Ok(())
    }

    /// A map of a colour or a direction.
    fn three(&mut self, map: &Map) -> Result<Option<usize>, WriteError> {
        if !self.images.load(map.texture)? {
            return Ok(None);
        }
        if map.channel == Channel::Rgb {
            return Ok(Some(self.images.copy(map.texture)));
        }
        let [r, g, b] = Source::colour(map.texture, map.channel);
        self.images.compose([r, g, b, Source::Whole])
    }

    /// A map that glTF reads in the red channel.
    fn red(&mut self, map: &Map) -> Result<Option<usize>, WriteError> {
        if !self.images.load(map.texture)? {
            return Ok(None);
        }
        if map.channel == Channel::Red || self.is_any_of_grey(map) {
            return Ok(Some(self.images.copy(map.texture)));
        }
        let one = Source::one(map.texture, map.channel);
        self.images.compose([one, one, one, Source::Whole])
    }

    /// Whether the map reads one of three channels that are the same.
    fn is_any_of_grey(&self, map: &Map) -> bool {
        map.channel != Channel::Alpha && self.images.kind(map.texture).grey
    }

    /// The picture of the colour, whose alpha is the opacity.
    fn colour<'m>(
        &mut self,
        material: &'m Material,
        called: &str,
    ) -> Result<Option<Placed<'m>>, WriteError> {
        let seen_through = material.transparency != Transparency::Opaque;
        let (base, opacity) = colour_and_opacity(&mut self.images, material, called)?;
        let Some(map) = base.or(opacity) else {
            return Ok(None);
        };
        // Whether the file can hold the picture of the colour as it is.
        let is_as_it_is = base.is_some_and(|base| {
            base.channel == Channel::Rgb
                && match opacity {
                    Some(o) => o.texture == base.texture && o.channel == Channel::Alpha,
                    None => !seen_through || !self.images.kind(base.texture).alpha,
                }
        });
        let image = if is_as_it_is {
            Some(self.images.copy(map.texture))
        } else {
            let [r, g, b] =
                base.map_or([Source::Whole; 3], |m| Source::colour(m.texture, m.channel));
            let a = opacity.map_or(Source::Whole, |m| Source::one(m.texture, m.channel));
            self.images.compose([r, g, b, a])?
        };
        Ok(image.map(|image| Placed { image, map }))
    }

    /// The picture of roughness, in green, and of metal, in blue.
    fn packed<'m>(
        &mut self,
        material: &'m Material,
        metallic: f32,
        roughness: f32,
        called: &str,
    ) -> Result<Option<Placed<'m>>, WriteError> {
        let mut rough = material.roughness_map.as_ref();
        let mut metal = material.metallic_map.as_ref();
        if let Some(map) = rough
            && !self.images.load(map.texture)?
        {
            rough = None;
        }
        if let Some(map) = metal
            && !self.images.load(map.texture)?
        {
            metal = None;
        }
        if let (Some(a), Some(b)) = (rough, metal)
            && !same_place(a, b)
        {
            let said = format!(
                "the metal picture of {called} is not placed as its roughness: it is left out"
            );
            self.images.lost.push(said);
            metal = None;
        }
        let Some(map) = rough.or(metal) else {
            return Ok(None);
        };
        // A picture that already holds each where glTF reads it, or whose other channel is
        // multiplied by 0.
        let is_as_it_is = match (rough, metal) {
            (Some(r), Some(m)) => {
                r.texture == m.texture && r.channel == Channel::Green && m.channel == Channel::Blue
            }
            (Some(r), None) => {
                metallic == 0.0 && (r.channel == Channel::Green || self.is_any_of_grey(r))
            }
            (None, Some(m)) => {
                roughness == 0.0 && (m.channel == Channel::Blue || self.is_any_of_grey(m))
            }
            (None, None) => false,
        };
        let image = if is_as_it_is {
            Some(self.images.copy(map.texture))
        } else {
            let of = |map: Option<&Map>| {
                map.map_or(Source::Whole, |m| Source::one(m.texture, m.channel))
            };
            self.images
                .compose([Source::Whole, of(rough), of(metal), Source::Whole])?
        };
        Ok(image.map(|image| Placed { image, map }))
    }

    /// What a material says of one of its pictures.
    fn info(
        &mut self,
        placed: &Placed,
        called: &str,
        uv_sets: &mut usize,
    ) -> Result<Value, WriteError> {
        let map = placed.map;
        if map.uv_set >= MOST_UV_SETS {
            let what = format!("{called} uses the set of coordinates {}", map.uv_set);
            return Err(WriteError::Model(what));
        }
        if !map.uv_transform.is_finite() {
            let what = format!("the place of a picture of {called} is not a number");
            return Err(WriteError::Model(what));
        }
        *uv_sets = (*uv_sets).max(map.uv_set + 1);
        let mut info = json!({ "index": self.texture(placed.image, map.wrap) });
        if map.uv_set > 0 {
            info["texCoord"] = json!(map.uv_set);
        }
        if map.uv_transform != Affine2::IDENTITY {
            let Some(transform) = transform(map.uv_transform) else {
                let said = format!("a picture of {called} is sheared: it is put straight");
                self.images.lost.push(said);
                return Ok(info);
            };
            info["extensions"] = json!({ "KHR_texture_transform": transform });
            self.used.insert("KHR_texture_transform");
        }
        Ok(info)
    }

    fn texture(&mut self, image: usize, wrap: [Wrap; 2]) -> usize {
        if let Some(at) = self.known.iter().position(|&known| known == (image, wrap)) {
            return at;
        }
        let sampler = self
            .wraps
            .iter()
            .position(|&known| known == wrap)
            .unwrap_or_else(|| {
                let code = |wrap| match wrap {
                    Wrap::Repeat => 10497,
                    Wrap::Mirror => 33648,
                    Wrap::Clamp => 33071,
                };
                let [s, t] = wrap.map(code);
                self.samplers.push(json!({ "wrapS": s, "wrapT": t }));
                self.wraps.push(wrap);
                self.wraps.len() - 1
            });
        let texture = if self.images.list[image].format == Format::Webp {
            let name = "EXT_texture_webp";
            self.used.insert(name);
            self.required.insert(name);
            json!({ "sampler": sampler, "extensions": { name: { "source": image } } })
        } else {
            json!({ "sampler": sampler, "source": image })
        };
        self.textures.push(texture);
        self.known.push((image, wrap));
        self.known.len() - 1
    }
}

/// A size, then a turn from the first axis to the second. None for what is sheared.
pub(crate) fn turned(place: Affine2) -> Option<(f32, Vec2)> {
    let [x, y] = [place.matrix2.x_axis, place.matrix2.y_axis];
    if !place.is_finite() {
        return None;
    }
    if x.y == 0.0 && y.x == 0.0 {
        return Some((0.0, Vec2::new(x.x, y.y)));
    }
    let angle = x.y.atan2(x.x);
    let across = Vec2::new(-angle.sin(), angle.cos());
    let scale = Vec2::new(x.length(), y.dot(across));
    let is_sheared = (y - across * scale.y).length() > 1e-5 * y.length().max(1.0);
    (!is_sheared).then_some((angle, scale))
}

/// `KHR_texture_transform`: a size, a turn, then a move. None for what is sheared.
fn transform(place: Affine2) -> Option<Value> {
    let (turn, scale) = turned(place)?;
    // Counter-clockwise as the picture is seen, and V goes down.
    let turn = -turn;
    let mut transform =
        json!({ "offset": place.translation.to_array(), "scale": scale.to_array() });
    if turn != 0.0 {
        transform["rotation"] = json!(turn);
    }
    Some(transform)
}
