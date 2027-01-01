//! The variants and the files that the scripts of a run place. This is the only door to them: a file is
//! read here once, whatever asks for it again.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::iter;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use kassets_core::by_hand::MOST_SAID;
use kassets_core::exports::Exports;
use kassets_core::facts::relative;
use kassets_core::model::TextureSource;
use kassets_core::report::{Finding, FindingKind};
use kassets_core::solids::{Place, grouped};
use kassets_core::variants::{Placed as Kept, Summary, VARIANTS, VariantError, Variants, matching};
use kassets_core::{
    Folder, Limits, Model, ReadError, Reading, Sources, is_fbx, is_model, is_texture, project,
    read_with_sources,
};

use crate::bounded;
use crate::check::Bench;
use crate::error::{Said, ScriptErrorKind};
use crate::files::{Stamp, Used};
use crate::library::{DEEPEST, MOST_PARTS, ONE, why_not};
use crate::lines::{Calls, RanScript};
use crate::settings::{Setting, met};
use crate::things::{
    Carried, Content, FileModel, Filed, Grafted, Held, Making, Noted, Part, Placed,
};
use crate::words::{nearest, or_which, quoted};

/// The files that a run asks for, whether they can be read or not.
const MOST_FILES: usize = 100;

/// The names that a run asks for, whether there is such a variant or not.
const MOST_VARIANTS: usize = 100;

/// The pictures of all of them.
const MOST_PICTURES: usize = 1_000;

/// The layers that a part is counted for, once a variant is put on it.
const MOST_LAYERS: usize = 64;

/// The bytes of its file that count as a place that it changes.
const FOR_A_PLACE: usize = 256;

/// What a variant takes once it is read, for each byte of its file, by excess.
const FOR_A_BYTE: usize = 16;

type Answer = Result<Rc<Placed>, Said>;

type FileAnswer = Result<Rc<Filed>, Said>;

/// A file that a record says was exported, its script and the record.
type Exported = (PathBuf, PathBuf, PathBuf);

pub struct Shelf {
    folder: Folder,
    used: Used,
    /// The scripts of the run, by their rank.
    ran: Rc<RefCell<Vec<RanScript>>>,
    variants: OnceCell<Result<Variants, String>>,
    /// All those of the project, by the real path of their model: listed once, when a name is looked for.
    listed: OnceCell<HashMap<PathBuf, Vec<Summary>>>,
    /// By the real path of the model they are of, and their name. What is wrong stays so for all the run.
    known: RefCell<HashMap<(PathBuf, String), Answer>>,
    /// By their real paths, and the same.
    files: RefCell<HashMap<PathBuf, FileAnswer>>,
    /// The files that the records of the project say were exported, with their scripts and their records,
    /// by real paths. None when they are not read.
    exported: OnceCell<Option<Vec<Exported>>>,
    pictures: Cell<usize>,
    /// With the variant that each is about, or none for that of a file and of what a hand placed.
    left: RefCell<Vec<(Option<Rc<Placed>>, Finding)>>,
    /// By the names of the texts where a hand placed something.
    told: RefCell<BTreeMap<String, Rc<RefCell<Told>>>>,
}

/// What was said of a text where a hand placed something: several models may ask for it, and each be made
/// a thousand times.
#[derive(Default)]
pub struct Told {
    /// With the line of each, [`MOST_SAID`] at most.
    pub said: HashSet<(usize, String)>,
    /// How many more there are: the most that one making had, as those that are not kept are not
    /// compared.
    pub more: usize,
}

impl Shelf {
    pub fn new(folder: Folder, used: Used, ran: Rc<RefCell<Vec<RanScript>>>) -> Self {
        Self {
            folder,
            used,
            ran,
            variants: OnceCell::new(),
            listed: OnceCell::new(),
            known: RefCell::default(),
            files: RefCell::default(),
            exported: OnceCell::new(),
            pictures: Cell::default(),
            left: RefCell::default(),
            told: RefCell::default(),
        }
    }

    /// What was left out of those that were placed, but for the variants that no occurrence of the model
    /// wears: another one may be tried in their place. `noted` is of its parts.
    pub fn left(&self, noted: &[Noted]) -> Vec<Finding> {
        let given = noted.iter().flat_map(|it| &it.given_by);
        let worn = given.flat_map(|all| all.iter());
        let worn = worn.filter_map(|it| it.variant.as_ref()).map(Rc::as_ptr);
        let worn: HashSet<*const Placed> = worn.collect();
        let left = self.left.borrow();
        let seen = left.iter().filter(|(of, _)| {
            let of = of.as_ref();
            of.is_none_or(|it| worn.contains(&Rc::as_ptr(it)))
        });
        let told = self.told.borrow();
        let more = told.iter().map(|(file, told)| (file, told.borrow().more));
        let more = more.filter(|(_, more)| *more > 0).map(|(file, more)| {
            let what = format!(
                "and {} more: only the first {MOST_SAID} are said",
                grouped(more as u64)
            );
            Finding::new(FindingKind::NotPlaced, file, what)
        });
        seen.map(|(_, finding)| finding.clone())
            .chain(more)
            .collect()
    }

    /// What was said of a text where a hand placed something, by its name.
    pub fn told(&self, file: &str) -> Rc<RefCell<Told>> {
        let mut told = self.told.borrow_mut();
        Rc::clone(told.entry(file.to_owned()).or_default())
    }

    /// Says something of what a hand placed.
    pub fn say(&self, finding: Finding) {
        self.left.borrow_mut().push((None, finding));
    }

    /// A script of the run by its rank, as the errors say it.
    pub fn script_named(&self, script: usize) -> String {
        let path = self.ran.borrow().get(script).map(|ran| ran.path.clone());
        path.map_or_else(String::new, |path| self.name_of(&path))
    }

    /// The folder of a script of the run, by its rank: the one it writes its paths from.
    pub fn folder_of(&self, script: usize) -> Option<PathBuf> {
        let ran = self.ran.borrow();
        ran.get(script)?.path.parent().map(Path::to_path_buf)
    }

    /// The real path of the file, or of the script that gives this model back: what its variants are of.
    fn model_of(&self, making: &Making) -> Result<PathBuf, Said> {
        match (&making.home.file, making.home.given_back.get()) {
            (Some(filed), _) => Ok(filed.path.clone()),
            (None, Some(script)) => Ok(self.ran.borrow()[script].path.clone()),
            (None, None) => {
                let what =
                    "this model has no variant: only the one that a script gives back has some";
                Err(Said::failed(what))
            }
        }
    }

    /// A variant by its name or by its file, as someone types it.
    pub fn variant_named(&self, bench: &Bench, making: &Making, given: &str) -> Answer {
        let path = self.model_of(making)?;
        let listed = self.of_model(bench, self.variants()?, &path)?;
        let found = matching(listed, given, |it| (&it.file, &it.name));
        match found[..] {
            [one] => self.variant(bench, making, &one.file),
            // It says why.
            [] => self.variant(bench, making, given),
            _ => {
                // One may be called as the file of another: with its ending, it is the file.
                let files = found.iter().map(|it| {
                    let file = format!("{}.toml", it.file);
                    format!("{file:?}")
                });
                let files = files.collect::<Vec<_>>().join(" or ");
                let what = format!(
                    "{} variants of {} are {}: give one by its file, {files}",
                    grouped(found.len() as u64),
                    self.name_of(&path),
                    quoted(given)
                );
                Err(Said::failed(what))
            }
        }
    }

    fn variants(&self) -> Result<&Variants, Said> {
        let variants = self.variants.get_or_init(|| {
            let variants = Variants::of(&self.folder).map_err(|error| error.to_string())?;
            // Nothing out of the folder that the scripts may read.
            let is_same = variants.root() == self.folder.root();
            is_same
                .then_some(variants)
                .ok_or_else(|| "the project is another folder".to_owned())
        });
        variants.as_ref().map_err(|why| Said {
            kind: ScriptErrorKind::Unreadable,
            ..Said::failed(why)
        })
    }

    /// The variants of a model, by its real path. A folder that cannot be listed has none.
    fn of_model(
        &self,
        bench: &Bench,
        variants: &Variants,
        path: &Path,
    ) -> Result<&[Summary], Said> {
        let all = match self.listed.get() {
            Some(all) => all,
            None => {
                let listed = variants.list_while(&|| bench.go_on().is_ok());
                bench.go_on()?;
                let mut all: HashMap<PathBuf, Vec<Summary>> = HashMap::new();
                for variant in listed.unwrap_or_default().variants {
                    bench.go_on()?;
                    if let Ok(model) = self.folder.locate(&variant.model) {
                        all.entry(model).or_default().push(variant);
                    }
                }
                self.listed.get_or_init(|| all)
            }
        };
        Ok(all.get(path).map(Vec::as_slice).unwrap_or_default())
    }

    /// A variant of the file, or of the script that gives this model back, by the name of its file.
    pub fn variant(&self, bench: &Bench, making: &Making, file: &str) -> Answer {
        self.opened(bench, making, file, false)
    }

    /// The same, that a trial asks for. When it is gone, the run goes on without it, and there is one for each
    /// move of a hand: the one that was meant is not looked for.
    pub fn tried_variant(&self, bench: &Bench, making: &Making, file: &str) -> Answer {
        self.opened(bench, making, file, true)
    }

    fn opened(&self, bench: &Bench, making: &Making, file: &str, is_tried: bool) -> Answer {
        let path = self.model_of(making)?;
        let asked = (path.clone(), file.to_owned());
        if let Some(known) = self.known.borrow().get(&asked) {
            return known.clone();
        }
        if self.known.borrow().len() == MOST_VARIANTS {
            let what = format!("more than {MOST_VARIANTS} variants are placed");
            return Err(Said::failed(what));
        }
        bench.go_on()?;
        let read = self.read(bench, making, (&path, file), is_tried);
        self.known.borrow_mut().insert(asked, read.clone());
        read
    }

    fn read(
        &self,
        bench: &Bench,
        making: &Making,
        (script, file): (&Path, &str),
        is_tried: bool,
    ) -> Answer {
        let of = script.strip_prefix(self.folder.root()).unwrap_or(script);
        let of = of.display();
        let refused = |why: &str| Said {
            kind: ScriptErrorKind::Unreadable,
            ..Said::failed(format!("the variant {} of {of}: {why}", quoted(file)))
        };
        let variants = self.variants().map_err(|said| refused(&said.what))?;
        let unknown = || match is_tried {
            true => self.no_variant(script, file, ""),
            false => self.unknown(bench, variants, script, file),
        };

        let is_name = Path::new(file).file_name() == Some(file.as_ref()) && !file.starts_with('.');
        let whole = self.folder.root().join(VARIANTS);
        let whole = whole.join(format!("{file}.toml"));
        self.used.way(&self.folder, &whole);
        let stamp = Stamp::of(&whole);
        let variant = match variants.open(file) {
            Ok(variant) => variant,
            Err(VariantError::NotThere) => {
                if is_name {
                    self.used.missing(&whole);
                }
                return Err(unknown());
            }
            Err(error) => {
                self.used.variant(&whole, stamp);
                // Not where the project is: the script may read what is wrong.
                let root = format!("{}{MAIN_SEPARATOR}", self.folder.root().display());
                return Err(refused(&error.to_string().replace(&root, "")));
            }
        };
        self.used.variant(&whole, stamp);
        let model = self.folder.locate(&variant.model);
        if model.ok().as_deref() != Some(script) {
            return Err(unknown());
        }
        bench.keep(variant.weight().saturating_mul(FOR_A_BYTE))?;

        let most = MOST_PICTURES - self.pictures.get();
        let kept = variant.placed(&self.folder, most).ok_or_else(|| {
            refused(&format!(
                "the variants that are placed wear more than {} pictures",
                grouped(MOST_PICTURES as u64)
            ))
        })?;
        let Kept {
            changes,
            pictures,
            missing,
            left,
        } = kept;
        let count = pictures.len() + missing.len();
        self.pictures.set(self.pictures.get() + count);
        for picture in &pictures {
            self.used.texture(picture);
        }
        for picture in &missing {
            self.used.missing(picture);
        }

        let settings: Vec<&Setting> = making.settings.iter().map(|it| &**it).collect();
        let (settings, unmet) = met(&settings, changes.choices());
        let unmet = unmet.into_iter().map(|it| it.to_string());
        let place = format!("the variant {file}.toml of {of}");
        let say = |kind, what: String| Finding::new(kind, place.clone(), what);
        let unmet = unmet.map(|what| say(FindingKind::SettingUnmet, what));
        let left = left.into_iter().map(|what| say(FindingKind::NotRead, what));
        let said: Vec<Finding> = unmet.chain(left).collect();

        // A long name is long to look for too.
        let places = changes.iter().count().max(variant.weight() / FOR_A_PLACE);
        // Those of all the places may be on one part, and each part has its own.
        let layers = changes.layered().map(|(_, it)| it.list.len());
        let layers = layers.sum::<usize>().min(MOST_LAYERS);
        let placed = Rc::new(Placed {
            file: file.to_owned(),
            settings,
            changes: (changes.iter().count() > 0).then(|| Arc::new(changes)),
            places: places as u64,
            layers: layers as u64,
        });
        let said = said.into_iter().map(|it| (Some(Rc::clone(&placed)), it));
        self.left.borrow_mut().extend(said);
        Ok(placed)
    }

    /// The path of a file from the root of the project, as the errors say it.
    pub fn name_of(&self, path: &Path) -> String {
        relative(&self.folder, path)
    }

    /// A file of the project that a script in the folder `from` places, by the path it writes. `calls` led
    /// to it.
    pub fn file(&self, bench: &Bench, from: &Path, written: &str, calls: &Calls) -> FileAnswer {
        // Before it is looked for: a script is not to be read as a model.
        if !is_model(Path::new(written)) {
            let what =
                "ka.file reads a .glb, .gltf or .fbx file: a script is asked for with require";
            return Err(Said::failed(what));
        }
        let path = self.folder.find(from, written).map_err(|refused| {
            let why = why_not(&self.folder, &self.used, from, written, &refused);
            Said {
                kind: ScriptErrorKind::Unreadable,
                ..Said::failed(format!("{}: {why}", quoted(written)))
            }
        })?;
        if let Some(known) = self.files.borrow().get(&path) {
            return known.clone();
        }
        if self.files.borrow().len() == MOST_FILES {
            let what = format!("more than {MOST_FILES} files are placed");
            return Err(Said::failed(what));
        }
        bench.go_on()?;
        self.used.model(&path);
        let read = self.read_file(bench, (from, &path), calls);
        self.files.borrow_mut().insert(path, read.clone());
        read
    }

    fn read_file(&self, bench: &Bench, (from, path): (&Path, &Path), calls: &Calls) -> FileAnswer {
        let name = self.name_of(path);
        if let Some((script, record)) = self.exported(bench, path)? {
            // It may be read once the record is gone.
            self.used.model(&record);
            let what = format!(
                "{name} is an export of {}: ask for it with require({:?})",
                self.name_of(&script),
                asked_as(from, &script),
            );
            return Err(Said::failed(what));
        }
        let refused = |why: &str| Said {
            kind: ScriptErrorKind::Unreadable,
            ..Said::failed(format!("{name}: {}", self.without_root(why)))
        };
        // What is left to the run bounds the reading: several files share it.
        let left = bench.left()?;
        let most = Limits::default();
        let limits = Limits {
            file: most.file.min(left.bytes),
            memory: most.memory.min(left.bytes),
            triangles: bench.most_shown,
            time: most.time.min(bench.time_left()),
        };
        // Its size may change.
        self.used.project(&project::file_of(&self.folder));
        let (reading, sources) = self.reading(path, &limits).map_err(refused)?;
        self.follow(path, &sources);
        let reading = reading.map_err(|error| {
            let at = if error.place.is_empty() {
                String::new()
            } else {
                format!("{}: ", error.place)
            };
            refused(&format!("{at}{}", error.what))
        })?;
        bench.go_on()?;
        let (reading, _) = reading.corrected(project::size_of(&self.folder, path));
        let model = reading.model;
        // Those of the volumes left the meshes, and are kept as they are.
        let shapes = model.volume_shapes().into_iter().map(|it| &it.mesh);
        let triangles = model.meshes.iter().chain(shapes);
        let triangles = triangles.map(|it| it.triangle_count() as u64);
        // What is read, and its copy in the model of the script.
        let weight = weight_of(&model).saturating_mul(2);
        bench.take(triangles.sum(), weight).map_err(|said| Said {
            what: format!("{name}: {}", said.what),
            ..said
        })?;

        let textures = model.textures.iter().map(|it| &it.source);
        let pictures: Vec<&PathBuf> = textures
            .filter_map(|source| match source {
                TextureSource::File(path) => Some(path),
                TextureSource::Embedded(_) | TextureSource::Missing(_) => None,
            })
            .collect();
        let count = self.pictures.get() + pictures.len();
        if count > MOST_PICTURES {
            let what = format!(
                "the files and the variants that are placed wear more than {} pictures",
                grouped(MOST_PICTURES as u64)
            );
            return Err(refused(&what));
        }
        self.pictures.set(count);
        for picture in pictures {
            self.used.texture(picture);
        }
        let from = path.parent().unwrap_or(self.folder.root());
        for texture in &model.textures {
            if let TextureSource::Missing(written) = &texture.source
                && !written.is_empty()
                && let Some(file) = self.folder.whole_uri(from, written)
            {
                self.used.missing(&file);
            }
        }
        let mut left = self.left.borrow_mut();
        for finding in reading.findings {
            let place = match finding.place.as_str() {
                "" => name.clone(),
                place => format!("{name}: {place}"),
            };
            let what = self.without_root(&finding.what);
            let finding = Finding {
                place,
                what,
                // Of the file: the model has others.
                texture: None,
                ..finding
            };
            left.push((None, finding));
        }
        drop(left);

        let stem = path.file_stem().unwrap_or_default();
        let file = Rc::new(FileModel {
            model,
            path: Arc::from(path),
            files: iter::once(path.to_owned()).chain(sources.files).collect(),
            stem: stem.to_string_lossy().into_owned(),
        });
        let (part, holder) = part_of_file(bench, &file, &name, calls)?;
        Ok(Rc::new(Filed {
            path: path.to_owned(),
            part,
            model: file,
            holder,
        }))
    }

    /// Reads a file. An FBX is read in a thread of its own, for the time that is left to the run: one
    /// that takes longer is left to itself as a script is, and they are bounded together.
    fn reading(
        &self,
        path: &Path,
        limits: &Limits,
    ) -> Result<(Result<Reading, ReadError>, Sources), &'static str> {
        let (time, in_thread) = (limits.time, is_fbx(path));
        let limits = Limits {
            // The thread that waits ends with the one that reads.
            time: if in_thread { Duration::MAX } else { time },
            ..limits.clone()
        };
        let (folder, path) = (self.folder.clone(), path.to_owned());
        let read = move || {
            let mut sources = Sources::default();
            let reading = read_with_sources(&folder, &path, &limits, &mut sources);
            (reading, sources)
        };
        if in_thread {
            bounded(time, read)
        } else {
            Ok(read())
        }
    }

    /// The files that a file is made of: the run may give another model when they change, or come.
    fn follow(&self, path: &Path, sources: &Sources) {
        // Its pictures are counted with the others.
        for file in sources.files.iter().filter(|it| !is_texture(it)) {
            self.used.model(file);
        }
        let from = path.parent().unwrap_or(self.folder.root());
        for written in sources.missing.iter().filter(|it| !it.is_empty()) {
            if let Some(file) = self.folder.whole_uri(from, written) {
                self.used.missing(&file);
            }
        }
    }

    /// The script that a file is an export of, and the record that says so. Records out of the folder that
    /// the scripts may read are not read.
    fn exported(&self, bench: &Bench, path: &Path) -> Result<Option<(PathBuf, PathBuf)>, Said> {
        let exported = self.exported.get_or_init(|| {
            let exports = Exports::of(&self.folder).ok()?;
            if exports.root() != self.folder.root() {
                return None;
            }
            let listed = exports.list().ok()?;
            let root = exports.root();
            let all = listed.exports.iter().map(|it| {
                let record = root.join(it.record_path());
                (root.join(&it.file), root.join(&it.script), record)
            });
            Some(all.collect())
        });
        let Some(exported) = exported else {
            return Ok(None);
        };
        bench.go_on()?;
        let found = exported.iter().find(|(file, _, _)| file == path);
        Ok(found.map(|(_, script, record)| (script.clone(), record.clone())))
    }

    /// A text without the place of the project: the script may read what is wrong.
    fn without_root(&self, text: &str) -> String {
        let root = format!("{}{MAIN_SEPARATOR}", self.folder.root().display());
        text.replace(&root, "")
            .replace(&root[..root.len() - 1], ".")
    }

    /// Says that a script has no such variant, and the one that was likely meant: one of whose name the
    /// start was written, or a near one.
    fn unknown(&self, bench: &Bench, variants: &Variants, script: &Path, file: &str) -> Said {
        let listed = match self.of_model(bench, variants, script) {
            Ok(listed) => listed,
            // The run has to stop.
            Err(said) => return said,
        };
        let files: Vec<&str> = listed.iter().map(|it| it.file.as_str()).collect();
        let start = file.to_lowercase();
        let mut started = files.iter().copied();
        let started = started.find(|it| !start.is_empty() && it.to_lowercase().starts_with(&start));
        let which = match started.or_else(|| nearest(file, files.iter().copied())) {
            Some(meant) => format!(": {meant:?}?"),
            None => or_which(file, files.iter().copied()),
        };
        self.no_variant(script, file, &which)
    }

    fn no_variant(&self, script: &Path, file: &str, which: &str) -> Said {
        let name = script.strip_prefix(self.folder.root()).unwrap_or(script);
        let what = format!("{} has no variant {}{which}", name.display(), quoted(file));
        Said::failed(what)
    }
}

/// The path that `require` takes in the folder `from` for a script: with its extension.
fn asked_as(from: &Path, script: &Path) -> String {
    let from: Vec<_> = from.components().collect();
    let to: Vec<_> = script.components().collect();
    let same = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let up = from.len() - same;
    let mut steps = if up == 0 {
        vec![".".to_owned()]
    } else {
        vec!["..".to_owned(); up]
    };
    let down = to[same..].iter().map(|it| it.as_os_str().to_string_lossy());
    steps.extend(down.map(|it| it.into_owned()));
    steps.join("/")
}

/// What a model that was read holds, by excess.
fn weight_of(model: &Model) -> u64 {
    let shapes = model.volume_shapes().into_iter().map(|it| &it.mesh);
    let surfaces = model
        .meshes
        .iter()
        .chain(shapes)
        .flat_map(|it| &it.surfaces);
    let surfaces = surfaces.map(|it| {
        let uvs: usize = it.uv_sets.iter().map(Vec::len).sum();
        it.positions.len() * 12
            + it.normals.len() * 12
            + it.tangents.len() * 16
            + uvs * 8
            + it.colours.len() * 16
            + it.triangles.len() * 12
            + 64
    });
    let pictures = model.textures.iter().map(|it| match &it.source {
        TextureSource::Embedded(bytes) => bytes.len(),
        TextureSource::Missing(written) => written.len(),
        TextureSource::File(_) => 0,
    });
    let parts = model.parts.len() * ONE + model.materials.len() * ONE;
    // A name in a file has no end.
    let names = model.parts.iter().map(|it| it.name.len());
    let names = names.chain(model.meshes.iter().map(|it| it.name.len()));
    let names = names.chain(model.materials.iter().map(|it| it.name.len()));
    let names = names.chain(model.textures.iter().map(|it| it.name.len()));
    let all = surfaces.sum::<usize>() + pictures.sum::<usize>() + parts + names.sum::<usize>();
    all as u64
}

/// The part of a file, made once for all its occurrences: the one at its root, or one of the name of the
/// file that holds them when there are several, and whether it is that one. Each part keeps the place, and
/// the stretch, that the file gives it, and the rank too: the parts that are hidden count.
fn part_of_file(
    bench: &Bench,
    file: &Rc<FileModel>,
    name: &str,
    calls: &Calls,
) -> Result<(Part, bool), Said> {
    let model = &file.model;
    let too_far = |part: &str| {
        let what = format!(
            "{name}: the part {} is too far, or is no place",
            quoted(part)
        );
        Said::failed(what)
    };
    let mut under: Vec<Vec<usize>> = vec![Vec::new(); model.parts.len()];
    let mut roots = Vec::new();
    for (at, part) in model.parts.iter().enumerate() {
        match part.parent {
            Some(parent) => under[parent].push(at),
            None => roots.push(at),
        }
    }
    bench.keep(model.parts.len().saturating_mul(ONE))?;
    let holder = roots.len() > 1;
    // Each part comes after the one that holds it.
    let mut made: Vec<Option<Part>> = vec![None; model.parts.len()];
    for at in (0..model.parts.len()).rev() {
        bench.go_on()?;
        let part = &model.parts[at];
        let mut things = Vec::new();
        let (mut parts, mut triangles, mut deep) = (1_u64, 0_u64, 0);
        if let Some(mesh) = part.mesh {
            triangles += model.meshes[mesh].triangle_count() as u64;
            let file = Rc::clone(file);
            things.push(Held::Mesh(Grafted { file, mesh }));
        }
        for &inside in &under[at] {
            let Some(inside) = made[inside].take() else {
                continue;
            };
            parts = parts.saturating_add(inside.content.parts);
            triangles = triangles.saturating_add(inside.content.triangles);
            deep = deep.max(inside.content.deep);
            things.push(Held::Part(inside));
        }
        let place = Place::of_matrix(part.local).ok_or_else(|| too_far(&part.name))?;
        // The root alone is where it is placed.
        let rank = (part.parent.is_some() || holder).then_some(part.rank);
        made[at] = Some(file_part(
            (&part.name, rank),
            place,
            (things, part.volume.clone().map(Carried::Given)),
            calls,
            (parts, triangles, deep + 1),
        ));
    }
    let mut roots = roots.into_iter().filter_map(|at| made[at].take());
    let root = match (roots.next(), roots.next()) {
        (Some(root), None) => root,
        (first, second) => {
            let all: Vec<Part> = first.into_iter().chain(second).chain(roots).collect();
            let parts = all.iter().map(|it| it.content.parts).sum::<u64>() + 1;
            let triangles = all.iter().map(|it| it.content.triangles).sum();
            let deep = all
                .iter()
                .map(|it| it.content.deep)
                .max()
                .unwrap_or_default()
                + 1;
            let things = all.into_iter().map(Held::Part).collect();
            file_part(
                (&file.stem, None),
                Place::HERE,
                (things, None),
                calls,
                (parts, triangles, deep),
            )
        }
    };
    let content = &root.content;
    let most = bench.most_shown;
    let over = if content.deep > DEEPEST {
        format!("{name}: more than {DEEPEST} parts are inside each other")
    } else if content.parts > MOST_PARTS {
        format!(
            "{name} holds {} parts: {} at most",
            grouped(content.parts),
            grouped(MOST_PARTS)
        )
    } else if content.triangles > most {
        format!(
            "{name} shows {} triangles: {} at most",
            grouped(content.triangles),
            grouped(most)
        )
    } else {
        return Ok((root, holder));
    };
    Err(Said {
        kind: ScriptErrorKind::TooMuchMemory,
        ..Said::failed(over)
    })
}

fn file_part(
    (name, rank): (&str, Option<usize>),
    place: Place,
    (things, volume): (Vec<Held>, Option<Carried>),
    calls: &Calls,
    (parts, triangles, deep): (u64, u64, usize),
) -> Part {
    let name: Rc<str> = name.into();
    let content = Content {
        name: Rc::clone(&name),
        things,
        calls: Arc::clone(calls),
        parts,
        triangles,
        deep,
        rank,
        volume,
        is_point: false,
        role: None,
        points: OnceCell::new(),
    };
    Part {
        name,
        place,
        before: None,
        content: Rc::new(content),
        named: None,
        label: None,
        id: None,
        apart: None,
        matter: None,
        given_by: None,
        holds: None,
    }
}
