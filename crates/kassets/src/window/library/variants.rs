//! The variants of the models: read with their model and again when something else writes them, kept
//! when the user asks for it and only then, and worn from the list over the view.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::mem;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use gpui_design_system::color::mix;
use gpui_design_system::motion::{HOVER, PANEL};
use gpui_design_system::popover::Toggle;
use gpui_design_system::{
    Align, CutText, Icon, ListAnchor, Menu, PointedList, PointedRow, Pointing, Toast, Type,
    changed, enter, fade, icon, look, palette, pressable, toast,
};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Div, ElementId, Entity, InteractiveElement, IntoElement,
    ParentElement, RenderImage, Role, SharedString, StatefulInteractiveElement, Styled, Task,
    TestSupportExt, Window, div, px,
};
use kassets_core::Folder;
use kassets_core::changes::{Changes, Looks};
use kassets_core::scripts::is_script;
use kassets_core::solids::grouped;
use kassets_core::trials::TrialError;
use kassets_core::variants::{Summary, Variant, VariantError, Variants};
use kassets_render::Filter;

use super::acting::{Acted, Naming, On};
use super::closing::{Closed, ClosedTogether};
use super::exports::Gone;
use super::filing::DONE;
use super::giving::Gave;
use super::limiting::Limited;
use super::looks::Looked;
use super::pixels::PixelsKept;
use super::references::Referred;
use super::setting::Artist;
use super::shots::Shots;
use super::sizing::SizeKept;
use super::starting::Started;
use super::unsaved::SavedTexts;
use super::views::Viewed;
use super::waiting::GivenUp;
use super::written::{Disk, Orphan, Place, Read};
use super::{Library, kept};
use crate::output::{message_line, shown};
use crate::window::parts::still_tried;
use crate::window::rows::{self, Row};
use crate::window::said::sentence;
use crate::window::trials::{Left, Step};
use crate::window::variants::{NOT_KEPT, Named, Of, as_was};
use crate::window::view::{Keep, ModelView};

/// The toast of what could not be kept.
const REFUSED: &str = "variant-not-kept";

/// What the exports that can be taken back hold in memory, together.
const MOST_HELD: usize = 256 << 20;

/// The longest name over the view is cut there.
pub(super) const LONGEST: f32 = 180.0;

/// By how much a portrait is divided: it is seen 48 pixels wide, on a screen that may be dense.
const SMALLER: u32 = 4;

/// The variants of each model, by its real path.
pub type Index = HashMap<PathBuf, Vec<Named>>;

/// What the window knows of the variants of a folder.
#[derive(Default)]
pub struct Varying {
    round: u64,
    /// None until they are listed.
    index: Option<Arc<Index>>,
    /// Goes up with what is written here: a listing that began before does not know of it.
    pub(super) writes: u64,
    is_listing: bool,
    /// They have to be listed once more.
    is_due: bool,
    /// The files that were said not to be read.
    told: HashSet<PathBuf>,
    /// Those that cannot be read now, by their names: they are not gone.
    unread: HashSet<String>,
    /// The variants that something else took away, until it is said, once for all of them.
    gone_away: Vec<Away>,
    /// The trials that wait for their model, which was said.
    waiting: HashSet<(PathBuf, String)>,
    /// Something is being kept, or taken back: one at a time.
    pub(super) is_busy: bool,
    /// What `Undo` takes back, the last one at the end.
    pub(super) steps: Vec<Done>,
    /// Goes up each time something is tried: whether that came after the last step.
    pub(super) tries: u64,
    /// The one that is being deleted here: nothing else took it away.
    pub(super) leaving: Option<Of>,
    /// Those that are gone fade in the library before they leave it.
    fading: Option<Task<()>>,
    /// The name that is being typed.
    pub(super) naming: Option<Naming>,
    /// What the row of the library that was used last offers.
    pub(super) menu: Option<Entity<Menu>>,
    /// The same for each row of the list over the view.
    menus: HashMap<Of, Entity<Menu>>,
    /// The row of that list that is pointed at.
    pub(super) pointed: Option<Of>,
    /// What opens and closes that list, and whether it is open.
    pub(super) toggle: Rc<RefCell<Option<(bool, Toggle)>>>,
    /// The model whose list is to be opened, once it is shown.
    pub(super) opens: Option<PathBuf>,
    /// What the library was on last.
    pub(super) on: Option<rows::Place>,
    /// What was chosen in the library, until its model is read.
    pub(super) to_wear: Option<Of>,
    pub(super) shots: Shots,
    /// How textures look on all these pictures: what the project says.
    pub(super) textures: Filter,
    drawn: HashMap<Of, Drawn>,
    /// Goes up with each round of pictures: the one before stops.
    drawing: u64,
    /// Those that nobody shows any more.
    gone: Vec<Arc<RenderImage>>,
}

pub(super) enum Done {
    /// A change of the categories, which knows what it was, and what was tried before it.
    Filed(u64),
    Kept(Box<(PathBuf, Step)>),
    /// Scripts that were saved together.
    Saved(SavedTexts),
    /// One export, or several that were asked for together.
    Exported(Box<Gone>),
    /// A variant was renamed, copied or deleted.
    Acted(Box<Acted>),
    /// A part, or a model, was given to another one.
    Gave(Box<Gave>),
    /// A look was kept, renamed or deleted.
    Looked(Box<Looked>),
    Started(Box<Started>),
    /// A view was kept, renamed or deleted.
    Viewed(Box<Viewed>),
    /// Limits of the project were written.
    Limited(Box<Limited>),
    /// A reference was kept, saved, renamed or deleted, or a picture was left.
    Referred(Box<Referred>),
    /// The project says how its textures look.
    Pixels(Box<PixelsKept>),
    /// The project gives another size to a model, or to several at once.
    Sized(Box<SizeKept>),
    /// The text of a script that is gone.
    GivenUp(Box<GivenUp>),
    /// A tab was closed, with what was not kept.
    Closed(Box<Closed>),
    /// Several tabs were closed at once, or all that is tried was thrown away.
    Together(Box<ClosedTogether>),
}

/// A variant that something else took away.
struct Away {
    file: String,
    name: String,
    /// None when nothing was tried on it. Else whether that is tried on the model now: it waits when
    /// something else is.
    is_brought: Option<bool>,
}

/// The small picture of a variant.
struct Drawn {
    /// Of the model it is of, as it was read. Of the text of a script, which gives several.
    model: u64,
    changes: Changes,
    textures: Filter,
    picture: Arc<RenderImage>,
}

/// The variants of a folder, as they are on the disk.
#[derive(Default)]
pub struct Listing {
    pub(super) index: Index,
    /// Those whose model is not there any more, and should be in the opened folder.
    pub(super) gone: Vec<Summary>,
    /// Those that are not understood, and why.
    unread: Vec<(PathBuf, String)>,
}

impl Listing {
    /// None when the disk refuses, which is said.
    pub fn read(folder: &Folder) -> Option<Self> {
        let read = Variants::of(folder).and_then(|variants| variants.list());
        let listed = match read {
            Ok(listed) => listed,
            // Nothing can be kept there: it is said to who tries.
            Err(VariantError::NotUtf8) => return Some(Self::default()),
            Err(error) => {
                let what = format!("the variants are not listed: {error}");
                message_line("warning", None, None, &what);
                return None;
            }
        };
        let mut index = Index::new();
        let mut gone = Vec::new();
        for of_model in listed.variants.chunk_by(|a, b| a.model == b.model) {
            let model = &of_model[0].model;
            let is_away = || {
                let about = fs::symlink_metadata(model);
                about.is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
            };
            if !of_model[0].is_there && model.starts_with(folder.root()) && is_away() {
                gone.extend_from_slice(of_model);
            }
            let real = fs::canonicalize(model).unwrap_or_else(|_| model.clone());
            let named = of_model.iter().map(|variant| Named {
                file: variant.file.clone().into(),
                name: variant.name.clone().into(),
            });
            index.entry(real).or_default().extend(named);
        }
        let unread = listed.unread.into_iter();
        Some(Self {
            index,
            gone,
            unread: unread.map(|(path, why)| (path, why.to_string())).collect(),
        })
    }
}

/// A variant that was read, and its trial.
type Tried = (Arc<Variant>, Option<Result<Read, TrialError>>);

/// What the disk has of a model.
pub struct Came {
    /// Its own trial, when it was asked for.
    opened: Option<Result<Read, TrialError>>,
    /// All of its variants. None when the disk does not say them.
    variants: Option<Vec<Tried>>,
    /// What was tried on those that are not there any more, when it was not known here.
    orphans: Vec<Orphan>,
    unread: Vec<(PathBuf, String)>,
}

impl Came {
    /// `known` are the variants whose trial is here already: when it is given, only what is new is
    /// asked for.
    pub fn read(
        disk: Option<&Disk>,
        folder: &Folder,
        model: &Path,
        index: Option<&Index>,
        known: Option<&HashSet<String>>,
    ) -> Self {
        let place = |variant: Option<Arc<Variant>>| Place {
            folder: folder.clone(),
            model: model.to_owned(),
            variant,
        };
        let mut came = Self {
            opened: None,
            variants: None,
            orphans: Vec::new(),
            unread: Vec::new(),
        };
        if let Some(disk) = disk.filter(|_| known.is_none()) {
            let mut opened = disk.read(&place(None));
            if let Ok(opened) = &mut opened {
                came.orphans = disk.bring_orphans(&place(None), opened);
            }
            came.opened = Some(opened);
        }
        let listing = match index {
            Some(_) => None,
            None => match Listing::read(folder) {
                Some(listing) => Some(listing.index),
                None => return came,
            },
        };
        let Some(index) = index.or(listing.as_ref()) else {
            return came;
        };
        let real = fs::canonicalize(model).unwrap_or_else(|_| model.to_owned());
        let files = index.get(&real).map(Vec::as_slice).unwrap_or_default();
        if files.is_empty() {
            came.variants = Some(Vec::new());
            return came;
        }
        let Ok(variants) = Variants::of(folder) else {
            return came;
        };
        let mut all = Vec::new();
        for Named { file, .. } in files {
            match variants.open(file) {
                Ok(variant) => {
                    let variant = Arc::new(variant);
                    let is_new = known.is_none_or(|known| !known.contains(&**file));
                    let disk = disk.filter(|_| is_new);
                    let trial = disk.map(|disk| disk.read(&place(Some(variant.clone()))));
                    all.push((variant, trial));
                }
                // It was taken away since.
                Err(VariantError::NotThere) => {}
                Err(why) => {
                    let path = variants.root().join(kassets_core::variants::VARIANTS);
                    let path = path.join(format!("{file}.toml"));
                    came.unread.push((path, why.to_string()));
                }
            }
        }
        came.variants = Some(all);
        came
    }
}

/// What is to be kept.
#[derive(Clone)]
pub(super) struct Writing {
    pub folder: Folder,
    pub model: PathBuf,
    /// What it was tried on.
    pub from: Of,
    pub changes: Changes,
    pub on: Option<Arc<Variant>>,
    /// The variant it takes the place of. None for a new one.
    pub over: Option<Arc<Variant>>,
    pub name: SharedString,
    /// The name was asked for.
    pub is_named: bool,
    pub then_export: bool,
}

impl Writing {
    /// For the background.
    pub fn write(&self) -> Result<Variant, VariantError> {
        let variants = Variants::of(&self.folder)?;
        match (&self.over, &self.on) {
            (Some(over), _) => variants.keep_over(over, &self.changes),
            (None, Some(on)) => variants.keep_as_new(on, &self.name, &self.changes),
            (None, None) => variants.keep(&self.model, &self.name, &self.changes),
        }
    }
}

impl Varying {
    /// Another folder is opened.
    pub fn leave(&mut self) {
        let drawn = mem::take(&mut self.drawn).into_values();
        let mut gone = mem::take(&mut self.gone);
        gone.extend(drawn.map(|drawn| drawn.picture));
        gone.extend(self.shots.leave());
        *self = Self {
            round: self.round + 1,
            gone,
            ..Self::default()
        };
    }

    pub fn index(&self) -> Option<Arc<Index>> {
        self.index.clone()
    }

    /// The picture of a model or of one of its variants, if it is drawn with these changes.
    pub fn picture(&self, of: &Of, changes: &Changes) -> Option<Arc<RenderImage>> {
        let drawn = self.drawn.get(of).filter(|it| it.changes == *changes);
        drawn.map(|it| it.picture.clone())
    }

    /// Whether the pictures are to be made that way, and were not.
    pub fn draw_textures(&mut self, textures: Filter) -> bool {
        let is_other = mem::replace(&mut self.textures, textures) != textures;
        if is_other {
            self.shots.draw_all_again();
        }
        is_other
    }

    pub fn round(&self) -> u64 {
        self.round
    }

    /// The name of a variant of a model, by its file.
    pub fn named(&self, model: &Path, file: Option<&SharedString>) -> Option<SharedString> {
        let mut all = self.index.as_ref()?.get(model)?.iter();
        all.find(|it| Some(&it.file) == file)
            .map(|it| it.name.clone())
    }

    /// A variant is there, under this name.
    pub fn now_has(&mut self, variant: &Variant) {
        let Some(index) = &mut self.index else { return };
        let all = Arc::make_mut(index)
            .entry(variant.model.clone())
            .or_default();
        let named = Named {
            file: variant.file.clone().into(),
            name: variant.name.clone().into(),
        };
        match all.iter_mut().find(|it| it.file == named.file) {
            Some(before) => *before = named,
            None => all.push(named),
        }
    }

    pub fn has_no_more(&mut self, variant: &Variant) {
        if let Some(index) = &mut self.index
            && let Some(all) = Arc::make_mut(index).get_mut(&variant.model)
        {
            all.retain(|it| it.file != variant.file.as_str());
        }
    }

    /// Whether a variant was renamed, copied, deleted or given, something was done to a view, a look, a
    /// reference, to how textures look, to the size of a model, to the limits or to the categories, scripts
    /// were exported, started or given up, or tabs were closed with what was not kept, and nothing was tried
    /// since. A save is no step between two gestures: the history is taken back first, as in any editor.
    pub fn is_last(&self) -> bool {
        let after = match self.steps.last() {
            Some(Done::Acted(last)) => last.after,
            Some(Done::Gave(last)) => last.after,
            Some(Done::Looked(last)) => last.after,
            Some(Done::Viewed(last)) => last.after,
            Some(Done::Limited(last)) => last.after,
            Some(Done::Referred(last)) => last.after,
            Some(Done::Pixels(last)) => last.after,
            Some(Done::Sized(last)) => last.after,
            Some(Done::Closed(last)) => last.after,
            Some(Done::Together(last)) => last.after,
            Some(Done::Filed(after)) => *after,
            Some(Done::Exported(last)) => last.after,
            Some(Done::Started(last)) => last.after,
            Some(Done::GivenUp(last)) => last.after,
            _ => return false,
        };
        after == self.tries
    }

    /// A picture that nobody shows any more.
    pub fn gone(&mut self, picture: Option<Arc<RenderImage>>) {
        self.gone.extend(picture);
    }

    /// The categories were changed.
    pub fn filed(&mut self) {
        self.steps.push(Done::Filed(self.tries));
    }

    /// A change of the categories could not be taken back: it is there again, at the time it had.
    pub fn not_unfiled(&mut self, after: u64) {
        self.steps.push(Done::Filed(after));
    }

    /// What was asked of the categories changed nothing.
    pub fn not_filed(&mut self) {
        let at = self
            .steps
            .iter()
            .rposition(|it| matches!(it, Done::Filed(_)));
        if let Some(at) = at {
            self.steps.remove(at);
        }
    }

    /// Some files were exported. They are held to be taken back, which may be a lot: the oldest are
    /// let go, and never the last.
    pub fn exported(&mut self, last: Gone) {
        let mut held = last.undo.size();
        let mut kept = Vec::new();
        for step in mem::take(&mut self.steps).into_iter().rev() {
            if let Done::Exported(gone) = &step {
                held += gone.undo.size();
                if held > MOST_HELD {
                    continue;
                }
            }
            kept.push(step);
        }
        kept.reverse();
        kept.push(Done::Exported(Box::new(last)));
        self.steps = kept;
    }

    /// The disk may let it be taken back later.
    pub fn not_taken_back(&mut self, last: Box<Gone>) {
        self.steps.push(Done::Exported(last));
    }

    /// A script was started.
    pub fn started(&mut self, last: Box<Started>) {
        self.steps.push(Done::Started(last));
    }

    /// Whether a trial waits on a model for a variant that is not there any more. It was said.
    pub fn waits(&mut self, model: &Path, file: &str, is_waiting: bool) {
        let key = (model.to_owned(), file.to_owned());
        match is_waiting {
            true => self.waiting.insert(key),
            false => self.waiting.remove(&key),
        };
    }

    /// Whether something may be written or taken back now. It is then said to be.
    pub fn begin(&mut self) -> bool {
        !mem::replace(&mut self.is_busy, true)
    }

    pub fn end(&mut self) {
        self.is_busy = false;
    }
}

impl Library {
    /// The variants of the folder that was opened.
    pub(super) fn variants_listed(&mut self, listing: Listing, cx: &mut Context<Self>) {
        let is_first = self.varying.index.is_none();
        self.takes_listing(listing, cx);
        match is_first {
            true => self.variants_left(None, cx),
            false => self.list_variants(cx),
        }
    }

    pub(super) fn takes_listing(&mut self, listing: Listing, cx: &mut Context<Self>) {
        self.varying.index = Some(Arc::new(listing.index));
        self.varying.shots.look_again();
        self.varying.unread = names_of(&listing.unread).collect();
        self.say_unread(listing.unread, cx);
        self.models_gone(listing.gone, cx);
    }

    /// The library has the variants that are known now. Those that go fade first.
    pub(super) fn list_variants(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.varying.index() else {
            return;
        };
        let now = cx.background_executor().now();
        if !self.rows.fade_variants(&index, now) {
            return self.variants_left(Some(now), cx);
        }
        let wait = cx.background_executor().timer(PANEL);
        self.varying.fading = Some(cx.spawn(async move |library, cx| {
            wait.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                let now = cx.background_executor().now();
                library.variants_left(Some(now), cx);
            });
        }));
        cx.notify();
    }

    pub(super) fn variants_left(
        &mut self,
        now: Option<std::time::Instant>,
        cx: &mut Context<Self>,
    ) {
        self.varying.fading = None;
        let Some(index) = self.varying.index() else {
            return;
        };
        self.rows.set_variants((*index).clone(), now);
        self.view
            .update(cx, |view, cx| view.knows_variants((*index).clone(), cx));
        self.varying.on = self.rows.chosen().cloned();
        let is_gone = self.varying.naming.as_ref().is_some_and(|naming| {
            let (on, varying) = (&naming.on, &self.varying);
            varying.named(&on.model, on.of.variant.as_ref()).is_none()
        });
        if is_gone {
            // Nobody else says that its field went with it.
            self.varying.naming = None;
        }
        self.leave_no_variant(cx);
        self.say_count(cx);
        cx.notify();
    }

    fn say_unread(&mut self, unread: Vec<(PathBuf, String)>, cx: &mut Context<Self>) {
        let unread = unread.into_iter();
        let new = unread.filter(|(path, _)| self.varying.told.insert(path.clone()));
        let new: Vec<(PathBuf, String)> = new.collect();
        for (path, why) in &new {
            message_line("warning", Some(&path.to_string_lossy()), None, why);
        }
        if let Some((path, why)) = new.first() {
            let title = match new.len() {
                1 => "1 variant cannot be read".to_owned(),
                many => format!("{} variants cannot be read", grouped(many as u64)),
            };
            let file = path.file_name().unwrap_or_default().to_string_lossy();
            let detail = format!("{}: {}", shown(&file), sentence(why));
            toast(Toast::failure(title).detail(detail), cx);
        }
    }

    /// Something wrote among the variants, maybe this window: they are read again. What did not
    /// change stays as it is.
    pub(super) fn variants_again(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        if mem::replace(&mut self.varying.is_listing, true) {
            self.varying.is_due = true;
            return;
        }
        let trials = &self.view.read(cx).trials;
        let models = self.kept.known().map(|(file, model)| {
            let known = trials.variants.list(file).iter();
            let known: HashSet<String> = known.map(|variant| variant.file.clone()).collect();
            (file.clone(), model.to_owned(), known)
        });
        let models: Vec<_> = models.collect();
        let (round, writes, disk) = (self.varying.round, self.varying.writes, self.back.disk());
        cx.spawn(async move |library, cx| {
            let read = cx.background_spawn(async move {
                let listing = Listing::read(&folder)?;
                let models = models.into_iter().filter_map(|(file, model, known)| {
                    let index = Some(&listing.index);
                    let came = Came::read(disk.as_deref(), &folder, &model, index, Some(&known));
                    // Most models have none, before and after.
                    let has_none = came.variants.as_ref().is_some_and(Vec::is_empty);
                    (!has_none || !known.is_empty()).then_some((file, model, came))
                });
                let models: Vec<_> = models.collect();
                Some((listing, models))
            });
            let read = read.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round != round {
                    return;
                }
                library.varying.is_listing = false;
                let is_due = mem::take(&mut library.varying.is_due);
                if is_due || library.varying.writes != writes {
                    return library.variants_again(cx);
                }
                if let Some((listing, models)) = read {
                    library.variants_listed(listing, cx);
                    for (file, model, came) in models {
                        library.came(&file, &model, came, cx);
                    }
                    library.say_gone(cx);
                    library.look_at_guest(cx);
                }
            });
        })
        .detach();
    }

    /// What was read of a model takes its place, but for what goes on here.
    pub(super) fn came(
        &mut self,
        file: &SharedString,
        model: &Path,
        came: Came,
        cx: &mut Context<Self>,
    ) {
        let mut stays = self.varying.unread.clone();
        stays.extend(names_of(&came.unread));
        // The one that is deleted here is for who deletes it.
        let leaving = self.varying.leaving.as_ref();
        let leaving = leaving.filter(|of| of.file == *file);
        let leaving = leaving.and_then(|of| of.variant.as_ref());
        stays.extend(leaving.map(ToString::to_string));
        self.say_unread(came.unread, cx);
        for orphan in came.orphans {
            self.is_orphan(model, orphan.file.clone(), &orphan.file, orphan.is_brought);
        }
        if let Some(variants) = came.variants {
            let trials = &self.view.read(cx).trials;
            let worn = trials.variants.worn(file);
            let was_worn = trials.variants.get(&worn).cloned();
            let before = trials.variants.list(file).iter();
            let before: Vec<String> = before.map(|variant| variant.file.clone()).collect();
            let all = variants
                .iter()
                .map(|(variant, _)| variant.clone())
                .collect();
            let (now, left) = self.view.update(cx, |view, cx| {
                let left = view
                    .trials
                    .read_again(file, all, |name| stays.contains(name));
                cx.notify();
                (view.trials.variants.worn(file), left)
            });
            for (variant, trial) in variants {
                let of = Of::on(file, &variant);
                let place = Place {
                    variant: Some(variant.clone()),
                    ..match self.place_of(model, &of, cx) {
                        Some(place) => place,
                        None => return,
                    }
                };
                self.say_wrong(&kept::called(&place), &place, &variant.wrong, cx);
                if let Some(trial) = trial {
                    self.trial_read(&of, &place, trial, cx);
                }
            }
            // The dot of one that is gone goes with it, unless something is still tried on it here.
            let trials = &self.view.read(cx).trials;
            let gone = before.into_iter().filter(|before| {
                let mut all = trials.variants.list(file).iter();
                !all.any(|variant| variant.file == *before)
            });
            for gone in gone.collect::<Vec<_>>() {
                self.kept.mark(model, Some(&gone), false);
            }
            let is_ours = self.varying.leaving.as_ref() == Some(&worn);
            let was_tried =
                |variant: &Variant| left.iter().any(|it| it.variant.file == variant.file);
            if let Some(was_worn) = was_worn.filter(|it| now != worn && !is_ours && !was_tried(it))
            {
                self.varying.gone_away.push(Away {
                    file: was_worn.file.clone(),
                    name: was_worn.name.clone(),
                    is_brought: None,
                });
            }
            self.were_left(model, left, cx);
            // A variant that is gone leaves the model as it is written.
            if let Some(variant) = self.back.worn.remove(&PathBuf::from(file.to_string())) {
                let of = Of {
                    file: file.clone(),
                    variant: Some(variant.into()),
                };
                self.view.update(cx, |view, cx| {
                    view.trials.wear(&of);
                    cx.notify();
                });
            }
            if let Some(of) = self.varying.to_wear.take_if(|of| of.file == *file) {
                self.view.update(cx, |view, cx| {
                    view.trials.wear(&of);
                    cx.notify();
                });
            }
            self.draw_again(file, cx);
            cx.notify();
        }
        if let Some(opened) = came.opened {
            let of = Of::opened(file);
            if let Some(place) = self.place_of(model, &of, cx) {
                self.trial_read(&of, &place, opened, cx);
            }
        }
    }

    /// What was tried on variants that are gone is written where it is now: on the model, or in its own
    /// file, where it waits.
    pub(super) fn were_left(&mut self, model: &Path, all: Vec<Left>, cx: &mut Context<Self>) {
        let (Some(disk), Some(folder)) = (self.back.disk(), self.folder().cloned()) else {
            return;
        };
        for Left {
            variant,
            changes,
            moved,
            is_brought,
        } in all
        {
            let place = |variant: Option<Arc<Variant>>| Place {
                folder: folder.clone(),
                model: model.to_owned(),
                variant,
            };
            if is_brought {
                // Before its own file goes: the trials are written in this order.
                disk.give(place(None), changes);
                self.kept.mark(model, None, true);
                disk.give(place(Some(variant.clone())), variant.changes.clone());
            } else {
                disk.give_on(place(Some(variant.clone())), changes, moved);
            }
            self.is_orphan(model, variant.file.clone(), &variant.name, is_brought);
            self.write_trials_soon(cx);
        }
    }

    /// Something is tried on a variant that is not there any more. The one that waits is said once.
    fn is_orphan(&mut self, model: &Path, file: String, name: &str, is_brought: bool) {
        self.kept.mark(model, Some(&file), !is_brought);
        let waiting = &mut self.varying.waiting;
        let key = (model.to_owned(), file.clone());
        let is_new = match is_brought {
            true => {
                waiting.remove(&key);
                true
            }
            false => waiting.insert(key),
        };
        if is_new {
            let all = &mut self.varying.gone_away;
            // It was found on the disk and here.
            all.retain(|it| it.file != file);
            all.push(Away {
                file,
                name: name.to_owned(),
                is_brought: Some(is_brought),
            });
        }
    }

    /// Says which variants something else took away, once for all of them.
    pub(super) fn say_gone(&mut self, cx: &mut Context<Self>) {
        let all = mem::take(&mut self.varying.gone_away);
        let title = match &all[..] {
            [] => return,
            [one] => format!("{} is not there any more", shown(&one.name)),
            many => format!(
                "{} variants are not there any more",
                grouped(many.len() as u64)
            ),
        };
        let is_any = |what| all.iter().any(|it| it.is_brought == Some(what));
        let them = if all.len() == 1 { "it" } else { "them" };
        let tried = format!("What was tried on {them}");
        let detail = match (is_any(true), is_any(false)) {
            (true, false) => format!("{tried} is on the model now, not kept."),
            (false, true) => format!("{tried} waits: something else is tried on the model."),
            // One for each model.
            (true, true) => {
                format!("{tried} is not lost: some is on the model now, the rest waits.")
            }
            (false, false) => format!("Something else took {them} away."),
        };
        toast(Toast::notice(title).detail(detail), cx);
    }

    /// Writes what is seen of the model in the project: the one place where that is done.
    pub(super) fn keep(&mut self, asked: &Keep, cx: &mut Context<Self>) {
        if self.varying.is_busy {
            return;
        }
        self.view.update(cx, |view, _| view.trials.finish());
        self.keep_trials(cx);
        let trials = &self.view.read(cx).trials;
        let Some(from) = trials.worn() else { return };
        let model = self.kept.known().find(|(file, _)| **file == from.file);
        let (Some(model), Some(folder)) = (model.map(|it| it.1.to_owned()), self.folder()) else {
            return;
        };
        let folder = folder.clone();
        let changes = trials.of(&from).cloned().unwrap_or_default();
        let on = trials.variants.get(&from).cloned();
        let over = match &asked.name {
            Some(name) => trials.variants.named(&from.file, name).cloned(),
            None => on.clone(),
        };
        let called = over.as_ref().map(|it| it.name.clone().into());
        let Some(name) = called.or_else(|| asked.name.clone()) else {
            return;
        };
        let has_moved = |over: &Arc<Variant>| trials.has_moved(&Of::on(&from.file, over));
        if over.as_ref().is_some_and(has_moved) {
            // It changed on the disk while the name was typed.
            return say_not_kept(&name, &VariantError::Changed, cx);
        }
        let writing = Writing {
            folder,
            model,
            from,
            changes,
            on,
            over,
            name,
            is_named: asked.name.is_some(),
            then_export: asked.then_export,
        };
        self.write(writing, cx);
    }

    fn write(&mut self, writing: Writing, cx: &mut Context<Self>) {
        self.varying.is_busy = true;
        let round = self.varying.round;
        cx.spawn(async move |library, cx| {
            let given = writing.clone();
            let written = cx.background_spawn(async move { given.write() });
            let written = written.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                let is_here = library.varying.round == round;
                if is_here {
                    library.varying.is_busy = false;
                }
                match written {
                    Ok(kept) if is_here => library.written(writing, Arc::new(kept), cx),
                    Ok(_) => {}
                    Err(why) => {
                        if is_here && writing.is_named {
                            // It is not to be typed again.
                            let name = writing.name.clone();
                            library.view.update(cx, |view, _| view.propose(name));
                        }
                        say_not_kept(&writing.name, &why, cx);
                        if is_here && matches!(why, VariantError::Changed | VariantError::NotThere)
                        {
                            // Nobody told it: it is seen as it is, and asked.
                            library.variants_again(cx);
                        }
                    }
                }
            });
        })
        .detach();
    }

    /// It is there now: what was tried is what the variant says.
    pub(super) fn is_kept(
        &mut self,
        writing: &Writing,
        kept: Arc<Variant>,
        cx: &mut Context<Self>,
    ) -> Step {
        self.varying.writes += 1;
        self.varying.now_has(&kept);
        let (from, over) = (&writing.from, writing.over.clone());
        self.view.update(cx, |view, cx| {
            cx.notify();
            view.trials.keep(from, &writing.changes, kept, over)
        })
    }

    fn written(&mut self, writing: Writing, kept: Arc<Variant>, cx: &mut Context<Self>) {
        let step = self.is_kept(&writing, kept.clone(), cx);
        let to = step.to();
        self.view.update(cx, |view, _| view.was_kept());
        let Writing {
            model, then_export, ..
        } = writing;
        let script = then_export.then(|| model.clone());
        self.varying.steps.push(Done::Kept(Box::new((model, step))));
        self.list_variants(cx);
        self.say_last(cx);
        toast::withdraw(REFUSED, cx);
        let library = cx.weak_entity();
        // The variant says nothing of single pieces: what is tried on them goes on there, with what was
        // already.
        let view = self.view.read(cx);
        let tried = view.trials.of(&to);
        let left = tried.and_then(|it| still_tried(it, view.script_of_pieces().as_deref()));
        let detail = match left {
            Some(left) => format!("{}. {left}", path_said(&kept)),
            None => path_said(&kept),
        };
        let said = Toast::success(format!("{} kept", shown(&kept.name)))
            .detail(detail)
            .action("Undo", move |_, cx: &mut App| {
                // The window may be closed.
                let _ = library.update(cx, Self::undo);
            });
        toast(said.keyed(DONE), cx);
        match script {
            Some(script) => self.export_kept(script, &kept, cx),
            None => self.count_exports(cx),
        }
    }

    /// The view knows whether its `Undo` is for what was kept.
    pub(super) fn say_last(&mut self, cx: &mut Context<Self>) {
        let last = match self.varying.steps.last() {
            Some(Done::Kept(last)) => Some(last.1.to()),
            _ => None,
        };
        self.view.update(cx, |view, cx| {
            view.trials.just_kept = last;
            cx.notify();
        });
    }

    /// Scripts are saved.
    pub(super) fn saved_some(&mut self, saved: SavedTexts, cx: &mut Context<Self>) {
        self.varying.steps.push(Done::Saved(saved));
        self.say_last(cx);
    }

    /// The text of a script that is gone is given up.
    pub(super) fn gave_up(&mut self, last: GivenUp, cx: &mut Context<Self>) {
        self.varying.steps.push(Done::GivenUp(Box::new(last)));
        self.say_last(cx);
    }

    /// A change of the categories is the last thing that was done, or no longer is.
    pub(super) fn filed_one(&mut self, is_one: bool, cx: &mut Context<Self>) {
        match is_one {
            true => self.varying.filed(),
            false => self.varying.not_filed(),
        }
        self.say_last(cx);
    }

    /// Takes back the last thing that was done: a variant, a view or a reference that was kept, what was
    /// given to another part or model, files that were exported, a script that was started, a text that
    /// was given up, tabs that were closed, or a change of the categories.
    pub(super) fn undo(&mut self, cx: &mut Context<Self>) {
        if self.varying.is_busy || self.kept.is_saving {
            return;
        }
        match self.varying.steps.pop() {
            Some(Done::Kept(last)) => self.take_back(last, cx),
            Some(Done::Saved(last)) => self.unsave(last, cx),
            Some(Done::Exported(last)) => self.take_exports_back(last, cx),
            Some(Done::Acted(last)) => self.take_act_back(last, cx),
            Some(Done::Gave(last)) => self.take_gift_back(last, cx),
            Some(Done::Looked(last)) => self.take_look_back(last, cx),
            Some(Done::Started(last)) => self.take_script_back(last, cx),
            Some(Done::Viewed(last)) => self.take_view_back(last, cx),
            Some(Done::Limited(last)) => self.take_limits_back(last, cx),
            Some(Done::Referred(last)) => self.take_reference_back(last, cx),
            Some(Done::Pixels(last)) => self.take_pixels_back(last, cx),
            Some(Done::Sized(last)) => self.take_size_back(last, cx),
            Some(Done::GivenUp(last)) => self.bring_back(*last, cx),
            Some(Done::Closed(last)) => self.reopen(last, cx),
            Some(Done::Together(last)) => self.reopen_together(last, cx),
            Some(Done::Filed(after)) => self.unfile(after, cx),
            // Asked for without one too: some are not known yet.
            None => self.unfile(self.varying.tries, cx),
        }
        self.say_last(cx);
    }

    fn take_back(&mut self, last: Box<(PathBuf, Step)>, cx: &mut Context<Self>) {
        let (model, step) = &*last;
        let trials = &self.view.read(cx).trials;
        if !trials.can_take_back(step) {
            let what = Row::of(Path::new(""), model.clone()).name;
            let nothing = Toast::notice("Nothing was undone");
            let why = format!("Something else is tried on {what} since. Take it back first.");
            toast(nothing.detail(why), cx);
            return self.varying.steps.push(Done::Kept(last));
        }
        let worn: Vec<Changes> = trials.every_without(&step.to()).cloned().collect();
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        toast::withdraw(DONE, cx);
        let (kept, before) = (step.kept.clone(), step.before.clone());
        self.varying.is_busy = true;
        let round = self.varying.round;
        cx.spawn(async move |library, cx| {
            let done = cx.background_spawn(async move {
                Variants::of(&folder)?.take_back_kept(&kept, before.as_deref(), &worn)
            });
            let done = done.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round != round {
                    return;
                }
                library.varying.is_busy = false;
                match done {
                    Ok(()) => library.taken_back(last, cx),
                    Err(why) => library.say_not_undone(last, &why, cx),
                }
                library.say_last(cx);
            });
        })
        .detach();
    }

    fn taken_back(&mut self, last: Box<(PathBuf, Step)>, cx: &mut Context<Self>) {
        let (model, step) = *last;
        let kept = step.kept.clone();
        let is_shown = self.give_back(&model, step, cx);
        self.list_variants(cx);
        if !is_shown {
            // Nothing else tells it.
            let title = format!("{} is taken back", shown(&kept.name));
            toast(Toast::notice(title).keyed(DONE), cx);
        }
        self.count_exports(cx);
    }

    /// The variant is as it was before it was kept, or not there: that is tried again. Whether its model
    /// is the one that is shown.
    pub(super) fn give_back(&mut self, model: &Path, step: Step, cx: &mut Context<Self>) -> bool {
        self.varying.writes += 1;
        let (kept, to) = (step.kept.clone(), step.to());
        let from = step.from.clone();
        if step.before.is_none() {
            self.varying.has_no_more(&kept);
            // Nothing is tried on it any more.
            if let (Some(disk), Some(place)) = (self.back.disk(), self.place_of(model, &to, cx)) {
                disk.give(place, kept.changes.clone());
            }
            self.kept.mark(model, to.variant.as_deref(), false);
        }
        let is_shown = self.view.update(cx, |view, cx| {
            cx.notify();
            view.trials.take_back(step);
            view.trials.worn().is_some_and(|worn| worn.file == to.file)
        });
        if let Some(gone) = self.gone_variant(&from, cx) {
            // What it was tried on is not there any more: it waits in its file, as it did, with what was done
            // since.
            let changes = self.view.update(cx, |view, _| {
                let changes = view.trials.of(&from).cloned();
                view.trials.forget_all_of(&from);
                changes
            });
            self.waits_as(model, &gone, changes.unwrap_or_default(), cx);
        }
        self.write_trials_soon(cx);
        is_shown
    }

    fn say_not_undone(
        &mut self,
        last: Box<(PathBuf, Step)>,
        why: &VariantError,
        cx: &mut Context<Self>,
    ) {
        let nothing = Toast::notice("Nothing was undone");
        let detail = match why {
            VariantError::Changed | VariantError::NotThere => {
                "It was changed elsewhere since.".to_owned()
            }
            why => {
                // The disk may allow it later.
                self.varying.steps.push(Done::Kept(last));
                sentence(&shown(&why.to_string()))
            }
        };
        toast(nothing.detail(detail), cx);
    }

    /// What the pill of the model says it wears, whether that is changed, and whether its name is
    /// being typed in its place. None as long as it has no variant.
    pub(super) fn worn_word(&self, model: &Path, cx: &App) -> Option<(SharedString, bool, bool)> {
        let file = self.file_of(model)?;
        let trials = &self.view.read(cx).trials;
        let variants = trials.variants.list(&file);
        if variants.is_empty() {
            return None;
        }
        let opened = Of::opened(&file);
        let as_opened: SharedString = match trials.is_unkept(&opened) {
            true => NOT_KEPT.into(),
            false => as_was(&file).into(),
        };
        let worn = trials.variants.worn(&file);
        let word = variants.iter().find(|it| Of::on(&file, it) == worn);
        let word = word.map_or(as_opened, |it| shown(&it.name).into());
        let naming = self.varying.naming.as_ref();
        let is_named = naming.is_some_and(|it| !it.is_row && it.on.model == model);
        Some((word, trials.is_unkept(&worn), is_named))
    }

    /// The name of what the model wears, over the view, and the list of the others. None as long as
    /// it has no variant. Its list opens `under` the menu of the line when the pill has no room there.
    pub(super) fn variant_pill(
        &mut self,
        model: &Path,
        under: Option<&ListAnchor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        for picture in self.varying.gone.drain(..) {
            // The window waits by itself until it is not painted any more.
            let _ = window.drop_image(picture);
        }
        let file = self.file_of(model)?;
        let trials = &self.view.read(cx).trials;
        let variants = trials.variants.list(&file).iter();
        let variants: Vec<Of> = variants.map(|it| Of::on(&file, it)).collect();
        if variants.is_empty() {
            return None;
        }
        let is_shown = |view: &ModelView| view.in_picture().is_some_and(|it| it.0 == file);
        let opens = is_shown(self.view.read(cx)) && self.varying.opens.as_deref() == Some(model);
        if opens {
            self.varying.opens = None;
        }
        let naming = self.varying.naming.as_ref().filter(|it| !it.is_row);
        let is_named = naming.map(|naming| naming.on.model == model);
        if is_named == Some(false) {
            // Another model is looked at.
            self.varying.naming = None;
        }
        let field = match is_named {
            Some(true) => self.naming_field("variant-naming".to_owned(), cx),
            _ => None,
        };
        for of in variants {
            self.varying.menus.entry(of).or_insert_with_key(|of| {
                let on = On {
                    model: model.to_owned(),
                    of: of.clone(),
                };
                Self::variant_menu(&on, false, cx)
            });
        }
        let trials = &self.view.read(cx).trials;
        let variants = trials.variants.list(&file);
        let opened = Of::opened(&file);
        let as_opened = match trials.is_unkept(&opened) {
            true => NOT_KEPT,
            false => as_was(&file),
        };
        let mut all: Vec<(Of, SharedString)> = vec![(opened, as_opened.into())];
        let of = |variant: &Arc<Variant>| (Of::on(&file, variant), shown(&variant.name).into());
        all.extend(variants.iter().map(of));
        let worn = trials.variants.worn(&file);
        let at = all.iter().position(|(of, _)| *of == worn).unwrap_or(0);
        let rows = all.iter().map(|(of, name)| {
            let key = of.variant.clone().unwrap_or("as-opened".into());
            let picture = self.varying.drawn.get(of).map(|it| it.picture.clone());
            let row = PointedRow::new(key, name.clone()).picture(picture);
            let row = match self.varying.menus.get(of) {
                Some(menu) => row.menu(menu.clone()),
                None => row,
            };
            match trials.is_unkept(of) {
                true => row.trailing(|_, cx| dot(cx)),
                false => row,
            }
        });
        let rows: Vec<PointedRow> = rows.collect();
        let (name, is_unkept) = (all[at].1.clone(), trials.is_unkept(&worn));
        let (library, listed) = (cx.weak_entity(), cx.weak_entity());
        let kept = self.varying.toggle.clone();
        let list = PointedList::new(
            "variant",
            "Variants",
            rows,
            move |open, toggle, window, cx| {
                *kept.borrow_mut() = Some((open, toggle.clone()));
                if opens && !open {
                    let (listed, toggle) = (listed.clone(), toggle.clone());
                    // Once it is there.
                    window.defer(cx, move |window, cx| {
                        let _ = listed.update(cx, |library, cx| library.draw_variants(cx));
                        toggle.call(window, cx);
                    });
                }
                if let Some(field) = field {
                    let place = div().flex_none().w(px(LONGEST)).child(field);
                    return place.into_any_element();
                }
                let there = fade("variant-dot", is_unkept, HOVER, window, cx);
                let read = changed(&ElementId::from("variant-name"), &name, window, cx);
                let has_keys =
                    toggle.focus().is_focused(window) && window.last_input_was_keyboard();
                let lit = fade("variant-lit", open || has_keys, HOVER, window, cx);
                let (colors, sizes) = (palette(cx), look().sizes);
                let said = match is_unkept {
                    true => format!("Variant: {name}, changed"),
                    false => format!("Variant: {name}"),
                };
                // The list gives its trigger a focus that the Tab key passes by.
                let focus = toggle.focus().clone().tab_stop(true);
                let pill = div()
                    .id("variant-pill-look")
                    .flex_none()
                    .max_w(px(LONGEST))
                    .h(sizes.pill)
                    .px(sizes.pill_padding)
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .ui_text()
                    .text_size(px(11.5))
                    .text_color(colors.text)
                    .cursor_pointer();
                let pill = pressable(pill, move |pill, hover, pressed| {
                    let on = lit.max(hover).max(pressed);
                    let name = CutText::new("variant-name", name);
                    pill.rounded(px(7.0))
                        .border_1()
                        .bg(colors.field)
                        .border_color(mix(colors.field_line, colors.focus_line, on))
                        .children((there > 0.0).then(|| dot_of(colors.text).opacity(there)))
                        .child(div().min_w_0().opacity(read).child(name))
                        .child(icon(Icon::Chevron).size(px(10.0)).text_color(colors.mute))
                });
                // The focus is given around what is drawn, after `test_support`: the kit wraps what
                // it draws in its own, which would tell a test nothing of a focus given before.
                div()
                    .id("variant-pill")
                    .role(Role::Button)
                    .aria_label(said)
                    .aria_expanded(open)
                    .flex_none()
                    .flex()
                    .on_click(move |_, window, cx| {
                        // It is what is drawn: it is there.
                        let _ = listed.update(cx, |library, cx| library.draw_variants(cx));
                        toggle.call(window, cx);
                    })
                    .child(pill)
                    .test_support()
                    .track_focus(&focus)
                    .into_any_element()
            },
        )
        .current(Some(at))
        .search("Search the variants")
        .align(Align::End)
        .under(under)
        .on_change(move |pointing, _, cx| {
            // The list may outlive the window.
            let _ = library.update(cx, |library, cx| {
                let of = |at: usize| all.get(at).map(|(of, _)| of.clone());
                library.varying.pointed = match pointing {
                    Pointing::At(at) => of(at),
                    _ => None,
                };
                library.view.update(cx, |view, cx| {
                    match pointing {
                        Pointing::At(at) => view.trials.point_at(of(at)),
                        Pointing::Left | Pointing::Escaped | Pointing::Outside => {
                            view.trials.point_at(None);
                        }
                        Pointing::Chosen(at) => {
                            if let Some(of) = of(at) {
                                view.trials.wear(&of);
                            }
                        }
                    }
                    cx.notify();
                });
                cx.notify();
            });
        });
        let model = model.to_owned();
        let keys = cx.listener(move |library, event, window, cx| {
            library.key_in_list(model.clone(), event, window, cx);
        });
        let list = div().flex_none().on_key_down(keys).child(list);
        Some(enter("variants-there", 0, list).into_any_element())
    }

    /// Those that were drawn once are drawn again when they changed.
    pub(super) fn draw_again(&mut self, file: &SharedString, cx: &mut Context<Self>) {
        if self.varying.drawn.keys().any(|of| of.file == *file) {
            self.draw_variants(cx);
        }
    }

    /// Makes the pictures of the list that are not there or say no more what is tried, one after the
    /// other and away from the window.
    pub(super) fn draw_variants(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        let view = self.view.read(cx);
        let Some((file, model)) = view.in_picture() else {
            return;
        };
        let Some(sitter) = view.sitter(&file) else {
            return;
        };
        let Some(seen) = sitter.seen else {
            return;
        };
        // Its settings make another model of it, which the changes say.
        let model = match is_script(Path::new(&*file)) {
            true => self.making.texts(),
            false => model,
        };
        let textures = self.varying.textures;
        let variants = view.trials.variants.list(&file).iter();
        let all = [Of::opened(&file)].into_iter();
        let all = all.chain(variants.map(|variant| Of::on(&file, variant)));
        let due = all.filter_map(|of| {
            let changes = view.trials.of(&of).cloned().unwrap_or_default();
            let drawn = self.varying.drawn.get(&of);
            let is_right =
                |it: &Drawn| it.model == model && it.changes == changes && it.textures == textures;
            if drawn.is_some_and(is_right) {
                return None;
            }
            let looks = view.trials.looks_with(&file, Some(&changes))?;
            Some((of, changes, looks))
        });
        let due: Vec<(Of, Changes, Looks)> = due.collect();
        if due.is_empty() {
            return;
        }
        let artist = Artist {
            device: sitter.device,
            queue: sitter.queue,
            shadows: sitter.shadows,
            renderer: Arc::default(),
            folder,
            scripts: self.loader.scripts().clone(),
            typed: self.view.read(cx).typed(),
            textures,
        };
        let Some(path) = self.kept.known().find(|(known, _)| **known == file) else {
            return;
        };
        let path = path.1.to_owned();
        self.varying.drawing += 1;
        let (round, drawing) = (self.varying.round, self.varying.drawing);
        cx.spawn(async move |library, cx| {
            for (of, changes, looks) in due {
                let drawn = match seen.is_for(&changes) {
                    true => {
                        let (ready, looks) = (seen.ready.clone(), Arc::new(looks));
                        artist.draw(ready, looks, SMALLER, cx).await
                    }
                    false => artist.read(&path, &changes, SMALLER, cx).await,
                };
                let picture = match drawn {
                    Ok(Some(picture)) => picture,
                    Ok(None) => continue,
                    Err(why) => {
                        let what = format!("a variant has no picture: {why}");
                        message_line("warning", None, None, &what);
                        // The script of another one may be right.
                        continue;
                    }
                };
                let drawn = Drawn {
                    model,
                    changes,
                    textures,
                    picture,
                };
                let is_wanted = library.update(cx, |library, cx| {
                    let varying = &mut library.varying;
                    if varying.round != round || varying.textures != textures {
                        return false;
                    }
                    if let Some(old) = varying.drawn.insert(of, drawn) {
                        varying.gone.push(old.picture);
                    }
                    cx.notify();
                    varying.drawing == drawing
                });
                // The window may be closed.
                if !is_wanted.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }
}

/// The variants of these files.
fn names_of(unread: &[(PathBuf, String)]) -> impl Iterator<Item = String> {
    let names = unread.iter().filter_map(|(path, _)| path.file_stem());
    names.map(|name| name.to_string_lossy().into_owned())
}

/// Where a variant is, or the textures that were copied for it.
pub(super) fn path_said(kept: &Variant) -> String {
    let textures = kept.copied.iter().map(|copied| copied.folder() + "/");
    let textures: Vec<String> = textures.collect();
    let said = match textures.is_empty() {
        true => kept.path(),
        false => format!("Copied in {}", textures.join(", ")),
    };
    shown(&said)
}

/// What is tried stays as it is.
pub(super) fn say_not_kept(name: &SharedString, why: &VariantError, cx: &mut App) {
    message_line(
        "warning",
        None,
        None,
        &format!("a variant is not kept: {why}"),
    );
    let detail = match why {
        VariantError::Changed => {
            "Something else has changed it since. As new keeps this under another name.".into()
        }
        VariantError::NotThere => {
            "It is not there any more. As new keeps this under another name.".into()
        }
        why => format!(
            "{} What is tried stays.",
            sentence(&shown(&why.to_string()))
        ),
    };
    let failure = Toast::failure(format!("{} was not kept", shown(name)));
    toast(failure.detail(detail).keyed(REFUSED), cx);
}

/// What is not kept.
fn dot(cx: &App) -> Div {
    dot_of(palette(cx).text)
}

fn dot_of(color: gpui_kit::Hsla) -> Div {
    div().flex_none().size(px(6.0)).rounded_full().bg(color)
}
