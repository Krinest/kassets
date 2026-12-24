//! Finds the pictures a model does not name rightly, on the description both readers fill: by the
//! name of the file a model names, then, for a material without any picture, by its own name and
//! the role that follows. `docs/textures.md` says the rules to whoever uses them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use glam::{Affine2, Vec3};

use crate::folder::Folder;
use crate::model::{
    Channel, Found, Map, Material, Model, Texture, TextureSource, Transparency, Wrap,
};
use crate::report::{FindingKind, Findings, quoted};
use crate::{Reading, Sources, lfs};

/// What a reader gives, before the search.
pub(crate) struct Draft {
    pub model: Model,
    pub findings: Findings,
    /// The pictures that are named but not there.
    pub lost: Vec<Lost>,
    /// The materials the file gives no picture at all.
    pub bare: Vec<Bare>,
}

pub(crate) struct Lost {
    pub texture: usize,
    /// The path the model writes, without the encoding of an address.
    pub written: String,
    /// What to say if it is not found either.
    pub kind: FindingKind,
    pub place: String,
    pub what: String,
}

pub(crate) struct Bare {
    pub material: usize,
    pub place: String,
}

/// The last step of a path, whichever system wrote it. It is all a finding says of one: the rest
/// is about the machine of whoever made the model.
pub(crate) fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

pub(crate) fn complete(
    draft: Draft,
    folder: &Folder,
    file: &Path,
    sources: &mut Sources,
) -> Reading {
    let Draft {
        mut model,
        findings: of_reader,
        lost,
        bare,
    } = draft;
    // What is said of the textures comes first: it is what is looked for.
    let mut findings = Findings::default();
    let here = file.parent().unwrap_or(folder.root());
    let mut search = Search::new(folder, here);
    for lost in lost {
        search.by_name(&mut model, &mut findings, lost);
    }
    search.by_role(&mut model, &mut findings, file, &bare);
    if search.looked > search.most_looked {
        let what =
            "the search for textures stopped: too many materials could take the same pictures";
        findings.add(FindingKind::SearchStopped, "", what);
    }
    if search.cut {
        let (entries, depth) = folder.search_limits();
        let what = format!(
            "the search for textures stopped at {entries} files or {depth} folders deep: some were \
             not seen"
        );
        findings.add(FindingKind::SearchStopped, "", what);
    }
    // Before those that Git LFS did not download are left out: they change when they come.
    let files = model.textures.iter().filter_map(|t| match &t.source {
        TextureSource::File(path) => Some(path.clone()),
        TextureSource::Embedded(_) | TextureSource::Missing(_) => None,
    });
    sources.files.extend(files);
    sources.files.sort();
    sources.files.dedup();
    sources.names = search.asked;
    sources.names.sort();
    sources.names.dedup();
    lfs::report_textures(&mut model, folder, &mut findings);
    findings.append(of_reader);
    Reading {
        model,
        findings: findings.into_vec(),
    }
}

/// The pictures of the folder that a reading may have chosen among, for the names it looked for
/// ([`Sources::names`]), sorted. As for a reading, the disk is only asked the first time: open the
/// folder again to see what was added since.
pub fn pictures_named(folder: &Folder, names: &[String]) -> Vec<PathBuf> {
    if names.is_empty() {
        return Vec::new();
    }
    let index = folder.index(folder.root(), true);
    let stems = names.iter().filter_map(|name| index.stems.get(name));
    let roles = names.iter().filter_map(|name| index.roles.get(name));
    let roles = roles.flatten().map(|(_, file)| file);
    let mut files: Vec<_> = stems.flatten().chain(roles).cloned().collect();
    files.sort();
    files.dedup();
    files
}

/// Whether a reading that looked for these names would still choose among the same pictures.
/// `before` is the folder it was done with, and `now` the same one, which may be
/// [listed again](Folder::listed_again): only then are the pictures looked for.
pub fn same_pictures(before: &Folder, now: &Folder, names: &[String]) -> bool {
    names.is_empty()
        || before.has_lists_of(now)
        || pictures_named(before, names) == pictures_named(now, names)
}

/// Where a file is looked for, the nearest first.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Scope {
    /// The folder of the model.
    Beside,
    /// The folders under it.
    Under,
    /// The rest of the opened folder.
    Anywhere,
}

const SCOPES: [Scope; 3] = [Scope::Beside, Scope::Under, Scope::Anywhere];

/// The kinds of picture a name is looked for among.
pub(crate) const PICTURES: [&str; 11] = [
    "png", "jpg", "jpeg", "tga", "tif", "tiff", "bmp", "webp", "dds", "exr", "hdr",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Role {
    Colour,
    Normal,
    Roughness,
    Metallic,
    Occlusion,
    Emissive,
    Opacity,
}

/// What a name says a picture holds.
#[derive(Clone, Copy, Debug)]
enum Holds {
    One(Role),
    /// Occlusion, roughness and metal, in red, green and blue.
    Packed,
    /// Something a material cannot hold.
    Not(&'static str),
}

/// The end of a name, in lowercase and without its separators, and what it says. The same table is
/// in `docs/textures.md`.
fn holds(end: &str) -> Option<Holds> {
    use Holds::{Not, One, Packed};
    Some(match end {
        "basecolor" | "basecolour" | "albedo" | "diffuse" | "diff" | "color" | "colour" | "col"
        | "bc" | "albedotransparency" | "basemap" => One(Role::Colour),
        "normal" | "normals" | "normalgl" | "normalopengl" | "nrm" | "nor" | "norgl" | "n" => {
            One(Role::Normal)
        }
        "roughness" | "rough" | "rgh" => One(Role::Roughness),
        "metallic" | "metalness" => One(Role::Metallic),
        "ao" | "occlusion" | "ambientocclusion" => One(Role::Occlusion),
        "emissive" | "emission" | "emit" => One(Role::Emissive),
        "opacity" | "alpha" => One(Role::Opacity),
        "orm" | "arm" | "occlusionroughnessmetallic" => Packed,
        "gloss" | "glossiness" => Not("it holds gloss, and only roughness is read"),
        "smoothness" | "smooth" | "metallicsmoothness" | "metalsmoothness" => {
            Not("it holds smoothness, and only roughness is read")
        }
        "normaldx" | "normaldirectx" | "nordx" => {
            Not("it is a normal map of DirectX, and only those of OpenGL are read")
        }
        "mask" | "maskmap" | "rma" | "mra" => Not("its name does not say what each channel holds"),
        "specular" | "spec" => Not("specular pictures are not read"),
        "height" | "displacement" | "disp" | "bump" => Not("height pictures are not read"),
        _ => return None,
    })
}

/// A name without case nor separators: `Chair Wood` is `chair_wood`.
fn plain(name: &str) -> String {
    let kept = name.chars().filter(|c| !is_separator(*c));
    kept.flat_map(char::to_lowercase).collect()
}

fn is_separator(c: char) -> bool {
    matches!(c, '_' | '-' | ' ' | '.')
}

/// The names a material may have in the names of its pictures: tools add a prefix to say what a
/// thing is.
fn plain_names(name: &str, prefixes: &[&str]) -> Vec<String> {
    let lower = name.to_lowercase();
    let without = prefixes.iter().find_map(|p| lower.strip_prefix(p));
    let names = [Some(lower.as_str()), without];
    let names = names.into_iter().flatten().map(plain);
    names.filter(|name| !name.is_empty()).collect()
}

/// The formats of editors and engines that a model may name, while the picture beside it was
/// saved as another. Such a file is never the one chosen.
const SOURCES: [&str; 17] = [
    "psd", "psb", "xcf", "kra", "clip", "ase", "aseprite", "spp", "ai", "svg", "ktx", "ktx2",
    "gif", "iff", "pcx", "sgi", "pict",
];

/// Files by what they are looked for.
#[derive(Debug, Default)]
pub(crate) struct Index {
    /// Whether a limit kept some files out.
    cut: bool,
    /// By the name of the file, in lowercase.
    names: HashMap<String, Vec<PathBuf>>,
    /// Pictures, by their name without extension, in lowercase.
    stems: HashMap<String, Vec<PathBuf>>,
    /// Pictures, by each thing they may be named after.
    roles: HashMap<String, Vec<(Holds, PathBuf)>>,
}

impl Index {
    pub(crate) fn of(files: &[PathBuf], cut: bool) -> Self {
        let mut index = Self {
            cut,
            ..Self::default()
        };
        for file in files {
            let Some(name) = file.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let name = name.to_lowercase();
            if let Some((stem, extension)) = name.rsplit_once('.')
                && PICTURES.contains(&extension)
            {
                let same = index.stems.entry(stem.to_owned()).or_default();
                same.push(file.clone());
                index.add_roles(stem, file);
                index.names.entry(name).or_default().push(file.clone());
            }
        }
        index
    }

    /// `t_wood_base_color` is the base colour of `wood`: every separator may be where the name of
    /// the thing ends.
    fn add_roles(&mut self, stem: &str, file: &Path) {
        let without = stem.strip_prefix("t_").or_else(|| stem.strip_prefix("tx_"));
        for stem in [Some(stem), without].into_iter().flatten() {
            // The longest end a name of the table has: `base_color` before `color`.
            let cuts = stem.char_indices().filter(|(_, c)| is_separator(*c));
            for (at, separator) in cuts {
                let Some(held) = holds(&plain(&stem[at + separator.len_utf8()..])) else {
                    continue;
                };
                let thing = plain(&stem[..at]);
                // `wood_base_color` is not also the colour of `wood_base`.
                if !thing.is_empty() {
                    let same = self.roles.entry(thing).or_default();
                    if !same.iter().any(|(_, known)| known == file) {
                        same.push((held, file.to_owned()));
                    }
                }
                break;
            }
        }
    }
}

struct Search<'a> {
    folder: &'a Folder,
    /// The folder of the model.
    here: &'a Path,
    /// What `located` answered already.
    known: HashMap<(Scope, bool, String), Rc<Vec<PathBuf>>>,
    /// The real path of each picture a material could take. None when it leaves the folder.
    real: HashMap<PathBuf, Option<PathBuf>>,
    /// How many times a picture was looked at for a material, and how many are allowed: many
    /// materials may have the same name, and many pictures too.
    looked: usize,
    most_looked: usize,
    /// Whether a limit of the search was reached.
    cut: bool,
    /// The names pictures were looked for by.
    asked: Vec<String>,
}

impl<'a> Search<'a> {
    fn new(folder: &'a Folder, here: &'a Path) -> Self {
        Self {
            folder,
            here,
            known: HashMap::new(),
            real: HashMap::new(),
            looked: 0,
            most_looked: folder.search_limits().0.saturating_mul(10),
            cut: false,
            asked: Vec::new(),
        }
    }

    /// The files a scope looks in: those that are not of the scope are left aside by
    /// [`Self::is_in`]. The folders are walked only when something is looked for past the folder
    /// of the model.
    fn index(&mut self, scope: Scope) -> Arc<Index> {
        let index = match scope {
            Scope::Beside => self.folder.index(self.here, false),
            Scope::Under => self.folder.index(self.here, true),
            Scope::Anywhere => self.folder.index(self.folder.root(), true),
        };
        self.cut |= index.cut;
        index
    }

    /// Those nearer were looked at already.
    fn is_in(&self, scope: Scope, file: &Path) -> bool {
        match scope {
            Scope::Beside => true,
            Scope::Under => file.parent() != Some(self.here),
            Scope::Anywhere => !file.starts_with(self.here),
        }
    }

    /// The real files of a scope that have this name, or this name without extension.
    fn located(&mut self, scope: Scope, stem: bool, name: &str) -> Rc<Vec<PathBuf>> {
        let key = (scope, stem, name.to_owned());
        if let Some(known) = self.known.get(&key) {
            return known.clone();
        }
        let index = self.index(scope);
        let map = if stem { &index.stems } else { &index.names };
        let found = map.get(name).map(Vec::as_slice).unwrap_or_default();
        // A link may lead out of the folder, and two names may be one file.
        let mut real: Vec<_> = found
            .iter()
            .filter(|file| self.is_in(scope, file))
            .filter_map(|file| self.folder.locate(file).ok())
            .collect();
        real.sort();
        real.dedup();
        let real = Rc::new(real);
        self.known.insert(key, real.clone());
        real
    }

    /// The first step that gives a file decides: the same name, then the same name with the
    /// extension of another kind of picture.
    fn by_name(&mut self, model: &mut Model, findings: &mut Findings, lost: Lost) {
        let name = file_name(&lost.written).to_lowercase();
        let (stem, extension) = match name.rsplit_once('.') {
            Some((stem, extension)) => (stem, Some(extension)),
            None => (name.as_str(), None),
        };
        self.asked.push(stem.to_owned());
        // What is not named as a picture is not searched for: a model must not get hold of any
        // file of the folder by its name. A source format, or no extension at all, says which
        // picture is wanted, not which file.
        let ways: &[bool] = match extension {
            Some(extension) if PICTURES.contains(&extension) => &[false, true],
            Some(extension) if SOURCES.contains(&extension) => &[true],
            None if !name.is_empty() => &[true],
            _ => &[],
        };
        let steps = ways.iter();
        let steps = steps.flat_map(|&by_stem| SCOPES.map(|scope| (by_stem, scope)));
        for (by_stem, scope) in steps {
            let files = self.located(scope, by_stem, if by_stem { stem } else { &name });
            match files.as_slice() {
                [] => continue,
                [file] => {
                    let texture = &mut model.textures[lost.texture];
                    texture.source = TextureSource::File(file.clone());
                    texture.found = Some(Found::Name);
                }
                files => {
                    let what = format!(
                        "the texture {} is left out: {} files could be it, {}",
                        quoted(file_name(&lost.written)),
                        files.len(),
                        self.some_of(files),
                    );
                    findings.add(FindingKind::Ambiguous, lost.place, what);
                }
            }
            return;
        }
        findings.add(lost.kind, lost.place, lost.what);
    }

    /// A few of the files, from the opened folder.
    fn some_of(&self, files: &[PathBuf]) -> String {
        const SHOWN: usize = 3;
        let names = files.iter().take(SHOWN).map(|file| {
            let inside = file.strip_prefix(self.folder.root()).unwrap_or(file);
            quoted(&inside.to_string_lossy().replace('\\', "/"))
        });
        let mut list = names.collect::<Vec<_>>().join(", ");
        if files.len() > SHOWN {
            list.push_str(", …");
        }
        list
    }

    fn by_role(&mut self, model: &mut Model, findings: &mut Findings, file: &Path, bare: &[Bare]) {
        let of_model = file.file_stem().and_then(|stem| stem.to_str());
        // Those of the whole model, when it has only one material.
        let of_model = of_model
            .filter(|_| model.materials.len() == 1)
            .map(|name| plain_names(name, &["sm_", "sk_"]))
            .unwrap_or_default();
        let mut textures: HashMap<PathBuf, usize> = model
            .textures
            .iter()
            .enumerate()
            .filter_map(|(index, texture)| match &texture.source {
                TextureSource::File(path) => Some((path.clone(), index)),
                _ => None,
            })
            .collect();
        for bare in bare {
            let material = &model.materials[bare.material];
            let mut names = plain_names(&material.name, &["m_", "mi_", "mat_"]);
            names.extend(of_model.iter().cloned());
            names.sort();
            names.dedup();
            self.asked.extend_from_slice(&names);
            let pictures = self.pictures_of(findings, bare, &material.name, &names);
            let material = &mut model.materials[bare.material];
            for (role, files) in by_role_of(pictures) {
                if let [(file, packed)] = files.as_slice() {
                    let next = model.textures.len();
                    let texture = *textures.entry(file.clone()).or_insert(next);
                    if texture == next {
                        let name = file.file_stem().unwrap_or_default();
                        model.textures.push(Texture {
                            name: name.to_string_lossy().into_owned(),
                            source: TextureSource::File(file.clone()),
                            found: Some(Found::Role),
                        });
                    }
                    place(material, role.0, texture, *packed);
                } else {
                    let what = format!(
                        "{} files could be the {} of the material {}, {}: none is used",
                        files.len(),
                        role.1,
                        quoted(&material.name),
                        self.some_of(&files.iter().map(|(f, _)| f.clone()).collect::<Vec<_>>()),
                    );
                    findings.add(FindingKind::Ambiguous, &bare.place, what);
                }
            }
        }
    }

    /// The pictures named after a material, from the nearest scope that has some to place.
    fn pictures_of(
        &mut self,
        findings: &mut Findings,
        bare: &Bare,
        material: &str,
        names: &[String],
    ) -> Vec<(Holds, PathBuf)> {
        if names.is_empty() {
            return Vec::new();
        }
        for scope in SCOPES {
            let index = self.index(scope);
            let named = names.iter().filter_map(|name| index.roles.get(name));
            let mut placed = Vec::new();
            for (held, file) in named.flatten() {
                self.looked += 1;
                if self.looked > self.most_looked {
                    return Vec::new();
                }
                if !self.is_in(scope, file) {
                    continue;
                }
                if !self.real.contains_key(file) {
                    let real = self.folder.locate(file).ok();
                    self.real.insert(file.clone(), real);
                }
                let Some(Some(real)) = self.real.get(file).cloned() else {
                    continue;
                };
                if let Holds::Not(why) = held {
                    let name = file.file_name().unwrap_or_default().to_string_lossy();
                    let what = format!(
                        "the picture {} of the material {} is not used: {why}",
                        quoted(&name),
                        quoted(material),
                    );
                    findings.add(FindingKind::NotRead, &bare.place, what);
                } else {
                    placed.push((*held, real));
                }
            }
            if !placed.is_empty() {
                return placed;
            }
        }
        Vec::new()
    }
}

/// Files, and for each whether it holds several roles.
type Candidates = Vec<(PathBuf, bool)>;

/// The files that could be each role, sorted, the roles in a fixed order.
fn by_role_of(pictures: Vec<(Holds, PathBuf)>) -> Vec<((Role, &'static str), Candidates)> {
    const ROLES: [(Role, &str); 7] = [
        (Role::Colour, "colour"),
        (Role::Normal, "normal map"),
        (Role::Roughness, "roughness"),
        (Role::Metallic, "metal"),
        (Role::Occlusion, "occlusion"),
        (Role::Emissive, "light given off"),
        (Role::Opacity, "opacity"),
    ];
    let packed = [Role::Occlusion, Role::Roughness, Role::Metallic];
    ROLES
        .into_iter()
        .filter_map(|role| {
            let fits = |held: &Holds| match held {
                Holds::One(one) => *one == role.0,
                Holds::Packed => packed.contains(&role.0),
                Holds::Not(_) => false,
            };
            let mut files: Vec<_> = pictures
                .iter()
                .filter(|(held, _)| fits(held))
                .map(|(held, file)| (file.clone(), matches!(held, Holds::Packed)))
                .collect();
            files.sort();
            files.dedup_by(|a, b| a.0 == b.0);
            (!files.is_empty()).then_some((role, files))
        })
        .collect()
}

/// Puts a picture in its role. It gives the whole value: what a tool writes by default must not
/// darken it.
fn place(material: &mut Material, role: Role, texture: usize, packed: bool) {
    let channel = match role {
        Role::Colour | Role::Normal | Role::Emissive => Channel::Rgb,
        Role::Roughness if packed => Channel::Green,
        Role::Metallic if packed => Channel::Blue,
        Role::Roughness | Role::Metallic | Role::Occlusion | Role::Opacity => Channel::Red,
    };
    let map = Some(Map {
        texture,
        channel,
        uv_set: 0,
        uv_transform: Affine2::IDENTITY,
        wrap: [Wrap::Repeat; 2],
    });
    match role {
        Role::Colour => {
            material.base_color = Vec3::ONE;
            material.base_color_map = map;
        }
        Role::Normal => {
            material.normal_scale = 1.0;
            material.normal_map = map;
        }
        Role::Roughness => {
            material.roughness = 1.0;
            material.roughness_map = map;
        }
        Role::Metallic => {
            material.metallic = 1.0;
            material.metallic_map = map;
        }
        Role::Occlusion => {
            material.occlusion_strength = 1.0;
            material.occlusion_map = map;
        }
        Role::Emissive => {
            material.emissive = Vec3::ONE;
            material.emissive_map = map;
        }
        Role::Opacity => {
            material.opacity = 1.0;
            material.opacity_map = map;
            if material.transparency == Transparency::Opaque {
                material.transparency = Transparency::Blend;
            }
        }
    }
}
