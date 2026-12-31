//! The materials and the pictures of an FBX file.
//!
//! FBX describes a plastic of the nineties, and each tool adds its own values to say more. The
//! library knows those of the common tools and gives them under the same names. Two things follow
//! the way Blender writes and reads: the roughness is `1 - sqrt(shininess) / 10`, and in a file of
//! Blender a picture replaces the value it is put on, which is there but means nothing. In a file
//! of another tool both count, and multiply each other.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use glam::{Affine2, DAffine2, DVec3};
use ufbx::{MaterialMap, Mesh, Scene, ShaderType, TextureType, WrapMode};

use super::geometry::uv_sets;
use super::{Reader, is_ours, place};
use crate::folder::{Folder, FolderError};
use crate::model::{
    Channel, FARTHEST, Found, Map, Material, Ranks, Texture, TextureSource, Transparency, Wrap,
};
use crate::report::{About, FindingKind, Findings, Problem, quoted};
use crate::textures::{Bare, Lost, file_name};

/// What the materials of the format have no place for, in a file of Kassets: how it is seen through,
/// `opaque`, `cutout` or `blend`.
pub(super) const TRANSPARENCY: &str = "KassetsTransparency";
/// The number of [`Transparency::Cutout`].
pub(super) const CUTOFF: &str = "KassetsCutoff";
pub(super) const TRANSMISSION: &str = "KassetsTransmission";
pub(super) const DOUBLE_SIDED: &str = "KassetsDoubleSided";

/// How strong the occlusion is. Its picture is put on it.
pub(crate) const OCCLUSION: &str = "KassetsOcclusion";

/// The pictures of the file, and which one each texture of the file shows.
pub(super) struct Textures {
    pub list: Vec<Texture>,
    of: HashMap<u32, usize>,
    /// Those that are not where the file says.
    pub lost: Vec<Lost>,
}

impl Reader<'_> {
    /// One texture for each picture: a file names the same one again for each of its uses.
    pub(super) fn textures(&mut self, folder: &Folder, from: &Path) -> Result<Textures, Problem> {
        let mut textures = Textures {
            list: Vec::new(),
            of: HashMap::new(),
            lost: Vec::new(),
        };
        let mut of_file = HashMap::new();
        for texture in &self.scene.textures {
            if texture.type_ != TextureType::File {
                continue;
            }
            let id = texture.element.typed_id;
            if texture.has_file
                && let Some(&known) = of_file.get(&texture.file_index)
            {
                textures.of.insert(id, known);
                continue;
            }
            let written = [&texture.relative_filename, &texture.absolute_filename];
            let written = written.into_iter().find(|path| !path.is_empty());
            let written = written.map_or("", |path| path.as_ref());
            let here = place("Texture", &texture.element);
            let source = if !texture.content.is_empty() {
                self.memory.take(&here, texture.content.len(), 1)?;
                TextureSource::Embedded(texture.content.to_vec().into())
            } else if written.is_empty() {
                let what = "the picture has neither a file nor data";
                self.findings.add(FindingKind::Damaged, here, what);
                TextureSource::Missing(String::new())
            } else {
                match folder.find(from, written) {
                    Ok(path) => TextureSource::File(path),
                    Err(error) => {
                        let kind = match error {
                            FolderError::Address | FolderError::Outside => FindingKind::Outside,
                            _ => FindingKind::NotFound,
                        };
                        let name = quoted(file_name(written));
                        textures.lost.push(Lost {
                            texture: textures.list.len(),
                            written: written.to_owned(),
                            kind,
                            place: here,
                            what: format!("the texture {name} is left out: {error}"),
                        });
                        TextureSource::Missing(written.to_owned())
                    }
                }
            };
            let index = textures.list.len();
            textures.list.push(Texture {
                name: picture_name(written)
                    .unwrap_or(&texture.element.name)
                    .to_owned(),
                found: matches!(source, TextureSource::File(_)).then_some(Found::Path),
                source,
            });
            textures.of.insert(id, index);
            if texture.has_file {
                of_file.insert(texture.file_index, index);
            }
        }
        Ok(textures)
    }

    /// The materials, and those the file gives no picture at all.
    pub(super) fn materials(&mut self, textures: &Textures) -> (Vec<Material>, Vec<Bare>) {
        let scene = self.scene;
        let users = users(scene);
        let mut ranks = Ranks::default();
        let mut materials = Vec::with_capacity(scene.materials.len());
        let mut bare = Vec::new();
        for material in &scene.materials {
            // One of Kassets that names none has none.
            if material.textures.is_empty() && !is_ours(scene) {
                bare.push(Bare {
                    material: materials.len(),
                    place: place("Material", &material.element),
                });
            }
            self.named.add(
                place("Material", &material.element),
                material.element.element_id,
                About::Material(materials.len()),
            );
            let users = users.get(&material.element.typed_id);
            let mut reader = MaterialReader {
                material,
                here: place("Material", &material.element),
                users: users.map(Vec::as_slice).unwrap_or_default(),
                textures,
                is_ours: is_ours(scene),
                used: HashSet::new(),
                findings: &mut self.findings,
            };
            let read = reader.read();
            reader.report_unused();
            let name = material.element.name.to_string();
            materials.push(Material {
                rank: ranks.next(None, &name),
                name,
                ..read
            });
        }
        (materials, bare)
    }
}

/// The meshes each material is on.
fn users(scene: &Scene) -> HashMap<u32, Vec<&Mesh>> {
    let mut users = HashMap::<u32, Vec<&Mesh>>::new();
    let mut known = HashSet::new();
    for node in &scene.nodes {
        let Some(mesh) = node.mesh.as_deref() else {
            continue;
        };
        for material in node.materials.iter().chain(mesh.materials.iter()) {
            let material = material.element.typed_id;
            if known.insert((material, mesh.element.typed_id)) {
                users.entry(material).or_default().push(mesh);
            }
        }
    }
    users
}

struct MaterialReader<'a> {
    material: &'a ufbx::Material,
    here: String,
    users: &'a [&'a Mesh],
    textures: &'a Textures,
    /// Whether Kassets wrote the file.
    is_ours: bool,
    /// The textures that have a role in what was read.
    used: HashSet<u32>,
    findings: &'a mut Findings,
}

impl MaterialReader<'_> {
    fn read(&mut self) -> Material {
        let material = self.material;
        let (pbr, fbx, features) = (&material.pbr, &material.fbx, &material.features);
        let neutral = Material::default();

        let base_color_map = self.map(&pbr.base_color, Channel::Rgb);
        let base_color = self.value(&pbr.base_color, &base_color_map);
        let base_color = base_color.map_or(neutral.base_color, |color| {
            (color * factor(&pbr.base_factor))
                .clamp(DVec3::ZERO, DVec3::ONE)
                .as_vec3()
        });

        let (opacity, opacity_map) = self.opacity(&base_color_map);
        let transparency = if opacity < 1.0 || opacity_map.is_some() {
            Transparency::Blend
        } else {
            Transparency::Opaque
        };
        let transmission = &pbr.transmission_factor;
        let is_glass = self.is_physical()
            && features.transmission.enabled
            && transmission.has_value
            && !transmission.feature_disabled;

        // Kassets puts the metal where Blender does. In the file of another tool, it is a reflection.
        let metalness = if self.is_ours {
            &fbx.reflection_factor
        } else {
            &pbr.metalness
        };
        let metallic_map = self.map(metalness, Channel::Red);
        let metallic = self.value(metalness, &metallic_map);
        let roughness_map = self.map(&pbr.roughness, Channel::Red);
        let roughness = match self.value(&pbr.roughness, &roughness_map) {
            Some(value) => share(value.x),
            // The library has turned the gloss into a roughness.
            None if pbr.glossiness.has_value => share(first(&pbr.roughness)),
            None if material.shader_type == ShaderType::FbxLambert => 1.0,
            None => neutral.roughness,
        };

        let emissive_map = self.map(&pbr.emission_color, Channel::Rgb);
        let emissive = self.value(&pbr.emission_color, &emissive_map);
        let emissive = emissive.unwrap_or(DVec3::ZERO) * factor(&pbr.emission_factor);

        let normal_map = self.map(&pbr.normal_map, Channel::Rgb);
        // Blender writes 0 where there is no picture.
        let writes_strength = self.is_blender() || self.is_ours;
        let strength = &fbx.bump_factor;
        let normal_scale = if normal_map.is_some() && writes_strength && strength.has_value {
            first(strength) as f32
        } else {
            1.0
        };
        let culls = features.double_sided.is_explicit && !features.double_sided.enabled;
        let read = Material {
            base_color,
            base_color_map,
            opacity,
            opacity_map,
            transparency,
            transmission: if is_glass {
                share(first(transmission))
            } else {
                0.0
            },
            metallic: metallic.map_or(neutral.metallic, |value| share(value.x)),
            metallic_map,
            roughness,
            roughness_map,
            normal_map,
            normal_scale: if normal_scale.is_finite() {
                normal_scale
            } else {
                1.0
            },
            occlusion_map: self.map(&pbr.ambient_occlusion, Channel::Red),
            emissive: emissive
                .clamp(DVec3::ZERO, DVec3::splat(f64::from(FARTHEST)))
                .as_vec3(),
            emissive_map,
            // The format shows both sides unless told otherwise.
            double_sided: !culls,
            ..neutral
        };
        if self.is_ours {
            self.with_ours(read)
        } else {
            read
        }
    }

    /// With what only a file of Kassets says. One that it does not say stays as it was read.
    fn with_ours(&mut self, read: Material) -> Material {
        let material = self.material;
        let occlusion = material.textures.iter();
        let occlusion = occlusion
            .map(|it| (&*it.material_prop == OCCLUSION, &*it.texture))
            .find(|(is_it, texture)| *is_it && texture.type_ == TextureType::File);
        let occlusion_map =
            occlusion.and_then(|(_, texture)| self.map_of(texture, texture, Channel::Red));
        let mut occlusion_map = occlusion_map.or(read.occlusion_map);
        let (mut roughness_map, mut metallic_map) = (read.roughness_map, read.metallic_map);
        // One picture on the three is read as glTF reads it, as Kassets writes it: see
        // `write::pictures::dressed`.
        if let (Some(occlusion), Some(roughness), Some(metal)) =
            (&mut occlusion_map, &mut roughness_map, &mut metallic_map)
            && occlusion.texture == roughness.texture
            && roughness.texture == metal.texture
        {
            occlusion.channel = Channel::Red;
            roughness.channel = Channel::Green;
            metal.channel = Channel::Blue;
        }
        let find = |name: &str| material.element.props.find_prop(name);
        let number = |name: &str| find(name).map(|found| found.value_vec4.x);
        let transparency = find(TRANSPARENCY).map(|found| found.value_str.to_string());
        Material {
            transparency: match transparency.as_deref() {
                Some("opaque") => Transparency::Opaque,
                Some("blend") => Transparency::Blend,
                Some("cutout") => {
                    let cutoff = number(CUTOFF).filter(|cutoff| cutoff.is_finite());
                    let cutoff = cutoff.unwrap_or(0.5) as f32;
                    Transparency::Cutout(cutoff.clamp(0.0, FARTHEST))
                }
                _ => read.transparency,
            },
            transmission: number(TRANSMISSION).map_or(read.transmission, share),
            double_sided: find(DOUBLE_SIDED)
                .map_or(read.double_sided, |found| found.value_int != 0),
            occlusion_strength: number(OCCLUSION).map_or(read.occlusion_strength, share),
            occlusion_map,
            roughness_map,
            metallic_map,
            ..read
        }
    }

    fn is_blender(&self) -> bool {
        self.material.shader_type == ShaderType::BlenderPhong
    }

    /// Whether the material has more than the old values of the format.
    fn is_physical(&self) -> bool {
        !matches!(
            self.material.shader_type,
            ShaderType::Unknown
                | ShaderType::FbxLambert
                | ShaderType::FbxPhong
                | ShaderType::BlenderPhong
        )
    }

    /// What multiplies the picture of a role, or the whole of the role when it has no picture.
    fn value(&self, map: &MaterialMap, picture: &Option<Map>) -> Option<DVec3> {
        if picture.is_some() && (self.is_blender() || !map.has_value) {
            return Some(DVec3::ONE);
        }
        map.has_value.then(|| color(map))
    }

    fn opacity(&mut self, base: &Option<Map>) -> (f32, Option<Map>) {
        let material = self.material;
        let (pbr, fbx) = (&material.pbr, &material.fbx);
        if self.is_blender() || self.is_physical() {
            let map = self.opacity_map(&pbr.opacity, base, true);
            let value = self.value(&pbr.opacity, &map);
            return (value.map_or(1.0, |value| share(mean(value))), map);
        }

        // The old way says how much is seen through, by a colour and a factor.
        let (tint, amount) = (&fbx.transparency_color, &fbx.transparency_factor);
        let map = self
            .opacity_map(tint, base, false)
            .or_else(|| self.opacity_map(amount, base, false));
        if map.is_some() {
            return (1.0, map);
        }
        let through = match (tint.has_value, amount.has_value) {
            (false, false) => 0.0,
            (true, _) => mean(color(tint)) * factor(amount),
            (false, true) => first(amount),
        };
        let opacity = share(1.0 - through);
        if opacity > 0.0 {
            return (opacity, None);
        }
        // Several tools write that everything is seen through when nothing is.
        if let Some(opacity) = material.element.props.find_prop("Opacity") {
            return (share(opacity.value_vec4.x), None);
        }
        let what = "a material through which everything is seen is shown opaque";
        self.findings.add(FindingKind::Damaged, &self.here, what);
        (1.0, None)
    }

    /// The opacity is in the alpha of the picture of the colour when it is the same one. Another
    /// picture is a grey one, and only `is_opacity` tells that its white is what is there.
    fn opacity_map(
        &mut self,
        map: &MaterialMap,
        base: &Option<Map>,
        is_opacity: bool,
    ) -> Option<Map> {
        let texture = self.picture(map)?;
        let picture = *self.textures.of.get(&texture.element.typed_id)?;
        if base.as_ref().is_some_and(|base| base.texture == picture) {
            return self.map(map, Channel::Alpha);
        }
        if is_opacity {
            self.map(map, Channel::Red)
        } else {
            None
        }
    }

    /// The texture of a role that is a file. One made of layers gives the first of them.
    fn picture<'m>(&self, map: &'m MaterialMap) -> Option<&'m ufbx::Texture> {
        let texture = map.texture.as_deref()?;
        if !map.texture_enabled || map.feature_disabled {
            return None;
        }
        match texture.type_ {
            TextureType::File => Some(texture),
            _ => texture.file_textures.first().map(|first| &**first),
        }
    }

    fn map(&mut self, map: &MaterialMap, channel: Channel) -> Option<Map> {
        let picture = self.picture(map)?;
        self.map_of(map.texture.as_deref()?, picture, channel)
    }

    /// `picture` is the file that shows `outer`, which may be made of several.
    fn map_of(
        &mut self,
        outer: &ufbx::Texture,
        picture: &ufbx::Texture,
        channel: Channel,
    ) -> Option<Map> {
        let texture = *self.textures.of.get(&picture.element.typed_id)?;
        if outer.type_ != TextureType::File {
            let what = "a picture made of several is not read: the first one is shown";
            self.findings.add(FindingKind::NotRead, &self.here, what);
        }
        self.used.insert(outer.element.typed_id);
        Some(Map {
            texture,
            channel,
            uv_set: self.uv_set(&picture.uv_set),
            uv_transform: self.uv_transform(picture),
            wrap: [wrap(picture.wrap_u), wrap(picture.wrap_v)],
        })
    }

    /// A texture names its coordinates, the meshes number them.
    fn uv_set(&mut self, name: &str) -> usize {
        // What the tools write when they have no name to give.
        if name.is_empty() || name == "default" {
            return 0;
        }
        let place = |mesh: &&Mesh| uv_sets(mesh).position(|set| &*set.name == name);
        let mut places = self.users.iter().filter_map(place);
        let found = places.next();
        let is_clear = match found {
            Some(found) => places.all(|other| other == found),
            None => self.users.iter().all(|mesh| uv_sets(mesh).count() < 2),
        };
        if !is_clear {
            let name = quoted(name);
            let what = format!("the texture coordinates {name} are not in all the meshes");
            self.findings.add(FindingKind::Damaged, &self.here, what);
        }
        found.unwrap_or(0)
    }

    fn uv_transform(&mut self, texture: &ufbx::Texture) -> Affine2 {
        if !texture.has_uv_transform {
            return Affine2::IDENTITY;
        }
        let m = &texture.uv_to_texture;
        let change = DAffine2::from_cols_array(&[m.m00, m.m10, m.m01, m.m11, m.m03, m.m13]);
        // V goes up in FBX, and down in the model.
        let flip = DAffine2::from_cols_array(&[1.0, 0.0, 0.0, -1.0, 0.0, 1.0]);
        let change = (flip * change * flip).as_affine2();
        if !change.is_finite() {
            let what = "the place of a picture is not a number: it is ignored";
            self.findings.add(FindingKind::Damaged, &self.here, what);
            return Affine2::IDENTITY;
        }
        change
    }

    fn report_unused(&mut self) {
        let material = self.material;
        for texture in &material.textures {
            if !self.used.contains(&texture.texture.element.typed_id) {
                let role = quoted(&texture.material_prop);
                let what = format!("the picture of {role} is not read");
                self.findings.add(FindingKind::NotRead, &self.here, what);
            }
        }
    }
}

fn wrap(mode: WrapMode) -> Wrap {
    match mode {
        WrapMode::Repeat => Wrap::Repeat,
        WrapMode::Clamp => Wrap::Clamp,
    }
}

fn first(map: &MaterialMap) -> f64 {
    map.value_vec4.x
}

/// A factor that the file leaves out changes nothing.
fn factor(map: &MaterialMap) -> f64 {
    if map.has_value { first(map) } else { 1.0 }
}

/// The value as a colour: a single number is a grey.
fn color(map: &MaterialMap) -> DVec3 {
    let v = &map.value_vec4;
    if map.value_components <= 1 {
        DVec3::splat(v.x)
    } else {
        DVec3::new(v.x, v.y, v.z)
    }
}

fn mean(color: DVec3) -> f64 {
    color.element_sum() / 3.0
}

/// A value of a material, between 0 and 1.
fn share(value: f64) -> f32 {
    if value.is_nan() {
        return 0.0;
    }
    value.clamp(0.0, 1.0) as f32
}

/// The file name of a path, without its extension.
fn picture_name(path: &str) -> Option<&str> {
    let name = path.rsplit(['/', '\\']).next()?;
    let name = name.rsplit_once('.').map_or(name, |(name, _)| name);
    (!name.is_empty()).then_some(name)
}
