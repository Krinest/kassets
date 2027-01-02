//! The size of a folder, or of several models at once, corrected in the row of the bar: whom it may be
//! for is counted here, away from the window, and what is asked for is written with one step to undo. The
//! models by what corrects them are listed here too. The rules are those of the core and of `ka size`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_design_system::{Icon, Menu, Toast, toast};
use gpui_kit::{App, AppContext, Context, Pixels, Point, SharedString, WeakEntity, Window};
use kassets_core::Folder;
use kassets_core::facts::Size;
use kassets_core::project::{self, ProjectError, Resize};
use kassets_core::scripts::is_script;
use kassets_core::sizes::{Correction, Sizes};
use kassets_core::solids::grouped;
use kassets_render::Loaded;

use super::column::Entry;
use super::filing::of_file;
use super::sizing::sizes_not_kept;
use super::{Library, Page, text};
use crate::output::shown;
use crate::window::choice::Choice;
use crate::window::pose::Pose;
use crate::window::sizes::times;
use crate::window::view::{By, OnSizes, Whom};

/// The heading of the models that have a line of their own.
const OWN: &str = "Models";

/// What the size is asked for.
#[derive(Clone, Copy)]
pub enum Of {
    /// What is chosen in the library, or the model of the tab.
    Chosen,
    /// A category, by its id.
    Category(usize),
}

/// What is known of the sizes of the models of a folder.
#[derive(Default)]
pub struct Scaling {
    /// The sizes that the files say, of the models that were read.
    read: HashMap<PathBuf, Size>,
    open: Option<Open>,
    /// Goes up each time the row is asked for: the last one wins.
    asks: u64,
    is_counting: bool,
    /// What corrects the models: the names of the groups of the list.
    pub(super) groups: Vec<SharedString>,
    is_listing: bool,
    /// They have to be listed once more.
    is_due: bool,
}

/// The row that is open.
struct Open {
    /// What there was before it.
    choice: Choice,
    pose: Pose,
    models: Arc<Vec<Member>>,
    asked: Arc<Asked>,
    /// Those of the row, in the same order.
    whose: Vec<Whose>,
}

/// A model of the opened folder.
#[derive(Clone)]
struct Member {
    number: usize,
    path: PathBuf,
    /// Where it really is: a link is said by the place where it leads.
    real: PathBuf,
    file: SharedString,
    is_script: bool,
    by: Option<Correction>,
    /// As its file says it.
    size: Option<Size>,
    /// Its size is not known yet, and may come.
    is_awaited: bool,
}

/// Whom the row was asked for, and what the project says.
struct Asked {
    folder: Folder,
    sizes: Sizes,
    numbers: HashSet<usize>,
    is_category: bool,
}

enum Whose {
    /// Their real paths, each with the size its file says.
    Models(Vec<(PathBuf, Option<Size>)>),
    Folder {
        path: PathBuf,
        place: String,
    },
}

/// What the row says.
struct Counted {
    whom: Vec<Whom>,
    whose: Vec<Whose>,
    /// The one to open it on, and what to try there.
    at: usize,
    proposed: Option<f64>,
}

impl Scaling {
    /// A model was read.
    pub(super) fn knows(&mut self, path: &Path, loaded: &Loaded) {
        let by = loaded.correction.as_ref().map_or(1.0, |by| by.factor);
        let size = loaded.facts.size_m.map(|size| Size {
            width: size.width / by,
            depth: size.depth / by,
            height: size.height / by,
        });
        match size {
            Some(size) => self.read.insert(path.to_owned(), size),
            None => self.read.remove(path),
        };
    }

    /// Another folder is opened.
    pub(super) fn leave(&mut self) {
        *self = Self {
            asks: self.asks + 1,
            ..Self::default()
        };
    }
}

/// Whether a place is this folder or in it.
fn is_in(place: &str, folder: &str) -> bool {
    folder == "./" || place.starts_with(folder)
}

fn sides(size: Size) -> [f64; 3] {
    [size.width, size.depth, size.height]
}

/// Those of the folder that have a size of their own, or by a folder inside, keep it.
fn is_apart(model: &Member, folder: &str) -> bool {
    let by = model.by.as_ref();
    by.is_some_and(|by| by.place != folder && is_in(&by.place, folder))
}

/// What the row says of a folder, given by its place, or of models. `now` is the factor they have.
fn whom(name: String, folder: Option<&str>, models: &[&Member], now: Option<f64>) -> Whom {
    let scripts = models.iter().filter(|it| it.is_script).count();
    let files = models.iter().copied().filter(|it| !it.is_script);
    let (apart, given): (Vec<&Member>, Vec<&Member>) =
        files.partition(|it| folder.is_some_and(|folder| is_apart(it, folder)));
    let said = given.iter().filter_map(|it| it.size);
    let said = said.map(|size| {
        let [width, depth, height] = sides(size);
        [width, depth, height, size.longest()].map(|side| [side, side])
    });
    let said = said.reduce(|one, other| {
        [0, 1, 2, 3].map(|side| {
            let ([low, high], [least, most]) = (one[side], other[side]);
            [low.min(least), high.max(most)]
        })
    });
    Whom {
        name: name.into(),
        is_folder: folder.is_some(),
        files: Arc::new(given.iter().map(|it| it.file.clone()).collect()),
        apart: apart.len(),
        scripts,
        unknown: given.iter().filter(|it| it.is_awaited).count(),
        said,
        now,
    }
}

/// The folders that hold all these models, from the nearest one up to the opened one.
fn around(root: &Path, models: &[&Member]) -> Vec<PathBuf> {
    let Some((first, others)) = models.split_first() else {
        return Vec::new();
    };
    let folders = first.real.ancestors().skip(1);
    let folders = folders.take_while(|at| at.starts_with(root));
    let holds = |at: &&Path| others.iter().all(|it| it.real.starts_with(at));
    folders.filter(holds).map(Path::to_owned).collect()
}

/// For the background: everyone the size may be for. First what was asked for, then the folders it is
/// in. A category is a folder when that one holds all its models and no other.
fn count(asked: &Asked, models: &[Member]) -> Counted {
    let (sizes, root) = (&asked.sizes, asked.folder.root());
    let chosen = models
        .iter()
        .filter(|it| asked.numbers.contains(&it.number));
    let chosen: Vec<&Member> = chosen.collect();
    let files: Vec<&Member> = chosen.iter().copied().filter(|it| !it.is_script).collect();
    let folders = around(root, &chosen);
    let under = |at: &Path| -> Vec<&Member> {
        let held = models.iter().filter(|it| it.real.starts_with(at));
        held.collect()
    };
    let nearest = folders.first().map(|at| under(at).len());
    let is_folder = asked.is_category && nearest == Some(chosen.len());

    let (mut all, mut whose, mut held) = (Vec::new(), Vec::new(), Vec::new());
    if !is_folder {
        let factor = |it: &&Member| it.by.as_ref().map_or(1.0, |by| by.factor);
        let first = files.first().map(factor);
        let now = first.filter(|first| files.iter().all(|it| factor(it) == *first));
        let name = match files.len() {
            1 => "This model".to_owned(),
            many => format!("{} models", grouped(many as u64)),
        };
        all.push(whom(name, None, &chosen, now));
        let real = files.iter().map(|it| (it.real.clone(), it.size));
        whose.push(Whose::Models(real.collect()));
        held.push(0);
    }
    for path in folders {
        let Some(place) = sizes.place(&path, true) else {
            continue;
        };
        let inside = under(&path);
        // The highest of those that hold the same models says it, but for one that has a line, or that
        // was asked for.
        let is_same = held.last() == Some(&inside.len()) && path != root;
        let has_line = match whose.last() {
            Some(Whose::Folder { place, .. }) => sizes.get(place).is_some(),
            _ => true,
        };
        if is_same && !has_line && !(is_folder && all.len() == 1) {
            all.pop();
            whose.pop();
            held.pop();
        }
        let above = || sizes.above(&path).map_or(1.0, |above| above.factor);
        let now = sizes.get(&place).unwrap_or_else(above);
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let name = format!("{}/", shown(&name));
        all.push(whom(name, Some(&place), &inside, Some(now)));
        held.push(inside.len());
        whose.push(Whose::Folder { path, place });
    }

    let at_place = |wanted: &str| {
        let mut places = whose.iter();
        places.position(|it| matches!(it, Whose::Folder { place, .. } if is_in(wanted, place)))
    };
    let by = files.first().and_then(|it| it.by.as_ref());
    let by = by.filter(|by| !by.is_own() && files.iter().all(|it| it.by.as_ref() == Some(*by)));
    let (mut at, mut proposed) = (0, None);
    if let Some(by) = by {
        // Where the size they have comes from.
        at = at_place(&by.place).unwrap_or(0);
    } else if let [one] = files[..] {
        let known = models.iter();
        let known = known.filter_map(|it| Some((it.real.as_path(), it.size?)));
        if let Some(Correction { factor, place }) = sizes.proposed(&one.real, known) {
            proposed = Some(factor);
            if place.ends_with('/') {
                at = at_place(&place).unwrap_or(all.len() - 1);
            }
            // Nothing is said of a folder where the size of a model is not known yet.
            while at > 0 && all[at].unknown > 0 {
                at -= 1;
            }
        }
    }
    Counted {
        whom: all,
        whose,
        at,
        proposed,
    }
}

impl Whose {
    /// For the background. What is written for them.
    fn resize(&self, by: By) -> Result<Vec<Resize>, ProjectError> {
        let of = |path: &Path, is_folder, factor| Resize {
            path: path.to_owned(),
            is_folder,
            factor: Some(factor),
        };
        match (self, by) {
            (Self::Folder { path, .. }, By::Times(factor)) => Ok(vec![of(path, true, factor)]),
            (Self::Folder { .. }, By::Side(..)) => Err(nonsense("a folder has no length")),
            (Self::Models(models), by) => {
                let mut seen = HashSet::new();
                let mut all = Vec::new();
                for (path, size) in models {
                    // Two links may lead to one model.
                    if !seen.insert(path) {
                        continue;
                    }
                    let factor = match (by, size) {
                        (By::Times(factor), None) => Some(factor),
                        // It is not known which factor would make it.
                        (By::Side(..), None) => continue,
                        (by, Some(size)) => by.factor(sides(*size)),
                    };
                    let name = || path.file_name().unwrap_or_default().to_string_lossy();
                    let why = || nonsense(&format!("{} cannot have this size", shown(&name())));
                    all.push(of(path, false, factor.ok_or_else(why)?));
                }
                Ok(all)
            }
        }
    }

    /// How it is said once it is done, for so many models.
    fn said(&self, by: By, count: usize) -> String {
        let (are, files) = match count {
            1 => ("is", "its file"),
            _ => ("are", "their files"),
        };
        let models = match count {
            1 => "1 model".to_owned(),
            many => format!("{} models", grouped(many as u64)),
        };
        let who = match self {
            Self::Models(models) if models.len() == 1 => shown(
                &models[0]
                    .0
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy(),
            ),
            Self::Models(_) => models,
            Self::Folder { place, .. } => format!("{models} of {}", shown(place)),
        };
        match by {
            By::Times(1.0) => format!("{who} {are} as {files}"),
            By::Times(_) => format!("{who} {are} {} {files}", by.said()),
            By::Side(..) => format!("{who} {are} {}", by.said()),
        }
    }
}

fn nonsense(what: &str) -> ProjectError {
    ProjectError::Unwritable(io::Error::new(io::ErrorKind::InvalidInput, what))
}

/// What corrects the models of a folder: the names of the groups, in their order, and the group of
/// each model by its number.
type Corrected = (Vec<SharedString>, HashMap<usize, usize>);

/// For the background. None is corrected when the file is not understood.
fn corrected(folder: &Folder, models: Vec<(usize, PathBuf)>) -> Corrected {
    let sizes = project::sizes(folder).ok();
    let sizes = sizes.filter(|sizes| sizes.iter().next().is_some());
    let Some(sizes) = sizes else {
        return Corrected::default();
    };
    // Those of a folder first, by its place.
    let mut all: BTreeMap<(bool, String), (f64, Vec<usize>)> = BTreeMap::new();
    for (number, path) in models {
        if is_script(&path) {
            continue;
        }
        let real = folder.locate(&path).ok();
        let by = real.and_then(|real| sizes.of(&real));
        if let Some(by) = by.filter(|by| by.factor != 1.0) {
            let is_own = by.is_own();
            let place = if is_own { String::new() } else { by.place };
            let group = all.entry((is_own, place));
            let group = group.or_insert((by.factor, Vec::new()));
            group.1.push(number);
        }
    }
    let (mut names, mut of) = (Vec::new(), HashMap::new());
    for (rank, ((is_own, place), (factor, numbers))) in all.into_iter().enumerate() {
        names.push(match is_own {
            true => OWN.into(),
            false => format!("{} {}", shown(&place), times(factor)).into(),
        });
        of.extend(numbers.into_iter().map(|number| (number, rank)));
    }
    (names, of)
}

/// What opens the row, in a menu.
pub(super) fn size_entry(
    menu: Menu,
    id: &'static str,
    of: Of,
    library: WeakEntity<Library>,
) -> Menu {
    let open = move |window: &mut Window, cx: &mut App| {
        let library = library.clone();
        // Once the menu has given the keyboard back.
        window.defer(cx, move |window, cx| {
            // The window may be closed.
            let _ = library.update(cx, |library, cx| library.open_sizes(of, window, cx));
        });
    };
    menu.entry(id, "Sizes…", Some(Icon::Lucide("scaling")), open)
        .detail("Shift S")
}

impl Library {
    /// The size that the file of a model says, None when it has none. None outside as long as that is
    /// not known. Nothing is read for it.
    fn said_size(&self, path: &Path) -> Option<Option<Size>> {
        let made = self.pictures.as_ref().and_then(|it| it.size(path));
        let read = || self.scaling.read.get(path).copied().map(Some);
        made.or_else(read)
    }

    /// What the row does.
    pub(super) fn sizes_asked(
        &mut self,
        asked: &OnSizes,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match asked {
            OnSizes::Open => self.open_sizes(Of::Chosen, window, cx),
            OnSizes::Give(at, by) => self.give_sizes(*at, *by, cx),
            OnSizes::GiveUp => self.give_sizes_up(cx),
        }
    }

    /// Opens the row for what is chosen, or for a category, once it is known what it may be for.
    pub(super) fn open_sizes(&mut self, of: Of, window: &mut Window, cx: &mut Context<Self>) {
        let is_whole = matches!(&self.page, Page::Open(open) if open.is_whole);
        let Some(folder) = self.folder().cloned().filter(|_| is_whole) else {
            return;
        };
        self.leave_engine(cx);
        let models = self.rows.shaped();
        let (numbers, is_category): (HashSet<usize>, bool) = match of {
            Of::Chosen => (self.changeable().into_iter().collect(), false),
            Of::Category(id) => {
                let shelf = &self.filing.shelf;
                let Some(at) = shelf.index_of(id) else { return };
                let is_in = |number: &usize| shelf.of().get(*number) == Some(&Some(at));
                let numbers = models.iter().map(|(number, _)| *number);
                (numbers.filter(is_in).collect(), true)
            }
        };
        let mut asked = models.iter().filter(|(it, _)| numbers.contains(it));
        let has_one = asked.clone().next().is_some();
        if !has_one {
            return;
        }
        if asked.all(|(_, path)| is_script(path)) {
            let said = Toast::notice("A script says its own size");
            return toast(said.detail("In metres: change it in its text."), cx);
        }
        self.leave_sizes(cx);
        self.scaling.asks += 1;
        let ask = self.scaling.asks;
        let sized = models.into_iter().map(|(number, path)| {
            let size = self.said_size(&path);
            (number, path, size)
        });
        let sized: Vec<_> = sized.collect();
        cx.spawn_in(window, async move |library, cx| {
            let counted = cx.background_spawn(async move {
                let sizes = project::sizes(&folder).map_err(|error| of_file(&folder, &error))?;
                let models = sized.into_iter().filter_map(|(number, path, size)| {
                    // One that is gone, or that leads out of the folder, is not to correct.
                    let real = folder.locate(&path).ok()?;
                    let is_script = is_script(&path);
                    let by = sizes.of(&real).filter(|_| !is_script);
                    Some(Member {
                        number,
                        file: text(path.strip_prefix(folder.root()).unwrap_or(&path)),
                        path,
                        real,
                        is_script,
                        by,
                        size: size.flatten(),
                        is_awaited: size.is_none(),
                    })
                });
                let models: Vec<Member> = models.collect();
                let asked = Asked {
                    folder,
                    sizes,
                    numbers,
                    is_category,
                };
                let counted = count(&asked, &models);
                Ok::<_, String>((asked, models, counted))
            });
            let counted = counted.await;
            // The window may be closed.
            let _ = library.update_in(cx, |library, window, cx| {
                // Something else was done since.
                if library.scaling.asks != ask {
                    return;
                }
                let (asked, models, counted) = match counted {
                    Ok(counted) => counted,
                    Err(why) => return sizes_not_kept(&why, cx),
                };
                let Counted {
                    whom,
                    whose,
                    at,
                    proposed,
                } = counted;
                library.scaling.open = Some(Open {
                    choice: library.rows.choice(),
                    pose: library.view.read(cx).pose.clone(),
                    models: Arc::new(models),
                    asked: Arc::new(asked),
                    whose,
                });
                library.view.update(cx, |view, cx| {
                    view.open_sizes(whom, at, proposed, window, cx);
                });
                cx.notify();
            });
        })
        .detach();
    }

    /// Some sizes may have come since the row is open: they are counted again, away from the window. To
    /// call each time there is something new.
    pub(super) fn follow_sizes(&mut self, cx: &mut Context<Self>) {
        let Some(open) = &self.scaling.open else {
            return;
        };
        if self.scaling.is_counting {
            return;
        }
        let awaited = open.models.iter().enumerate();
        let awaited = awaited.filter(|(_, it)| it.is_awaited);
        let came = awaited.filter_map(|(at, it)| Some((at, self.said_size(&it.path)?)));
        let came: Vec<(usize, Option<Size>)> = came.collect();
        if came.is_empty() {
            return;
        }
        let (models, asked) = (open.models.clone(), open.asked.clone());
        let ask = self.scaling.asks;
        self.scaling.is_counting = true;
        cx.spawn(async move |library, cx| {
            let counted = cx.background_spawn(async move {
                let mut models = (*models).clone();
                for (at, size) in came {
                    models[at].size = size;
                    models[at].is_awaited = false;
                }
                let counted = count(&asked, &models);
                (models, counted)
            });
            let (models, counted) = counted.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                library.scaling.is_counting = false;
                let is_same = library.scaling.asks == ask;
                if let Some(open) = library.scaling.open.as_mut().filter(|_| is_same) {
                    open.models = Arc::new(models);
                    open.whose = counted.whose;
                    library
                        .view
                        .update(cx, |view, cx| view.whom_are(counted.whom, cx));
                }
                library.follow_sizes(cx);
            });
        })
        .detach();
    }

    /// Writes what the row asks for.
    fn give_sizes(&mut self, at: usize, by: By, cx: &mut Context<Self>) {
        let Some(mut open) = self.scaling.open.take() else {
            return;
        };
        self.scaling.asks += 1;
        if at >= open.whose.len() {
            return;
        }
        let whose = open.whose.swap_remove(at);
        let count = match &whose {
            Whose::Models(models) => {
                let is_given = |size: &Option<Size>| size.is_some() || matches!(by, By::Times(_));
                models.iter().filter(|(_, size)| is_given(size)).count()
            }
            Whose::Folder { path, place } => {
                let held = open.models.iter().filter(|it| it.real.starts_with(path));
                held.filter(|it| !it.is_script && !is_apart(it, place))
                    .count()
            }
        };
        let said = whose.said(by, count);
        self.write_sizes(move |_| whose.resize(by), said, cx);
    }

    /// All is as it was before the row: the size, the view and what was chosen.
    fn give_sizes_up(&mut self, cx: &mut Context<Self>) {
        let Some(open) = self.scaling.open.take() else {
            return self.leave_sizes(cx);
        };
        self.scaling.asks += 1;
        let is_other = self.tabs.is_library() && self.rows.choose_as(&open.choice);
        if is_other {
            self.show_chosen(cx);
            self.list.bring_chosen();
        }
        let is_coming = is_other && self.is_awaiting();
        self.view
            .update(cx, |view, cx| view.look_back(&open.pose, is_coming, cx));
        cx.notify();
    }

    /// Something else is done while the row is open: nothing is kept of what was tried.
    pub(super) fn leave_sizes(&mut self, cx: &mut Context<Self>) {
        self.scaling.asks += 1;
        self.scaling.open = None;
        self.view.update(cx, |view, cx| view.shut_sizes(cx));
    }

    /// What a model of the list offers, or those that are chosen with it.
    pub(super) fn open_model_menu(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let library = cx.weak_entity();
        let pick = |act: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let library = library.clone();
            move |window: &mut Window, cx: &mut App| {
                // The window may be closed.
                let _ = library.update(cx, |library, cx| act(library, window, cx));
            }
        };
        // What opens a field or a list: once the menu has given the keyboard back.
        let pick_later = |act: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let library = library.clone();
            move |window: &mut Window, cx: &mut App| {
                let library = library.clone();
                window.defer(cx, move |window, cx| {
                    // The window may be closed.
                    let _ = library.update(cx, |library, cx| act(library, window, cx));
                });
            }
        };
        // What the keys and a double click do is found here too.
        let open = pick(|library, window, cx| library.open_chosen(window, cx));
        let compare = pick(|library, _, cx| library.compare_by_key(cx));
        let star = pick(|library, _, cx| {
            library.turn_star(cx);
        });
        let file = pick_later(|library, window, cx| library.filing.opener.open(window, cx));
        let export = pick_later(|library, window, cx| library.show_exports(window, cx));
        let all = pick(|library, _, cx| library.choose_all(cx));
        let is_two = self.two_chosen().is_some();
        let models = self.changeable();
        let is_there = !models.is_empty();
        let one = self.wanted().filter(|_| models.len() == 1);
        let can_export = one.is_some_and(|row| self.can_export(&row.place.path));
        let menu = cx.new(|cx| {
            let menu = Menu::new("model-more", "Model", cx).context();
            let menu = menu.entry(
                "model-open",
                "Open in a tab",
                Some(Icon::Lucide("box")),
                open,
            );
            let mut menu = menu.detail("Enter");
            if is_two {
                let words = "Compare the two";
                let glyph = Some(Icon::Lucide("columns-2"));
                menu = menu
                    .entry("model-compare", words, glyph, compare)
                    .detail("X");
            }
            if is_there {
                let glyph = Some(Icon::Lucide("star"));
                menu = menu.entry("model-favourite", "Favourite", glyph, star);
                menu = menu.detail("F");
                menu = menu.entry("model-category", "Category…", Some(Icon::Folder), file);
                menu = menu.detail("C");
            }
            if can_export {
                let glyph = Some(Icon::Lucide("upload"));
                menu = menu.entry("model-export", "Export…", glyph, export);
            }
            let menu = menu.entry(
                "model-all",
                "Choose all",
                Some(Icon::Lucide("list-checks")),
                all,
            );
            let menu = menu.detail("Ctrl A");
            size_entry(menu, "model-size", Of::Chosen, library)
        });
        menu.update(cx, |menu, cx| menu.open_at(Some(at), window, cx));
        self.varying.menu = Some(menu);
        cx.notify();
    }

    /// Looks for the models that the project corrects, away from the window. To call when the models or
    /// `kassets.toml` are others.
    pub(super) fn corrected_again(&mut self, cx: &mut Context<Self>) {
        let is_whole = matches!(&self.page, Page::Open(open) if open.is_whole);
        let Some(folder) = self.folder().cloned().filter(|_| is_whole) else {
            return;
        };
        if mem::replace(&mut self.scaling.is_listing, true) {
            self.scaling.is_due = true;
            return;
        }
        let (models, round) = (self.rows.shaped(), self.varying.round());
        cx.spawn(async move |library, cx| {
            let found = cx.background_spawn(async move { corrected(&folder, models) });
            let (names, of) = found.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() != round {
                    return;
                }
                library.scaling.is_listing = false;
                if mem::take(&mut library.scaling.is_due) {
                    return library.corrected_again(cx);
                }
                let is_same = library.scaling.groups == names;
                if is_same && library.rows.is_corrected_by(&of) {
                    return;
                }
                library.scaling.groups = names;
                library.relist(cx, |rows| rows.set_corrected(of));
                if library.column_entry() == Entry::Corrected && !library.rows.has_corrected() {
                    library.look_in(Entry::All, cx);
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A model by its place, the longest side that its file says and what corrects it.
    type Told<'a> = (&'a str, Option<f64>, Option<(&'a str, f64)>);

    /// Models of an invented folder.
    fn models(all: &[Told]) -> Vec<Member> {
        let all = all.iter().enumerate();
        let models = all.map(|(number, (file, high, by))| {
            let path = Path::new("/shop").join(file);
            Member {
                number,
                file: (*file).to_owned().into(),
                real: path.clone(),
                is_script: is_script(&path),
                path,
                by: by.map(|(place, factor)| Correction {
                    factor,
                    place: place.to_owned(),
                }),
                size: high.map(|height| Size {
                    width: height / 2.0,
                    depth: height / 4.0,
                    height,
                }),
                is_awaited: high.is_none(),
            }
        });
        models.collect()
    }

    #[test]
    fn those_with_their_own_line_and_the_scripts_are_not_counted() {
        let all = models(&[
            ("kit/box.glb", Some(0.8), Some(("./", 2.0))),
            ("kit/chair.glb", Some(0.9), Some(("kit/chair.glb", 1.1))),
            ("kit/beds/bed.glb", Some(2.0), Some(("kit/beds/", 3.0))),
            ("kit/made.kasset", Some(1.0), None),
            ("kit/stool.glb", None, None),
        ]);
        let all: Vec<&Member> = all.iter().collect();
        let folder = whom("kit/".to_owned(), Some("kit/"), &all, Some(1.0));
        let files: HashSet<SharedString> = ["kit/box.glb".into(), "kit/stool.glb".into()].into();
        assert_eq!(*folder.files, files);
        assert_eq!((folder.apart, folder.scripts, folder.unknown), (2, 1, 1));
        assert_eq!(folder.said.unwrap()[3], [0.8, 0.8]);
        // Chosen themselves, they are given the size.
        let chosen = whom("5 models".to_owned(), None, &all, None);
        assert_eq!((chosen.files.len(), chosen.apart), (4, 0));
        assert_eq!(chosen.said.unwrap()[2], [0.8, 2.0]);
    }

    #[test]
    fn the_folders_around_models_hold_them_all() {
        let all = models(&[
            ("kit/seats/chair.glb", None, None),
            ("kit/seats/low/stool.glb", None, None),
            ("kitchen/table.glb", None, None),
        ]);
        let found = |numbers: &[usize]| {
            let models: Vec<&Member> = numbers.iter().map(|at| &all[*at]).collect();
            let folders = around(Path::new("/shop"), &models);
            let folders = folders.iter().map(|at| at.display().to_string());
            folders.collect::<Vec<_>>()
        };
        assert_eq!(found(&[0, 1]), ["/shop/kit/seats", "/shop/kit", "/shop"]);
        assert_eq!(found(&[1, 2]), ["/shop"]);
        assert!(found(&[]).is_empty());
    }

    #[test]
    fn a_model_that_two_links_lead_to_has_one_line() {
        let size = |height| {
            Some(Size {
                width: 0.5,
                depth: 0.5,
                height,
            })
        };
        let chair = PathBuf::from("/shop/chair.glb");
        let models = Whose::Models(vec![
            (chair.clone(), size(0.45)),
            (chair, size(0.45)),
            ("/shop/stool.glb".into(), None),
        ]);
        let factors = |by| {
            let lines = models.resize(by).unwrap().into_iter();
            lines.map(|it| it.factor.unwrap()).collect::<Vec<_>>()
        };
        assert_eq!(factors(By::Side(2, 0.9)), [2.0]);
        assert_eq!(factors(By::Times(100.0)), [100.0, 100.0]);
        assert!(models.resize(By::Side(2, 1e13)).is_err());
    }
}
