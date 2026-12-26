//! The variants that the scripts of a run place. This is the only door to them: a file is read here once,
//! whatever asks for it again.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::path::{MAIN_SEPARATOR, Path};
use std::rc::Rc;
use std::sync::Arc;

use kassets_core::Folder;
use kassets_core::report::{Finding, FindingKind};
use kassets_core::variants::{Placed as Kept, VARIANTS, VariantError, Variants};

use crate::check::Bench;
use crate::error::{Said, ScriptErrorKind};
use crate::files::Used;
use crate::lines::RanScript;
use crate::settings::{Setting, met};
use crate::things::{Making, Placed};
use crate::words::{nearest, or_which, quoted};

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

pub struct Shelf {
    folder: Folder,
    used: Used,
    /// The scripts of the run, by their rank.
    ran: Rc<RefCell<Vec<RanScript>>>,
    variants: OnceCell<Result<Variants, String>>,
    /// By the rank of the script they are of, and their name. What is wrong stays so for all the run.
    known: RefCell<HashMap<(usize, String), Answer>>,
    pictures: Cell<usize>,
    left: RefCell<Vec<Finding>>,
}

impl Shelf {
    pub fn new(folder: Folder, used: Used, ran: Rc<RefCell<Vec<RanScript>>>) -> Self {
        Self {
            folder,
            used,
            ran,
            variants: OnceCell::new(),
            known: RefCell::default(),
            pictures: Cell::default(),
            left: RefCell::default(),
        }
    }

    /// What was left out of those that were placed.
    pub fn left(&self) -> Vec<Finding> {
        self.left.borrow().clone()
    }

    /// A variant of the script that gives this model back, by the name of its file.
    pub fn variant(&self, bench: &Bench, making: &Making, file: &str) -> Answer {
        let Some(script) = making.home.given_back.get() else {
            let what = "this model has no variant: only the one that a script gives back has some";
            return Err(Said::failed(what));
        };
        let asked = (script, file.to_owned());
        if let Some(known) = self.known.borrow().get(&asked) {
            return known.clone();
        }
        if self.known.borrow().len() == MOST_VARIANTS {
            let what = format!("more than {MOST_VARIANTS} variants are placed");
            return Err(Said::failed(what));
        }
        bench.go_on()?;
        let path = self.ran.borrow()[script].path.clone();
        let read = self.read(bench, making, (&path, file));
        self.known.borrow_mut().insert(asked, read.clone());
        read
    }

    fn read(&self, bench: &Bench, making: &Making, (script, file): (&Path, &str)) -> Answer {
        let of = script.strip_prefix(self.folder.root()).unwrap_or(script);
        let of = of.display();
        let refused = |why: &str| Said {
            kind: ScriptErrorKind::Unreadable,
            ..Said::failed(format!("the variant {} of {of}: {why}", quoted(file)))
        };
        let variants = self.variants.get_or_init(|| {
            let variants = Variants::of(&self.folder).map_err(|error| error.to_string())?;
            // Nothing out of the folder that the scripts may read.
            let is_same = variants.root() == self.folder.root();
            is_same
                .then_some(variants)
                .ok_or_else(|| "the project is another folder".to_owned())
        });
        let variants = variants.as_ref().map_err(|why| refused(why))?;

        let is_name = Path::new(file).file_name() == Some(file.as_ref()) && !file.starts_with('.');
        let whole = self.folder.root().join(VARIANTS);
        let whole = whole.join(format!("{file}.toml"));
        let variant = match variants.open(file) {
            Ok(variant) => variant,
            Err(VariantError::NotThere) => {
                if is_name {
                    self.used.missing(&whole);
                }
                return Err(self.unknown(variants, script, file));
            }
            Err(error) => {
                self.used.variant(&whole);
                // Not where the project is: the script may read what is wrong.
                let root = format!("{}{MAIN_SEPARATOR}", self.folder.root().display());
                return Err(refused(&error.to_string().replace(&root, "")));
            }
        };
        self.used.variant(&whole);
        let model = self.folder.locate(&variant.model);
        if model.ok().as_deref() != Some(script) {
            return Err(self.unknown(variants, script, file));
        }
        bench.keep(variant.weight().saturating_mul(FOR_A_BYTE))?;

        let most = MOST_PICTURES - self.pictures.get();
        let kept = variant.placed(&self.folder, most).ok_or_else(|| {
            refused(&format!(
                "the variants that are placed wear more than {MOST_PICTURES} pictures"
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
        let mut all = self.left.borrow_mut();
        all.extend(unmet.map(|what| say(FindingKind::SettingUnmet, what)));
        all.extend(left.into_iter().map(|what| say(FindingKind::NotRead, what)));

        // A long name is long to look for too.
        let places = changes.iter().count().max(variant.weight() / FOR_A_PLACE);
        // Those of all the places may be on one part, and each part has its own.
        let layers = changes.layered().map(|(_, it)| it.list.len());
        let layers = layers.sum::<usize>().min(MOST_LAYERS);
        Ok(Rc::new(Placed {
            file: file.to_owned(),
            settings,
            changes: (changes.iter().count() > 0).then(|| Arc::new(changes)),
            places: places as u64,
            layers: layers as u64,
        }))
    }

    /// Says that a script has no such variant, and the one that was likely meant: one of whose name the
    /// start was written, or a near one.
    fn unknown(&self, variants: &Variants, script: &Path, file: &str) -> Said {
        let listed = variants.of_model(script).unwrap_or_default();
        let files: Vec<&str> = listed.variants.iter().map(|it| it.file.as_str()).collect();
        let start = file.to_lowercase();
        let mut started = files.iter().copied();
        let started = started.find(|it| !start.is_empty() && it.to_lowercase().starts_with(&start));
        let which = match started.or_else(|| nearest(file, files.iter().copied())) {
            Some(meant) => format!(": {meant:?}?"),
            None => or_which(file, files.iter().copied()),
        };
        let name = script.strip_prefix(self.folder.root()).unwrap_or(script);
        let what = format!("{} has no variant {}{which}", name.display(), quoted(file));
        Said::failed(what)
    }
}
