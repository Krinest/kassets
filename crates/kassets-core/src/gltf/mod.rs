//! Reads glTF 2.0: `.glb`, and `.gltf` with its data beside it or inside it.
//!
//! What cannot be shown but leaves the rest right is a finding. What contradicts itself is an
//! error: a model half read would be shown as if it were whole.

mod data;
mod json;

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::Path;

use glam::{Affine2, Mat4, Quat, Vec2, Vec3, Vec4};
use percent_encoding::percent_decode_str;
use serde::Deserialize;
use serde_json::value::RawValue;

use self::data::{Data, Fail, data_uri};
use self::json::{Root, TextureInfo};
use crate::folder::{Folder, FolderError};
use crate::glb::VOLUME;
use crate::glb::disk::GENERATOR;
use crate::lfs;
use crate::memory::Memory;
use crate::model::{
    Channel, DEEPEST, FARTHEST, Found, Map, Material, Mesh, Model, Part, Ranks, RawPart, Surface,
    Texture, TextureSource, Transparency, WRONG_VOLUME, Wrap, mend_colours, take_volumes, too_deep,
    tree, volume_of,
};
use crate::report::{
    About, FindingKind, Findings, Naming, Problem, ReadErrorKind, quoted, shortened,
};
use crate::solids::grouped;
use crate::textures::{Bare, Draft, Lost, file_name};
use crate::{Limits, Sources};

/// The extensions that are read.
const READ: [&str; 6] = [
    "EXT_texture_webp",
    "KHR_materials_emissive_strength",
    "KHR_materials_transmission",
    "KHR_mesh_quantization",
    "KHR_node_visibility",
    "KHR_texture_transform",
];

/// The extensions that are not read, and what uses them is left out.
const LEFT_OUT: [&str; 4] = [
    "EXT_meshopt_compression",
    "KHR_draco_mesh_compression",
    "KHR_meshopt_compression",
    "KHR_texture_basisu",
];

/// The other extensions of the materials change the look, never the shape: the rest is shown.
const LOOK: &str = "KHR_materials_";

/// The lights of the file are not read either: Kassets has its own.
const LIGHTS: &str = "KHR_lights_punctual";

/// The JSON values a file may hold. A few bytes of JSON can take a hundred times more in memory.
const MOST_VALUES: usize = 2_000_000;

pub(crate) fn read(
    folder: &Folder,
    file: &Path,
    bytes: &[u8],
    limits: &Limits,
    sources: &mut Sources,
) -> Result<Draft, Problem> {
    let (text, binary) = if bytes.starts_with(b"glTF") {
        chunks(bytes)?
    } else {
        (bytes, None)
    };
    let root = parse(text)?;
    let mut findings = Findings::default();
    check_extensions(&root, &mut findings)?;

    let from = file.parent().unwrap_or(folder.root());
    let mut memory = Memory {
        left: limits.memory,
    };
    let buffers = buffers(&root, binary, folder, from, limits, &mut memory, sources)?;
    let data = Data {
        root: &root,
        buffers,
        memory,
    };
    let mut reader = Reader {
        root: &root,
        data,
        findings,
        limits,
        lost: Vec::new(),
        part_of_node: HashMap::new(),
        part_of_mesh: HashMap::new(),
        hides_a_mesh: false,
    };
    let textures = reader.textures(folder, from)?;
    let (materials, bare) = reader.materials()?;
    let (parts, meshes) = reader.parts()?;
    reader.report_what_is_not_read();
    let hides_all = meshes.is_empty() && reader.hides_a_mesh;
    Ok(Draft {
        model: Model {
            parts,
            meshes,
            materials,
            textures,
            animated: !root.animations.is_empty() && !hides_all,
            zones: None,
            dressed: Vec::new(),
        },
        findings: reader.findings,
        lost: reader.lost,
        bare,
        about: about(reader.part_of_node, reader.part_of_mesh),
    })
}

/// What a place is in the model: `nodes[3]`, `materials[0]`, or `meshes[2].primitives[0]`, which is
/// at the first part that shows it.
fn about(part_of_node: HashMap<usize, usize>, part_of_mesh: HashMap<usize, usize>) -> Naming {
    Box::new(move |place| {
        let (list, rest) = place.split_once('[')?;
        let index = rest.split_once(']')?.0.parse().ok()?;
        match list {
            "materials" => Some(About::Material(index)),
            "nodes" => part_of_node.get(&index).copied().map(About::Part),
            "meshes" => part_of_mesh.get(&index).copied().map(About::Part),
            _ => None,
        }
    })
}

/// The files where a `.gltf` has its data, as it writes them. Nothing for what is not one.
pub(crate) fn data_files(text: &[u8]) -> Vec<String> {
    let buffers = parse(text).map(|root| root.buffers).unwrap_or_default();
    buffers.into_iter().filter_map(|it| it.uri).collect()
}

/// The JSON of a GLB file, and its binary part.
fn chunks(bytes: &[u8]) -> Result<(&[u8], Option<&[u8]>), Problem> {
    let cut = |place: &str| Problem::damaged(place, "the file is cut");
    let number = |at: usize| {
        let bytes = bytes.get(at..at + 4)?;
        Some(u32::from_le_bytes(bytes.try_into().ok()?))
    };
    let version = number(4).ok_or_else(|| cut("header"))?;
    if version != 2 {
        let what = format!("version {version} of GLB is not read");
        return Err(Problem::new(ReadErrorKind::NotRead, "header", what));
    }
    let length = number(8).ok_or_else(|| cut("header"))? as usize;
    if length > bytes.len() {
        let what = format!(
            "the file is cut: it has {} bytes of {}",
            grouped(bytes.len() as u64),
            grouped(length as u64)
        );
        return Err(Problem::damaged("header", what));
    }
    let chunk = |at: usize| {
        let size = number(at)? as usize;
        let kind = bytes.get(at + 4..at + 8)?;
        let start = at + 8;
        let end = start.checked_add(size).filter(|&end| end <= length)?;
        Some((kind, &bytes[start..end], end))
    };
    let (kind, text, end) = chunk(12).ok_or_else(|| cut("JSON chunk"))?;
    if kind != b"JSON" {
        return Err(Problem::damaged("first chunk", "it is not the JSON one"));
    }
    if end == length {
        return Ok((text, None));
    }
    let (kind, binary, _) = chunk(end).ok_or_else(|| cut("binary chunk"))?;
    Ok((text, (kind == b"BIN\0").then_some(binary)))
}

fn parse(text: &[u8]) -> Result<Root, Problem> {
    if values(text) > MOST_VALUES {
        let what = format!("it holds more than {} values", grouped(MOST_VALUES as u64));
        return Err(Problem::new(ReadErrorKind::TooLarge, "JSON", what));
    }
    let root: Root = serde_json::from_slice(text).map_err(|error| {
        // What the parser found there may be a string of any length.
        let (line, column) = (error.line(), error.column());
        let said = error.to_string();
        let end = format!(" at line {line} column {column}");
        let said = shortened(said.strip_suffix(&end).unwrap_or(&said));
        let what = format!("it is not valid at line {line}, column {column}: {said}");
        Problem::damaged("JSON", what)
    })?;
    let version = root.asset.min_version.as_ref();
    let version = version.unwrap_or(&root.asset.version);
    let readable = match root.asset.min_version {
        Some(_) => version == "2.0",
        None => version.split('.').next() == Some("2"),
    };
    if !readable {
        let what = format!("version {} of glTF is not read", quoted(version));
        return Err(Problem::new(ReadErrorKind::NotRead, "asset", what));
    }
    Ok(root)
}

/// About how many values a JSON text holds, without reading it.
fn values(text: &[u8]) -> usize {
    let (mut count, mut in_string, mut escaped) = (0, false, false);
    for &byte in text {
        match byte {
            _ if escaped => escaped = false,
            b'\\' if in_string => escaped = true,
            b'"' => in_string = !in_string,
            b',' | b'[' | b'{' if !in_string => count += 1,
            _ => {}
        }
    }
    count
}

fn check_extensions(root: &Root, findings: &mut Findings) -> Result<(), Problem> {
    for (index, name) in root.extensions_required.iter().enumerate() {
        let known = READ.contains(&name.as_str()) || LEFT_OUT.contains(&name.as_str());
        if !known && name != LIGHTS && !name.starts_with(LOOK) {
            let place = format!("extensionsRequired[{index}]");
            let what = format!("the model needs {}, which is not read", quoted(name));
            return Err(Problem::new(ReadErrorKind::NotRead, place, what));
        }
    }
    for (index, name) in root.extensions_used.iter().enumerate() {
        // Those that are left out are reported where they are met.
        if !READ.contains(&name.as_str()) && !LEFT_OUT.contains(&name.as_str()) {
            let place = format!("extensionsUsed[{index}]");
            let what = format!("{} is not read", quoted(name));
            findings.add(FindingKind::NotRead, place, what);
        }
    }
    // A file that needs them has to say it uses them too, and may not.
    let needed = root.extensions_required.iter().position(|n| n == LIGHTS);
    if let Some(index) = needed
        && !root.extensions_used.iter().any(|n| n == LIGHTS)
    {
        let place = format!("extensionsRequired[{index}]");
        let what = format!("{} is not read", quoted(LIGHTS));
        findings.add(FindingKind::NotRead, place, what);
    }
    Ok(())
}

fn buffers<'a>(
    root: &Root,
    binary: Option<&'a [u8]>,
    folder: &Folder,
    from: &Path,
    limits: &Limits,
    memory: &mut Memory,
    sources: &mut Sources,
) -> Result<Vec<Option<Cow<'a, [u8]>>>, Problem> {
    let mut buffers = Vec::with_capacity(root.buffers.len());
    for (index, buffer) in root.buffers.iter().enumerate() {
        let place = format!("buffers[{index}]");
        let bytes = match (&buffer.uri, binary) {
            (Some(uri), _) => {
                if let Some(bytes) = data_uri(uri) {
                    let bytes = bytes.map_err(|what| Problem::damaged(&place, what))?;
                    memory.take(&place, bytes.len(), 1)?;
                    Cow::Owned(bytes)
                } else {
                    let error = |error| {
                        let mut problem = Problem::file(&place, error);
                        problem.what = format!("{}: {}", quoted(uri), problem.what);
                        problem
                    };
                    let found = folder.find_uri(from, uri);
                    match &found {
                        Ok(path) => sources.files.push(path.clone()),
                        Err(_) => sources.missing.push(uri.clone()),
                    }
                    let path = found.map_err(error)?;
                    let most = limits.file.min(memory.left);
                    let bytes = folder.read(&path, most).map_err(error)?;
                    memory.take(&place, bytes.len(), 1)?;
                    if lfs::is_pointer(&bytes) {
                        let what = format!("{}: {}", quoted(uri), lfs::NOT_DOWNLOADED);
                        return Err(Problem::new(ReadErrorKind::Unreadable, place, what));
                    }
                    Cow::Owned(bytes)
                }
            }
            (None, Some(binary)) if index == 0 && !buffer.extensions.is_used() => {
                Cow::Borrowed(binary)
            }
            (None, _) => {
                buffers.push(None);
                continue;
            }
        };
        if bytes.len() < buffer.byte_length {
            let (found, wanted) = (bytes.len(), buffer.byte_length);
            let what = format!(
                "its data is cut: it has {} bytes of {}",
                grouped(found as u64),
                grouped(wanted as u64)
            );
            return Err(Problem::damaged(place, what));
        }
        buffers.push(Some(bytes));
    }
    Ok(buffers)
}

struct Reader<'a> {
    root: &'a Root,
    data: Data<'a>,
    findings: Findings,
    limits: &'a Limits,
    /// The pictures that are not where the file says.
    lost: Vec<Lost>,
    /// The part each node became, and the first one that shows each mesh.
    part_of_node: HashMap<usize, usize>,
    part_of_mesh: HashMap<usize, usize>,
    /// Whether a node that is not visible has a mesh.
    hides_a_mesh: bool,
}

impl Reader<'_> {
    /// One texture for each image of the file, in the same order.
    fn textures(&mut self, folder: &Folder, from: &Path) -> Result<Vec<Texture>, Problem> {
        let mut textures = Vec::with_capacity(self.root.images.len());
        for (index, image) in self.root.images.iter().enumerate() {
            let place = format!("images[{index}]");
            let source = match (&image.uri, image.buffer_view) {
                (_, Some(view)) => {
                    let bytes = match self.data.view(view, &place) {
                        Ok(bytes) => bytes.to_vec(),
                        Err(Fail::Wrong(problem)) => return Err(problem),
                        Err(Fail::Compressed) => {
                            let what = "a compressed picture is left out";
                            self.findings.add(FindingKind::NotRead, place, what);
                            textures.push(Texture {
                                name: image.name.clone().unwrap_or_default(),
                                source: TextureSource::Missing(String::new()),
                                found: None,
                            });
                            continue;
                        }
                    };
                    self.data.memory.take(&place, bytes.len(), 1)?;
                    TextureSource::Embedded(bytes.into())
                }
                (Some(uri), None) => match data_uri(uri) {
                    Some(Ok(bytes)) => {
                        self.data.memory.take(&place, bytes.len(), 1)?;
                        TextureSource::Embedded(bytes.into())
                    }
                    Some(Err(what)) => {
                        self.findings.add(FindingKind::Damaged, place, what);
                        TextureSource::Missing(String::new())
                    }
                    None => match folder.find_uri(from, uri) {
                        Ok(path) => TextureSource::File(path),
                        Err(error) => {
                            let kind = match error {
                                FolderError::Address | FolderError::Outside => FindingKind::Outside,
                                _ => FindingKind::NotFound,
                            };
                            let written = percent_decode_str(uri).decode_utf8_lossy().into_owned();
                            let name = quoted(file_name(&written));
                            self.lost.push(Lost {
                                texture: index,
                                written,
                                kind,
                                place,
                                what: format!("the texture {name} is left out: {error}"),
                            });
                            TextureSource::Missing(uri.clone())
                        }
                    },
                },
                (None, None) => {
                    let what = "the picture has neither a file nor data";
                    self.findings.add(FindingKind::Damaged, place, what);
                    TextureSource::Missing(String::new())
                }
            };
            textures.push(Texture {
                name: image.name.clone().unwrap_or_default(),
                found: matches!(source, TextureSource::File(_)).then_some(Found::Path),
                source,
            });
        }
        Ok(textures)
    }

    /// The materials, and those the file gives no picture at all.
    fn materials(&mut self) -> Result<(Vec<Material>, Vec<Bare>), Problem> {
        let root = self.root;
        let mut ranks = Ranks::default();
        let mut materials = Vec::with_capacity(root.materials.len());
        let mut bare = Vec::new();
        for (index, material) in root.materials.iter().enumerate() {
            let place = format!("materials[{index}]");
            if !has_pictures(material) {
                bare.push(Bare {
                    material: index,
                    place: place.clone(),
                });
            }
            let pbr = &material.pbr_metallic_roughness;
            let extensions = &material.extensions;

            let base_color_map = self.map(&pbr.base_color_texture, Channel::Rgb, &place)?;
            let packed = &pbr.metallic_roughness_texture;
            let roughness_map = self.map(packed, Channel::Green, &place)?;
            let metallic_map = roughness_map.clone().map(|map| Map {
                channel: Channel::Blue,
                ..map
            });

            let transparency = match material.alpha_mode.as_deref() {
                None | Some("OPAQUE") => Transparency::Opaque,
                Some("MASK") => {
                    let cutoff = material.alpha_cutoff.filter(|cutoff| cutoff.is_finite());
                    Transparency::Cutout(cutoff.unwrap_or(0.5))
                }
                Some("BLEND") => Transparency::Blend,
                Some(other) => {
                    let what = format!("{} is not a kind of transparency", quoted(other));
                    self.findings.add(FindingKind::Damaged, &place, what);
                    Transparency::Opaque
                }
            };
            let [red, green, blue, alpha] = pbr.base_color_factor.unwrap_or([1.0; 4]);
            // An opaque material may keep anything in its alpha: it means nothing.
            let (opacity, opacity_map) = match transparency {
                Transparency::Opaque => (1.0, None),
                _ => {
                    let map = base_color_map.clone().map(|map| Map {
                        channel: Channel::Alpha,
                        ..map
                    });
                    (share(alpha), map)
                }
            };

            let transmission = extensions.transmission.as_ref();
            if transmission.is_some_and(|t| t.transmission_texture.is_some()) {
                let what = "the picture of what light goes through is not read";
                self.findings.add(FindingKind::NotRead, &place, what);
            }
            let strength = extensions.emissive_strength.as_ref();
            let strength = strength.and_then(|e| e.emissive_strength).unwrap_or(1.0);
            let strength = strength.clamp(0.0, FARTHEST);
            let emissive = material.emissive_factor.unwrap_or_default().map(share);

            let name = material.name.clone().unwrap_or_default();
            materials.push(Material {
                rank: ranks.next(None, &name),
                name,
                base_color: Vec3::new(share(red), share(green), share(blue)),
                base_color_map,
                opacity,
                opacity_map,
                transparency,
                transmission: transmission.map_or(0.0, |t| share(t.transmission_factor)),
                metallic: share(pbr.metallic_factor.unwrap_or(1.0)),
                metallic_map,
                roughness: share(pbr.roughness_factor.unwrap_or(1.0)),
                roughness_map,
                normal_map: self.map(&material.normal_texture, Channel::Rgb, &place)?,
                normal_scale: finite(material.normal_texture.as_ref().and_then(|t| t.scale)),
                occlusion_map: self.map(&material.occlusion_texture, Channel::Red, &place)?,
                occlusion_strength: material
                    .occlusion_texture
                    .as_ref()
                    .and_then(|t| t.strength)
                    .map_or(1.0, share),
                emissive: Vec3::from_array(emissive) * strength,
                emissive_map: self.map(&material.emissive_texture, Channel::Rgb, &place)?,
                double_sided: material.double_sided,
                is_apart: false,
            });
        }
        Ok((materials, bare))
    }

    fn map(
        &mut self,
        info: &Option<TextureInfo>,
        channel: Channel,
        place: &str,
    ) -> Result<Option<Map>, Problem> {
        let Some(info) = info else { return Ok(None) };
        let missing = |list: &str, index: usize| {
            let what = format!("it uses {list}[{index}], which does not exist");
            Problem::damaged(place, what)
        };
        let texture = self.root.textures.get(info.index);
        let texture = texture.ok_or_else(|| missing("textures", info.index))?;
        let webp = texture.extensions.webp.as_ref().and_then(|w| w.source);
        let Some(source) = texture.source.or(webp) else {
            let place = format!("textures[{}]", info.index);
            let what = "a picture of a kind that is not read is left out";
            self.findings.add(FindingKind::NotRead, place, what);
            return Ok(None);
        };
        if source >= self.root.images.len() {
            return Err(missing("images", source));
        }
        let wrap = match texture.sampler {
            Some(index) => {
                let sampler = self.root.samplers.get(index);
                let sampler = sampler.ok_or_else(|| missing("samplers", index))?;
                [wrap(sampler.wrap_s), wrap(sampler.wrap_t)]
            }
            None => [Wrap::Repeat; 2],
        };

        let mut uv_set = info.tex_coord;
        let mut uv_transform = Affine2::IDENTITY;
        if let Some(change) = &info.extensions.transform {
            uv_set = change.tex_coord.unwrap_or(uv_set);
            uv_transform = Affine2::from_scale_angle_translation(
                Vec2::from_array(change.scale.unwrap_or([1.0; 2])),
                // Counter-clockwise as the picture is seen, and V goes down.
                -change.rotation,
                Vec2::from_array(change.offset),
            );
            if !uv_transform.is_finite() {
                let what = "the place of a picture is not a number: it is ignored";
                self.findings.add(FindingKind::Damaged, place, what);
                uv_transform = Affine2::IDENTITY;
            }
        }
        Ok(Some(Map {
            texture: source,
            channel,
            uv_set,
            uv_transform,
            wrap,
        }))
    }

    /// The tree of the shown scene, and the meshes it uses.
    fn parts(&mut self) -> Result<(Vec<Part>, Vec<Mesh>), Problem> {
        let root = self.root;
        let nodes = &root.nodes;
        let mut raw: Vec<RawPart> = Vec::new();
        // The node each part comes from, for the errors.
        let mut origin = Vec::new();
        let mut meshes = Vec::new();
        let mut mesh_index = vec![None; root.meshes.len()];
        let mut seen = vec![false; nodes.len()];
        let mut triangles = 0_u64;
        // The objects whose mesh is a volume.
        let mut marked = Vec::new();

        // The last one is the next: the children are pushed backwards.
        let mut next: Vec<(usize, Option<usize>, u32)> = Vec::new();
        next.extend(self.roots()?.into_iter().rev().map(|node| (node, None, 1)));
        while let Some((index, parent, depth)) = next.pop() {
            let place = format!("nodes[{index}]");
            let Some(node) = nodes.get(index) else {
                return Err(Problem::damaged(place, "it is used but does not exist"));
            };
            if std::mem::replace(&mut seen[index], true) {
                let what = "it is in the tree twice, or contains itself";
                return Err(Problem::damaged(place, what));
            }
            if depth > DEEPEST {
                return Err(Problem::new(ReadErrorKind::TooLarge, place, too_deep()));
            }
            let is_visible = node.is_visible().unwrap_or_else(|| {
                let what = "whether a node is visible is not true or false: it is taken as visible";
                self.findings.add(FindingKind::Damaged, &place, what);
                true
            });
            let hidden = !is_visible || parent.is_some_and(|parent| raw[parent].hidden);
            if hidden {
                let what = "a node that is not visible is left out";
                self.findings.add(FindingKind::NotRead, &place, what);
            }
            if node.skin.is_some() && !hidden {
                let what = "the skeleton is not read: the mesh is shown as it was modelled";
                self.findings.add(FindingKind::NotRead, &place, what);
            }
            let mesh = match node.mesh {
                Some(mesh) => {
                    let Some(&known) = mesh_index.get(mesh) else {
                        let what = format!("it uses meshes[{mesh}], which does not exist");
                        return Err(Problem::damaged(place, what));
                    };
                    if hidden {
                        self.hides_a_mesh = true;
                        Some(mesh)
                    } else {
                        let known: usize = match known {
                            Some(known) => known,
                            None => {
                                meshes.push(self.mesh(mesh)?);
                                meshes.len() - 1
                            }
                        };
                        mesh_index[mesh] = Some(known);
                        triangles += meshes[known].triangle_count() as u64;
                        self.check_triangles(triangles, &place)?;
                        Some(known)
                    }
                }
                None => None,
            };
            let (volume, is_volume) = if hidden {
                (None, false)
            } else {
                self.volume(node, &place)
            };
            let part = raw.len();
            if is_volume {
                marked.push(part);
            }
            raw.push(RawPart {
                name: node.name.clone().unwrap_or_default(),
                parent,
                local: local(node).map_err(|what| Problem::damaged(&place, what))?,
                mesh,
                hidden,
                volume,
            });
            origin.push(index);
            let children = node.children.iter().rev();
            next.extend(children.map(|&child| (child, Some(part), depth + 1)));
        }
        // What shows nothing in a file of Kassets was a part when it was written.
        let is_ours = root.asset.generator == GENERATOR;
        let (mut parts, part_of) = tree(raw, is_ours).map_err(|part| {
            let what = "its place is not a number, or is far too large";
            Problem::damaged(format!("nodes[{}]", origin[part]), what)
        })?;
        let memory = &mut self.data.memory;
        take_volumes(&mut parts, &mut meshes, &part_of, &marked, memory)?;
        for (node, part) in origin.into_iter().zip(part_of) {
            let Some(part) = part else { continue };
            self.part_of_node.insert(node, part);
            if let Some(mesh) = nodes[node].mesh {
                self.part_of_mesh.entry(mesh).or_insert(part);
            }
        }
        Ok((parts, meshes))
    }

    /// The box that a node carries, when it says one that is right, and whether its mesh is a volume.
    fn volume(&mut self, node: &json::Node, place: &str) -> (Option<Vec3>, bool) {
        let Some(said) = node.extras.as_deref().and_then(said_volume) else {
            return (None, false);
        };
        let is_mark = said.get().trim() == "true";
        if !node.children.is_empty() || (node.mesh.is_some() && !is_mark) {
            let what = "a volume on a node that shows a mesh or holds others is left out: a volume \
                        is a point";
            self.findings.add(FindingKind::NotRead, place, what);
            return (None, false);
        }
        if is_mark && node.mesh.is_some() {
            return (None, true);
        }
        let sides = serde_json::from_str::<[f64; 3]>(said.get()).ok();
        let volume = sides.and_then(volume_of);
        if volume.is_none() {
            self.findings.add(FindingKind::Damaged, place, WRONG_VOLUME);
        }
        (volume, false)
    }

    fn roots(&mut self) -> Result<Vec<usize>, Problem> {
        let scenes = &self.root.scenes;
        if scenes.is_empty() {
            let mut is_child = vec![false; self.root.nodes.len()];
            for &child in self.root.nodes.iter().flat_map(|node| &node.children) {
                if let Some(is_child) = is_child.get_mut(child) {
                    *is_child = true;
                }
            }
            let roots: Vec<usize> = (0..is_child.len()).filter(|&i| !is_child[i]).collect();
            if roots.is_empty() && !is_child.is_empty() {
                return Err(Problem::damaged("nodes", "the tree has no root"));
            }
            return Ok(roots);
        }
        if scenes.len() > 1 {
            let what = "only one scene of the file is shown";
            self.findings.add(FindingKind::NotRead, "scenes", what);
        }
        let shown = self.root.scene.unwrap_or(0);
        let scene = scenes.get(shown).ok_or_else(|| {
            let what = format!("it uses scenes[{shown}], which does not exist");
            Problem::damaged("scene", what)
        })?;
        Ok(scene.nodes.clone())
    }

    fn check_triangles(&self, count: u64, place: &str) -> Result<(), Problem> {
        let most = self.limits.triangles;
        if count > most {
            let what = format!("the model has more than {} triangles", grouped(most));
            return Err(Problem::new(ReadErrorKind::TooLarge, place, what));
        }
        Ok(())
    }

    fn mesh(&mut self, index: usize) -> Result<Mesh, Problem> {
        let root = self.root;
        let mesh = &root.meshes[index];
        let mut surfaces = Vec::with_capacity(mesh.primitives.len());
        for (number, primitive) in mesh.primitives.iter().enumerate() {
            let place = format!("meshes[{index}].primitives[{number}]");
            match self.surface(primitive, &place) {
                Ok(Some(surface)) => surfaces.push(surface),
                Ok(None) => {}
                Err(Fail::Wrong(problem)) => return Err(problem),
                Err(Fail::Compressed) => {
                    let what = "compressed geometry (Draco, meshopt) is left out";
                    self.findings.add(FindingKind::NotRead, place, what);
                }
            }
        }
        Ok(Mesh {
            name: mesh.name.clone().unwrap_or_default(),
            surfaces,
        })
    }

    /// None when there is nothing to show, which is then reported.
    fn surface(
        &mut self,
        primitive: &json::Primitive,
        place: &str,
    ) -> Result<Option<Surface>, Fail> {
        let mode = primitive.mode.unwrap_or(4);
        if mode < 4 {
            let what = "points and lines are left out";
            self.findings.add(FindingKind::NotRead, place, what);
            return Ok(None);
        }
        if let Some(material) = primitive.material
            && material >= self.root.materials.len()
        {
            let what = format!("it uses materials[{material}], which does not exist");
            return Err(Problem::damaged(place, what).into());
        }
        let attribute = |name: &str| primitive.attributes.get(name).copied();
        let position = attribute("POSITION");
        if primitive.extensions.draco.is_some() {
            // A file may keep the same geometry uncompressed, for those who do not read Draco.
            let accessor = position.and_then(|index| self.root.accessors.get(index));
            if accessor.is_none_or(|a| a.buffer_view.is_none() && a.sparse.is_none()) {
                return Err(Fail::Compressed);
            }
        }
        let Some(position) = position else {
            let what = "a surface without positions is left out";
            self.findings.add(FindingKind::Damaged, place, what);
            return Ok(None);
        };

        let at = format!("{place}.attributes.POSITION");
        let positions: Vec<Vec3> = vectors(self.data.floats::<3>(position, "VEC3", &at)?);
        let is_near = |p: &Vec3| p.to_array().iter().all(|v| v.abs() <= FARTHEST);
        if !positions.iter().all(is_near) {
            let what = "a position is not a number, or is far too large";
            return Err(Problem::damaged(at, what).into());
        }

        let at = format!("{place}.indices");
        let corners = match primitive.indices {
            Some(index) => Some(self.data.indices(index, &at)?),
            None => None,
        };
        let count = corners.as_ref().map_or(positions.len(), Vec::len);
        if let Some(wrong) = corners
            .iter()
            .flatten()
            .find(|&&index| index as usize >= positions.len())
        {
            let what = format!(
                "vertex {wrong} does not exist: there are {}",
                grouped(positions.len() as u64)
            );
            return Err(Problem::damaged(at, what).into());
        }
        let shown = match mode {
            4 if !count.is_multiple_of(3) => {
                let what = format!(
                    "{} corners do not make whole triangles",
                    grouped(count as u64)
                );
                return Err(Problem::damaged(at, what).into());
            }
            4 => count / 3,
            5 | 6 => count.saturating_sub(2),
            _ => {
                let what = format!("{mode} is not a kind of surface");
                return Err(Problem::damaged(place, what).into());
            }
        };
        // Kept, they would be counted again for each part: a small file can have a hundred thousand
        // of both.
        if shown == 0 {
            let what = "a surface without triangles is left out";
            self.findings.add(FindingKind::Damaged, place, what);
            return Ok(None);
        }
        self.check_triangles(shown as u64, place)?;
        self.data.memory.take(place, shown, size_of::<[u32; 3]>())?;
        let corner = |at: usize| match &corners {
            Some(corners) => corners[at],
            None => at as u32,
        };
        let triangles = (0..shown).map(|t| {
            let corners = match mode {
                4 => [3 * t, 3 * t + 1, 3 * t + 2],
                // One triangle out of two of a strip is turned, to face the same way.
                5 if t % 2 == 1 => [t, t + 2, t + 1],
                5 => [t, t + 1, t + 2],
                _ => [t + 1, t + 2, 0],
            };
            corners.map(corner)
        });

        let mut surface = Surface {
            material: primitive.material,
            triangles: triangles.collect(),
            positions,
            ..Surface::default()
        };
        while let Some(index) = attribute(&format!("TEXCOORD_{}", surface.uv_sets.len())) {
            let at = format!("{place}.attributes.TEXCOORD_{}", surface.uv_sets.len());
            let mut set: Vec<Vec2> = vectors(self.data.floats::<2>(index, "VEC2", &at)?);
            same_length(&set, &surface, &at)?;
            let mut wrong = false;
            for uv in set.iter_mut().filter(|uv| !uv.is_finite()) {
                *uv = Vec2::ZERO;
                wrong = true;
            }
            if wrong {
                let what = "texture coordinates that are not numbers are replaced by 0";
                self.findings.add(FindingKind::Damaged, at, what);
            }
            surface.uv_sets.push(set);
        }
        if let Some(index) = attribute("COLOR_0") {
            let at = format!("{place}.attributes.COLOR_0");
            surface.colours = self.colours(index, &at)?;
            same_length(&surface.colours, &surface, &at)?;
            for what in mend_colours(&mut surface.colours).into_iter().flatten() {
                self.findings.add(FindingKind::Damaged, at.as_str(), what);
            }
        }
        self.directions(primitive, &mut surface, place)?;

        if attribute("COLOR_1").is_some() {
            let what = "only the first colours of the corners are read";
            self.findings.add(FindingKind::NotRead, place, what);
        }
        if !primitive.targets.is_empty() {
            let what = "the shapes a mesh can take (morph targets) are not read";
            self.findings.add(FindingKind::NotRead, place, what);
        }
        Ok(Some(surface))
    }

    /// The colours of the corners, with an opacity of 1 where the file gives none.
    fn colours(&mut self, index: usize, place: &str) -> Result<Vec<Vec4>, Fail> {
        let accessor = self.root.accessors.get(index);
        if accessor.is_some_and(|accessor| accessor.kind == "VEC4") {
            return Ok(vectors(self.data.floats::<4>(index, "VEC4", place)?));
        }
        let colours = self.data.floats::<3>(index, "VEC3", place)?;
        let count = colours.len();
        self.data.memory.take(place, count, size_of::<Vec4>())?;
        let colours = colours.into_iter();
        Ok(colours.map(|it| Vec3::from(it).extend(1.0)).collect())
    }

    /// The normals and the tangents.
    fn directions(
        &mut self,
        primitive: &json::Primitive,
        surface: &mut Surface,
        place: &str,
    ) -> Result<(), Fail> {
        let Some(&index) = primitive.attributes.get("NORMAL") else {
            // Each corner gets its own vertex.
            let mut vertex = size_of::<Vec3>() * 2 + size_of::<Vec2>() * surface.uv_sets.len();
            if !surface.colours.is_empty() {
                vertex += size_of::<Vec4>();
            }
            let corners = surface.triangles.len() * 3;
            self.data.memory.take(place, corners, vertex)?;
            surface.compute_normals();
            let what = "there are no normals: each triangle is flat";
            self.findings.add(FindingKind::NoNormals, place, what);
            return Ok(());
        };
        let at = format!("{place}.attributes.NORMAL");
        let mut normals: Vec<Vec3> = vectors(self.data.floats::<3>(index, "VEC3", &at)?);
        same_length(&normals, surface, &at)?;
        let mut wrong = false;
        for normal in &mut normals {
            let unit = normal.normalize_or(Vec3::ZERO);
            wrong |= unit == Vec3::ZERO;
            *normal = if unit == Vec3::ZERO { Vec3::Y } else { unit };
        }
        if wrong {
            let what = "normals without a direction are turned up";
            self.findings.add(FindingKind::Damaged, at, what);
        }
        surface.normals = normals;

        let Some(&index) = primitive.attributes.get("TANGENT") else {
            return Ok(());
        };
        let at = format!("{place}.attributes.TANGENT");
        let mut tangents: Vec<Vec4> = vectors(self.data.floats::<4>(index, "VEC4", &at)?);
        same_length(&tangents, surface, &at)?;
        for tangent in &mut tangents {
            let unit = tangent.truncate().normalize_or(Vec3::ZERO);
            if unit == Vec3::ZERO {
                let what = "tangents without a direction are ignored";
                self.findings.add(FindingKind::Damaged, at, what);
                return Ok(());
            }
            *tangent = unit.extend(if tangent.w < 0.0 { -1.0 } else { 1.0 });
        }
        surface.tangents = tangents;
        Ok(())
    }

    fn report_what_is_not_read(&mut self) {
        // Those that Kassets wrote are the movements of a script, which is where they are read.
        if !self.root.animations.is_empty() && self.root.asset.generator != GENERATOR {
            let what = "animations are not read";
            self.findings.add(FindingKind::NotRead, "animations", what);
        }
    }
}

fn vectors<T: From<[f32; N]>, const N: usize>(values: Vec<[f32; N]>) -> Vec<T> {
    values.into_iter().map(T::from).collect()
}

fn same_length<T>(values: &[T], surface: &Surface, place: &str) -> Result<(), Problem> {
    let (found, wanted) = (values.len(), surface.positions.len());
    if found != wanted {
        let what = format!(
            "it has {} values for {} vertices",
            grouped(found as u64),
            grouped(wanted as u64)
        );
        return Err(Problem::damaged(place, what));
    }
    Ok(())
}

/// What the `extras` of a node say of a volume, as it is written. What another tool keeps there is
/// not looked at, and the text is only parsed when it names one: a file may have thousands of nodes.
fn said_volume(extras: &RawValue) -> Option<Box<RawValue>> {
    #[derive(Deserialize)]
    struct Extras {
        kassets_volume: Option<Box<RawValue>>,
    }
    let text = extras.get();
    if !text.contains(VOLUME) {
        return None;
    }
    let extras: Extras = serde_json::from_str(text).ok()?;
    extras.kassets_volume
}

fn local(node: &json::Node) -> Result<Mat4, &'static str> {
    if let Some(matrix) = &node.matrix {
        let matrix = Mat4::from_cols_array(matrix);
        if !matrix.row(3).abs_diff_eq(Vec4::W, 1e-5) {
            return Err("its matrix is not one of a place, a turn and a size");
        }
        return Ok(matrix);
    }
    let rotation = Vec4::from_array(node.rotation.unwrap_or([0.0, 0.0, 0.0, 1.0]));
    let unit = rotation.normalize_or(Vec4::ZERO);
    if unit == Vec4::ZERO {
        return Err("its rotation is not one");
    }
    Ok(Mat4::from_scale_rotation_translation(
        node.scale.unwrap_or([1.0; 3]).into(),
        Quat::from_vec4(unit),
        node.translation.unwrap_or_default().into(),
    ))
}

/// Whether the material names a picture, read or not.
fn has_pictures(material: &json::Material) -> bool {
    let pbr = &material.pbr_metallic_roughness;
    let extensions = &material.extensions;
    let read = [
        &pbr.base_color_texture,
        &pbr.metallic_roughness_texture,
        &material.normal_texture,
        &material.occlusion_texture,
        &material.emissive_texture,
    ];
    let transmission = extensions.transmission.as_ref();
    read.iter().any(|texture| texture.is_some())
        || transmission.is_some_and(|t| t.transmission_texture.is_some())
        // Those of the extensions that are not read, such as `diffuseTexture`.
        || extensions.other.values().any(|extension| {
            let fields = extension.as_object();
            fields.is_some_and(|fields| fields.keys().any(|key| key.ends_with("Texture")))
        })
}

fn wrap(code: Option<u32>) -> Wrap {
    match code {
        Some(33071) => Wrap::Clamp,
        Some(33648) => Wrap::Mirror,
        _ => Wrap::Repeat,
    }
}

/// A value of a material, between 0 and 1.
fn share(value: f32) -> f32 {
    value.clamp(0.0, 1.0)
}

/// A strength that is 1 unless the file says otherwise.
fn finite(value: Option<f32>) -> f32 {
    value.filter(|v| v.is_finite()).unwrap_or(1.0)
}
