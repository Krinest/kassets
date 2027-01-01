//! The facts of a model as data: what `ka inspect` writes and what the window shows.
//!
//! Their serialized form is the JSON of the command line, described in `docs/cli.md`: renaming or
//! removing a field is a new version of that document.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use glam::Vec3;
use serde::{Serialize, Serializer};
use serde_json::Value;

use crate::boxes::Boxes;
use crate::changes::Given;
use crate::checking::Checking;
use crate::engine::one_way;
use crate::folder::Folder;
use crate::made_of::{MadeOf, MadeWith, PartKind, Source, ValueFrom, path_from};
use crate::matters::MatterFacts;
use crate::model::{Bounds, Found, Map, Material, Model, TextureSource, Transparency, Volume};
use crate::motions::Place;
use crate::report::{Finding, ReadError, ReadErrorKind};
use crate::solids::{Detail, grouped};
use crate::{Reading, checks, project, times};

/// The bytes the paths of the parts, their labels, the names of their materials and the texts of
/// their sources may take together. A path holds every name above its part, so a small hostile file
/// could ask for gigabytes of them.
const MOST_NAMES: usize = 16 << 20;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Facts {
    /// None when the model shows nothing.
    pub size_m: Option<Size>,
    /// Those that are shown: a mesh counts for each part that uses it.
    pub triangles: usize,
    /// Those of [the meshes that a file holds](Model::held_meshes), each once.
    pub unique_triangles: usize,
    /// How many meshes these are in.
    pub meshes: usize,
    pub parts: Vec<PartFacts>,
    /// What the parts of a script came from, each after the one it is in. None for a file.
    pub sources: Option<Vec<SourceFacts>>,
    /// What the parts of a script are made of, each once. Empty for a file.
    pub matters: Vec<MatterFacts>,
    pub materials: Vec<MaterialFacts>,
    pub textures: Vec<TextureFacts>,
    pub findings: Vec<Finding>,
}

/// The bytes that a model takes on a graphics card. Not one of the [`Facts`]: it takes as long as
/// preparing the shapes, and whoever draws the model knows it already.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Memory {
    /// The corners of its triangles and their order.
    pub shapes: u64,
    /// Its pictures and their smaller copies.
    pub textures: u64,
}

/// The sides of the box around the model, in metres, to the micrometre.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Size {
    pub width: f64,
    pub depth: f64,
    pub height: f64,
}

impl Size {
    /// The longest side.
    pub fn longest(&self) -> f64 {
        self.width.max(self.depth).max(self.height)
    }

    /// Whether no model is so small or so large: its unit is most likely wrong.
    pub fn is_strange(&self) -> bool {
        !(checks::SMALLEST..=checks::BIGGEST).contains(&self.longest())
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct PartFacts {
    /// See [`Model::part_path`].
    pub path: String,
    /// What an engine holds it by: see [`MadeOf::identities`].
    pub id: String,
    pub kind: PartKind,
    /// What its script says that a point or a volume is for: a word of the project, that means nothing
    /// here.
    pub role: Option<String>,
    /// The name of what it is made of, in [`Facts::matters`].
    pub matter: Option<String>,
    /// What it breaks into. None unless whoever asks for the facts breaks it, and for a part of which nothing asks
    /// it.
    pub pieces: Option<PiecesFacts>,
    pub name: String,
    /// What a script wrote beside the name, for whoever reads. It identifies nothing.
    pub label: Option<String>,
    pub parent: Option<String>,
    /// Its own, without those of the parts under it.
    pub triangles: usize,
    /// Those of them that have the same three corners as one before them. It is no fault.
    /// None when there are too many triangles to look at.
    pub same_corners: Option<usize>,
    /// The keys of the materials of its surfaces. A surface without one is not listed.
    pub materials: Vec<String>,
    /// The place of its own source in [`Facts::sources`], for a part that `:make` gave.
    pub source: Option<usize>,
    /// The box around its own triangles, in the coordinates that the places of a zone are in. None when
    /// it has none.
    #[serde(rename = "box")]
    pub own_box: Option<OwnBox>,
    /// Where its pivot is in the model, in metres, to the micrometre.
    pub position: [f64; 3],
    /// How it is turned there, `[x, y, z, w]`, as a build for an engine says it, to the millionth. None for a
    /// part that is sheared or flat.
    pub rotation: Option<[f64; 4]>,
    /// Its size along each of its axes there, to the millionth: a mirror has one under 0. None as for its turn.
    pub scale: Option<[f64; 3]>,
    /// The width, height and depth of the box that it carries, in metres, to the micrometre: see
    /// [`Part::volume`](crate::model::Part::volume).
    pub volume: Option<[f64; 3]>,
    /// Those of a volume that is not a box: they are in no count of the model.
    pub volume_triangles: Option<usize>,
    /// The places that the triangles of such a volume meet at, each once: an engine counts them.
    pub volume_corners: Option<usize>,
    /// Whether it has such a surface. For the window: the command line does not say it.
    #[serde(skip)]
    pub is_partly_bare: bool,
    /// How far a piece that it draws, or that what it holds draws, may be from the nearest one, in
    /// metres, when its script says so. It judges the limit `apart`: the command line does not say it.
    #[serde(skip)]
    pub apart: Option<f64>,
}

/// What a part breaks into: see `docs/broken.md`. All None for one that was not counted, as those before it took
/// all that there is.
#[derive(Clone, Debug, Default, Serialize)]
pub struct PiecesFacts {
    /// None when it is not broken.
    pub count: Option<usize>,
    /// The side of a cube of the mean volume of the pieces, in metres, to the micrometre.
    pub mean: Option<f64>,
    /// The path of the first part that has the same pieces. None for that one.
    pub same_as: Option<String>,
    /// Why it is not broken.
    pub why: Option<String>,
}

/// A model of a script, with the settings it was given: what is repeated.
#[derive(Clone, Debug, Serialize)]
pub struct SourceFacts {
    /// What tells the model with its settings from any other: see [`Source::key`].
    pub key: String,
    /// The same for whoever reads: see [`Source::label`].
    pub label: String,
    /// From the opened folder.
    pub script: String,
    /// That of a model that stays in its script. None for the one that the script gives back.
    pub line: Option<u32>,
    /// Those that were given, whether the script says the same or not.
    #[serde(serialize_with = "as_object")]
    pub settings: Vec<(String, Given)>,
    /// The variant it was given, by the name of its file without `.toml`. Its settings are not among
    /// those above.
    pub variant: Option<String>,
    /// The file that it is, from the opened folder, for one that a script places. Its script and its line
    /// are where it is asked for.
    pub file: Option<String>,
    /// The source whose part holds its first one. None for the script itself.
    pub by: Option<usize>,
    /// How many parts have it as their source.
    pub occurrences: usize,
    /// Every setting of its script, with the value it was made with. Those that were not given are
    /// written beside `settings`, without what their script says of them: that is the same for all
    /// its sources.
    #[serde(rename = "other_settings", serialize_with = "not_given")]
    pub made_with: Arc<MadeWith>,
    /// The name of the part that it gives, as [`Source::part`] has it. The command line does not say it.
    #[serde(skip)]
    pub part: Option<Arc<str>>,
    /// The one it was made with: the key says it on the command line.
    #[serde(skip)]
    pub detail: Detail,
}

impl SourceFacts {
    /// `chair.kasset`, or `street.kasset:5` for a model that stays in its script, or `bench.glb` for a file.
    pub fn name(&self) -> String {
        if let Some(file) = &self.file {
            return file.clone();
        }
        match self.line {
            Some(line) => format!("{}:{line}", self.script),
            None => self.script.clone(),
        }
    }
}

fn as_object<S: Serializer>(
    settings: &[(String, Given)],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_map(settings.iter().map(|(name, value)| (name, json(value))))
}

/// A setting that was not given, as `ka inspect` writes it.
#[derive(Serialize)]
struct NotGiven<'a> {
    name: &'a str,
    value: Value,
    is_read: bool,
    from: ValueFrom,
}

fn not_given<S: Serializer>(made_with: &Arc<MadeWith>, serializer: S) -> Result<S::Ok, S::Error> {
    let all = made_with.settings.iter().zip(&made_with.values);
    let not_given = all.filter(|(_, made)| made.from != ValueFrom::Given);
    serializer.collect_seq(not_given.map(|(setting, made)| NotGiven {
        name: &setting.name,
        value: json(&made.value),
        is_read: made.is_read,
        from: made.from,
    }))
}

/// A whole number is written as one.
pub fn json(value: &Given) -> Value {
    /// Every whole number is exact up to there.
    const LARGEST: f64 = (1_u64 << 53) as f64;
    match value {
        Given::Number(number) if number.fract() == 0.0 && number.abs() <= LARGEST => {
            Value::from(*number as i64)
        }
        Given::Number(number) => Value::from(*number),
        Given::Switch(value) => Value::from(*value),
        Given::Word(word) => Value::from(word.as_str()),
    }
}

/// Two opposite corners of a box, `[x, y, z]` in the space of a part, to the millionth.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct OwnBox {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

#[derive(Clone, Debug, Serialize)]
pub struct MaterialFacts {
    /// See [`Model::material_key`].
    pub key: String,
    /// What an engine holds it by: see [`MadeOf::material_identity`].
    pub id: String,
    pub name: String,
    pub base_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub opacity: f32,
    pub transparency: &'static str,
    pub alpha_cutoff: Option<f32>,
    pub transmission: f32,
    pub emissive: [f32; 3],
    pub double_sided: bool,
    pub textures: Roles,
}

/// The texture of each role, by its index.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Roles {
    pub base_color: Option<usize>,
    pub metallic: Option<usize>,
    pub roughness: Option<usize>,
    pub normal: Option<usize>,
    pub occlusion: Option<usize>,
    pub opacity: Option<usize>,
    pub emissive: Option<usize>,
}

#[derive(Clone, Debug, Serialize)]
pub struct TextureFacts {
    pub index: usize,
    pub name: String,
    /// `embedded`, `file` or `missing`.
    pub source: &'static str,
    /// The file, from the opened folder.
    pub path: Option<String>,
    /// What the model names when there is nothing to read there.
    pub named: Option<String>,
    /// How its file was found: `path`, `name` or `role`.
    pub found: Option<&'static str>,
}

impl Facts {
    /// `file` is the model as it was asked for, to name it in the error.
    pub fn of(file: &Path, reading: &Reading, folder: &Folder) -> Result<Self, ReadError> {
        Self::with(file, reading, folder, None)
    }

    /// The same for the model of a script, with what its parts came from, and those of one name that
    /// only their order tells apart.
    pub fn of_script(
        file: &Path,
        reading: &Reading,
        folder: &Folder,
        made_of: &MadeOf,
    ) -> Result<Self, ReadError> {
        Self::with(file, reading, folder, Some(made_of))
    }

    /// Adds to what was [counted](Self::counted) of `model` what is checked of it: `findings` are those of
    /// its reading. They are then the facts of [`Facts::of`] or of [`Facts::of_script`], to the last digit,
    /// whatever was known of its meshes and of its parts. None once it is given up: what is there is then of no use.
    pub fn check(
        &mut self,
        model: &Model,
        findings: Vec<Finding>,
        folder: &Folder,
        checking: &Checking,
    ) -> Option<()> {
        let same_corners = model.meshes.iter().enumerate().map(|(at, mesh)| {
            checking.go_on()?;
            Some(checking.same_corners(at, mesh))
        });
        let same_corners: Vec<Option<usize>> = same_corners.collect::<Option<_>>()?;
        for (facts, part) in self.parts.iter_mut().zip(&model.parts) {
            facts.same_corners = part.mesh.map_or(Some(0), |mesh| same_corners[mesh]);
        }
        self.findings = findings;
        let checked = checks::of(model, self.size_m, &self.parts, folder, checking)?;
        self.findings.extend(checked);
        if let Some(sources) = &self.sources {
            self.findings
                .extend(checks::same_names(&self.parts, sources));
        }
        Some(())
    }

    fn with(
        file: &Path,
        reading: &Reading,
        folder: &Folder,
        made_of: Option<&MadeOf>,
    ) -> Result<Self, ReadError> {
        let mut facts = Self::counted(
            file,
            &reading.model,
            folder,
            made_of,
            &Boxes::of(&reading.model),
        )?;
        let findings = reading.findings.clone();
        // Nobody gives it up.
        let _ = times::spent(times::CHECKS, || {
            Checking::from_nothing(|checking| {
                facts.check(&reading.model, findings, folder, checking)
            })
        });
        Ok(facts)
    }

    /// What is counted of a model, without what is [checked](Self::check): no finding, and no part says how
    /// many of its triangles have the same corners. It is what a model needs to be seen; the rest may come
    /// after. `made_of` is what the parts of a script came from: None for a file.
    pub fn counted(
        file: &Path,
        model: &Model,
        folder: &Folder,
        made_of: Option<&MadeOf>,
        boxes: &Boxes,
    ) -> Result<Self, ReadError> {
        let too_large = |what: &str| ReadError {
            file: file.to_owned(),
            kind: ReadErrorKind::TooLarge,
            place: String::new(),
            what: format!("{what} take more than {} bytes", grouped(MOST_NAMES as u64)),
        };
        let mut left = MOST_NAMES;
        let parts = parts(model, &boxes.meshes, &mut left);
        let mut parts = parts.ok_or_else(|| too_large("the paths of its parts"))?;
        // A file says no identity: its parts are held by their names.
        let none = MadeOf::default();
        let of = made_of.unwrap_or(&none);
        // They are about as long as the paths: with a room of their own, no model that was read is
        // refused for them.
        let ids = of.identities(model, &mut { MOST_NAMES });
        let ids = ids.ok_or_else(|| too_large("the identities of its parts"))?;
        for (at, (facts, id)) in parts.iter_mut().zip(ids).enumerate() {
            facts.id = id;
            facts.kind = of.kind_of(model, at);
            facts.role = of.roles.get(at).cloned().flatten().map(|it| it.to_string());
            facts.matter = of.matter(at).map(|it| it.name.clone());
        }
        let sources = match made_of {
            Some(made_of) => {
                let labelled = labels(made_of, &mut parts, &mut left);
                labelled.ok_or_else(|| too_large("the paths of its parts and their labels"))?;
                for (facts, apart) in parts.iter_mut().zip(&made_of.apart) {
                    facts.apart = *apart;
                }
                let all = sources(model, made_of, folder, &mut parts, &mut left);
                let what = "the paths of its parts and the settings of what it is made of";
                Some(all.ok_or_else(|| too_large(what))?)
            }
            None => None,
        };
        let textures = model.textures.iter().enumerate();
        let textures = textures.map(|(index, texture)| {
            let (source, path, named) = match &texture.source {
                TextureSource::Embedded(_) => ("embedded", None, None),
                TextureSource::File(path) => ("file", Some(relative(folder, path)), None),
                TextureSource::Missing(named) => {
                    let named = (!named.is_empty()).then(|| named.clone());
                    ("missing", None, named)
                }
            };
            TextureFacts {
                index,
                name: texture.name.clone(),
                source,
                path,
                named,
                found: texture.found.map(|found| match found {
                    Found::Path => "path",
                    Found::Name => "name",
                    Found::Role => "role",
                }),
            }
        });
        // Those of the parts that are left: a variant may hide the only one of a matter.
        let had: HashSet<usize> = of.matter_of.iter().copied().flatten().collect();
        let matters = of.matters.iter().enumerate();
        let matters = matters.filter(|(at, _)| had.contains(at));
        // As those of the sources.
        let root = project::root_of(folder);
        let size_m = boxes.model.map(|bounds| size(bounds.size()));
        let held = model.held_meshes().map(|mesh| mesh.triangle_count());
        let held: Vec<usize> = held.collect();
        Ok(Self {
            size_m,
            triangles: model.triangle_count(),
            unique_triangles: held.iter().sum(),
            meshes: held.len(),
            parts,
            sources,
            matters: MatterFacts::of(matters.map(|(_, matter)| matter)),
            materials: (0..model.materials.len())
                .map(|index| MaterialFacts {
                    id: of.material_identity(model, index, root),
                    ..material(model, index)
                })
                .collect(),
            textures: textures.collect(),
            findings: Vec::new(),
        })
    }
}

/// A file of the opened folder, from that folder, with `/`. What is not UTF-8 is replaced.
pub fn relative(folder: &Folder, file: &Path) -> String {
    path_from(folder.root(), file)
}

/// The sides of a box, from its size along X, Y and Z.
pub fn size(size: Vec3) -> Size {
    Size {
        width: to_millionth(size.x),
        depth: to_millionth(size.z),
        height: to_millionth(size.y),
    }
}

fn to_millionth(value: f32) -> f64 {
    // Adding 0 makes -0 a 0.
    (f64::from(value) * 1e6).round() / 1e6 + 0.0
}

/// None when their names take more room than there is left. `boxes` are those of the meshes.
fn parts(model: &Model, boxes: &[Option<Bounds>], left: &mut usize) -> Option<Vec<PartFacts>> {
    let keys: Vec<String> = (0..model.materials.len())
        .map(|index| model.material_key(index))
        .collect();
    // Once for each mesh: many parts may share one of many surfaces.
    let of_meshes: Vec<Vec<usize>> = model
        .meshes
        .iter()
        .map(|mesh| {
            let mut seen = HashSet::new();
            let used = mesh.surfaces.iter().filter_map(|s| s.material);
            used.filter(|&material| seen.insert(material)).collect()
        })
        .collect();
    let boxes = boxes.iter().map(|bounds| {
        let bounds = bounds.as_ref()?;
        Some(OwnBox {
            min: bounds.min.to_array().map(to_millionth),
            max: bounds.max.to_array().map(to_millionth),
        })
    });
    let boxes: Vec<Option<OwnBox>> = boxes.collect();

    let mut parts: Vec<PartFacts> = Vec::with_capacity(model.parts.len());
    for part in &model.parts {
        // A part comes after its parent, whose path is then known.
        let parent = part.parent.map(|parent| parts[parent].path.as_str());
        let step = model.part_step(part);
        let length = parent.map_or(0, |parent| 2 * parent.len() + 1) + step.len();
        *left = left.checked_sub(length)?;
        let path = match parent {
            Some(parent) => format!("{parent}/{step}"),
            None => step,
        };
        let used = part.mesh.map_or(&[][..], |mesh| &of_meshes[mesh]);
        let mut materials = Vec::with_capacity(used.len());
        for &material in used {
            *left = left.checked_sub(keys[material].len())?;
            materials.push(keys[material].clone());
        }
        let surfaces = part
            .mesh
            .map_or(&[][..], |mesh| &model.meshes[mesh].surfaces);
        let parent = parent.map(str::to_owned);
        let place = Place::of(&part.world);
        parts.push(PartFacts {
            path,
            // Said after, of what the model is made of.
            id: String::new(),
            kind: PartKind::Part,
            role: None,
            matter: None,
            pieces: None,
            name: part.name.clone(),
            label: None,
            parent,
            triangles: part
                .mesh
                .map_or(0, |mesh| model.meshes[mesh].triangle_count()),
            // Checked after.
            same_corners: None,
            materials,
            source: None,
            own_box: part.mesh.and_then(|mesh| boxes[mesh]),
            position: part.pivot().to_array().map(to_millionth),
            rotation: place.map(|it| one_way(it.rotation).to_array().map(to_millionth)),
            scale: place.map(|it| it.scale.to_array().map(to_millionth)),
            volume: part
                .volume_size()
                .map(|size| size.to_array().map(to_millionth)),
            volume_triangles: part.volume.as_ref().and_then(Volume::triangles),
            volume_corners: part.volume.as_ref().and_then(Volume::corner_count),
            is_partly_bare: surfaces.iter().any(|surface| surface.material.is_none()),
            apart: None,
        });
    }
    Some(parts)
}

/// Says to each part its own. None when they take more room than there is left.
fn labels(made_of: &MadeOf, parts: &mut [PartFacts], left: &mut usize) -> Option<()> {
    for (facts, label) in parts.iter_mut().zip(&made_of.labels) {
        if let Some(label) = label {
            *left = left.checked_sub(label.len())?;
            facts.label = Some(label.to_string());
        }
    }
    Some(())
}

/// Those of the parts that are there, and says to each part its own. None when their texts take more
/// room than there is left.
fn sources(
    model: &Model,
    made_of: &MadeOf,
    folder: &Folder,
    parts: &mut [PartFacts],
    left: &mut usize,
) -> Option<Vec<SourceFacts>> {
    // As the identity of the model: a folder of the project may be the one that is opened.
    let root = project::root_of(folder);
    let mut all: Vec<SourceFacts> = Vec::new();
    let mut places: Vec<Option<usize>> = vec![None; made_of.sources.len()];
    // The nearest one around what each part holds.
    let mut around: Vec<Option<usize>> = Vec::with_capacity(parts.len());
    for ((part, facts), given_by) in model.parts.iter().zip(parts).zip(&made_of.parts) {
        let mut by = part.parent.and_then(|parent| around[parent]);
        for (depth, &source) in given_by.iter().flat_map(|all| all.iter()).enumerate() {
            let place = match places[source] {
                Some(place) => place,
                None => {
                    let Source {
                        script,
                        line,
                        settings,
                        variant,
                        file,
                        id: _,
                        part,
                        detail,
                        motions: _,
                        made_with,
                    } = &made_of.sources[source];
                    let key = made_of.sources[source].key(root);
                    let label = made_of.sources[source].label(root);
                    let script = relative(folder, script);
                    let file = file.as_ref().map(|file| relative(folder, file));
                    let texts = settings.iter().map(|(name, value)| match value {
                        Given::Word(word) => name.len() + word.len(),
                        Given::Number(_) | Given::Switch(_) => name.len(),
                    });
                    let variant_text = variant.as_ref().map_or(0, String::len);
                    let file_text = file.as_ref().map_or(0, String::len);
                    let others = made_with.settings.iter().zip(&made_with.values);
                    let others = others.filter(|(_, made)| made.from != ValueFrom::Given);
                    let others = others.map(|(setting, made)| match &made.value {
                        Given::Word(word) => setting.name.len() + word.len(),
                        Given::Number(_) | Given::Switch(_) => setting.name.len(),
                    });
                    let texts = key.len()
                        + label.len()
                        + script.len()
                        + variant_text
                        + file_text
                        + texts.sum::<usize>()
                        + others.sum::<usize>();
                    *left = left.checked_sub(texts)?;
                    all.push(SourceFacts {
                        key,
                        label,
                        script,
                        line: *line,
                        settings: settings.clone(),
                        variant: variant.clone(),
                        file,
                        by,
                        occurrences: 0,
                        made_with: Arc::clone(made_with),
                        part: part.clone(),
                        detail: *detail,
                    });
                    all.len() - 1
                }
            };
            places[source] = Some(place);
            // The others gave it to this one, which gave it back.
            if depth == 0 {
                all[place].occurrences += 1;
                facts.source = Some(place);
            }
            by = Some(place);
        }
        around.push(by);
    }
    Some(all)
}

fn material(model: &Model, index: usize) -> MaterialFacts {
    let material: &Material = &model.materials[index];
    let texture = |map: &Option<Map>| map.as_ref().map(|map| map.texture);
    let (transparency, alpha_cutoff) = match material.transparency {
        Transparency::Opaque => ("opaque", None),
        Transparency::Cutout(cutoff) => ("cutout", Some(cutoff)),
        Transparency::Blend => ("blend", None),
    };
    MaterialFacts {
        key: model.material_key(index),
        // Said after, of what the model is made of.
        id: String::new(),
        name: material.name.clone(),
        base_color: material.base_color.to_array(),
        metallic: material.metallic,
        roughness: material.roughness,
        opacity: material.opacity,
        transparency,
        alpha_cutoff,
        transmission: material.transmission,
        emissive: material.emissive.to_array(),
        double_sided: material.double_sided,
        textures: Roles {
            base_color: texture(&material.base_color_map),
            metallic: texture(&material.metallic_map),
            roughness: texture(&material.roughness_map),
            normal: texture(&material.normal_map),
            occlusion: texture(&material.occlusion_map),
            opacity: texture(&material.opacity_map),
            emissive: texture(&material.emissive_map),
        },
    }
}
