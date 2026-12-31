//! What the variants and the trials say, given to something else in one click: a part that its model
//! does not have any more to one that it has, or the variants of a model that is not there any more to
//! another model. The core writes all the files or none, and all of it can be taken back.
//!
//! A model that is not there is looked for in the project by its content, away from the window. Where it
//! is found is only said: nothing goes there before a click.

use std::collections::HashMap;
use std::mem;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_design_system::{Toast, toast};
use gpui_kit::{App, AppContext, Context, SharedString, Task};
use kassets_core::Folder;
use kassets_core::changes::{Giving, Places, Target};
use kassets_core::exports::Numbers;
use kassets_core::solids::grouped;
use kassets_core::trials::{self, Trials};
use kassets_core::variants::{
    GiveError, Given, Holder, Listed, Staying, Summary, VariantError, Variants,
};

use super::filing::DONE;
use super::variants::{Came, Done, Listing};
use super::written::Disk;
use super::{Library, text};
use crate::output::{message_line, shown};
use crate::window::pictures::Shown;
use crate::window::rows::Row;
use crate::window::said::sentence;
use crate::window::view::{Adrift, Give, Taker, last_of};

/// The toast of what could not be given.
const REFUSED: &str = "not-given";

/// Every line of the list of the models is laid out at each image while it is open: some dozens of them
/// at most.
const MOST: usize = 60;

/// The models that are not there any more and that have variants.
#[derive(Default)]
pub struct Moving {
    gone: Vec<Summary>,
    /// Where they may be now, by the path they had: the models that hold the same content.
    found: HashMap<PathBuf, Vec<PathBuf>>,
    /// Some models of the project were not looked at.
    is_cut: bool,
    /// The models that were read, but while others are.
    pub(super) numbers: Numbers,
    /// Dropped with the folder, which stops it.
    finding: Option<Task<()>>,
    /// Something changed since it began.
    is_due: bool,
}

impl Moving {
    /// Whether this model is one of them.
    pub fn has(&self, model: &Path) -> bool {
        self.gone.iter().any(|it| it.model == model)
    }

    /// Where a model is now, when only one is the same.
    pub fn only(&self, model: &Path) -> Option<&PathBuf> {
        match self.found.get(model)?.as_slice() {
            [one] if self.has(model) => Some(one),
            _ => None,
        }
    }
}

/// What is given, and to what.
enum What {
    Part {
        places: Arc<Places>,
        from: Target,
        to: Target,
    },
    Model {
        to: PathBuf,
    },
}

struct Order {
    folder: Folder,
    /// The one that lost a part, or the one that is gone.
    model: PathBuf,
    what: What,
}

impl Order {
    /// Those whose variants change.
    fn models(&self) -> Vec<PathBuf> {
        let to = match &self.what {
            What::Part { .. } => None,
            What::Model { to } => Some(to.clone()),
        };
        [self.model.clone()].into_iter().chain(to).collect()
    }

    /// For the background.
    fn give(&self, trials: &Trials) -> Result<Given, GiveError> {
        let variants = Variants::of(&self.folder)?;
        match &self.what {
            What::Part { places, from, to } => match Giving::new(places, from, to) {
                Some(giving) => variants.give_part(trials, &self.model, &giving),
                None => Ok(Given::default()),
            },
            What::Model { to } => variants.give_model(trials, &self.model, to, &Staying::new()),
        }
    }
}

/// What can be taken back.
pub struct Gave {
    order: Order,
    given: Arc<Given>,
    /// How many times something was tried before: what was done last is taken back first.
    pub after: u64,
}

/// What the disk says once files were written.
struct Again {
    listing: Option<Listing>,
    tried: trials::Listed,
    /// The models that were looked at.
    came: Vec<(SharedString, PathBuf, Came)>,
}

impl Again {
    /// For the background.
    fn read(disk: &Disk, folder: &Folder, known: Vec<(SharedString, PathBuf)>) -> Self {
        let listing = Listing::read(folder);
        let index = listing.as_ref().map(|listing| &listing.index);
        let came = known.into_iter().map(|(file, model)| {
            let came = Came::read(Some(disk), folder, &model, index, None);
            (file, model, came)
        });
        let came = came.collect();
        Self {
            // What waited for a variant that is gone may just have come to its model.
            tried: disk.list(folder),
            came,
            listing,
        }
    }
}

impl Library {
    /// The models of these variants are not there any more.
    pub(super) fn models_gone(&mut self, gone: Vec<Summary>, cx: &mut Context<Self>) {
        let Some(folder) = self.folder() else { return };
        let of_models = gone.chunk_by(|a, b| a.model == b.model);
        let rows = of_models.map(|of_model| Row::of(folder.root(), of_model[0].model.clone()));
        let rows: Vec<Row> = rows.collect();
        self.rows.set_gone(rows);
        // Where they are does not change when something else is written.
        if self.moving.gone != gone {
            self.moving.gone = gone;
            self.look_for_moved(cx);
        }
    }

    /// Models came in the folder: one that was gone may be there again, or somewhere else.
    pub(super) fn models_came(&mut self, came: &[PathBuf], cx: &mut Context<Self>) {
        match came.iter().any(|path| self.moving.has(path)) {
            true => self.variants_again(cx),
            false => self.look_for_moved(cx),
        }
    }

    /// Models left the folder: some had variants, or one that was found is not there any more.
    pub(super) fn models_left(&mut self, left: &[PathBuf], cx: &mut Context<Self>) {
        let index = self.varying.index();
        let has_some = |path: &PathBuf| index.as_ref().is_some_and(|all| all.contains_key(path));
        match left.iter().any(has_some) {
            true => self.variants_again(cx),
            false => self.look_for_moved(cx),
        }
    }

    /// Looks for the models that are gone among those of the project.
    fn look_for_moved(&mut self, cx: &mut Context<Self>) {
        if self.moving.gone.is_empty() {
            self.moving.found.clear();
            self.moving.finding = None;
            self.moving.is_due = false;
            return;
        }
        if self.moving.finding.is_some() {
            self.moving.is_due = true;
            return;
        }
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        let listed = Listed {
            variants: self.moving.gone.clone(),
            ..Listed::default()
        };
        let mut numbers = mem::take(&mut self.moving.numbers);
        // Closed once nobody waits for what is found.
        let (told, waits) = async_channel::bounded::<()>(1);
        let look = cx.background_spawn(async move {
            let mut found: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
            let is_cut = Variants::of(&folder).is_ok_and(|variants| {
                variants.find_moved(&listed, &mut numbers, |it| {
                    if let Some(it) = it {
                        found.entry(it.gone).or_default().push(it.model);
                    }
                    match told.is_closed() {
                        true => ControlFlow::Break(()),
                        false => ControlFlow::Continue(()),
                    }
                })
            });
            for models in found.values_mut() {
                models.sort();
                models.dedup();
            }
            (found, is_cut, numbers)
        });
        self.moving.finding = Some(cx.spawn(async move |library, cx| {
            let (found, is_cut, numbers) = look.await;
            drop(waits);
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                let moving = &mut library.moving;
                (moving.found, moving.is_cut, moving.numbers) = (found, is_cut, numbers);
                moving.finding = None;
                if mem::take(&mut moving.is_due) {
                    library.look_for_moved(cx);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Tells the view that its model is not there any more, and where it may be.
    pub(super) fn tell_adrift(&mut self, cx: &mut Context<Self>) {
        let adrift = self.adrift();
        self.view.update(cx, |view, _| view.tell_adrift(adrift));
    }

    fn adrift(&self) -> Option<Adrift> {
        let row = self.wanted()?;
        let path = &row.place.path;
        // A tool that saves by taking a file away brings it back soon.
        if !self.moving.has(path) || !self.rows.is_lost(&row.place) {
            return None;
        }
        let of_it = self.moving.gone.iter().filter(|it| it.model == *path);
        let on = self.rows.chosen().filter(|it| it.path == *path);
        let on = on.and_then(|it| it.variant.clone());
        let on = on.or_else(|| Some(of_it.clone().next()?.file.clone().into()));
        let picture = on.and_then(
            |file| match self.varying.shots.look(&(path.clone(), file)) {
                Shown::Picture(picture, _) => Some(picture),
                _ => None,
            },
        );
        let found = self.moving.found.get(path).into_iter().flatten();
        Some(Adrift {
            file: self.file_of(path)?,
            name: row.name.clone(),
            variants: of_it.count(),
            found: found.map(|model| self.taker(model)).collect(),
            is_looking: self.moving.finding.is_some(),
            is_cut: self.moving.is_cut,
            picture,
        })
    }

    /// A model as it is offered. It may be out of the opened folder, in its project.
    fn taker(&self, model: &Path) -> Taker {
        let row = self.rows.find(model);
        let name = row.map(|row| row.name.clone());
        let file = self.file_of(model);
        Taker {
            path: model.to_owned(),
            name: name.unwrap_or_else(|| Row::of(Path::new(""), model.to_owned()).name),
            file: file.unwrap_or_else(|| text(model)),
            picture: self.pictures.as_ref().and_then(|it| it.there(model)),
        }
    }

    /// The models that may take the variants of one that is gone: those that are the same, those that
    /// the search of the library finds, then those whose name is the most like it.
    fn takers(&self, gone: &Path) -> Vec<Taker> {
        let same = self.moving.found.get(gone).into_iter().flatten();
        let mut paths: Vec<&Path> = same.map(PathBuf::as_path).collect();
        if self.rows.query().is_some() {
            let listed = (0..self.rows.len()).filter_map(|index| self.rows.get(index));
            let listed = listed.filter(|row| row.place.variant.is_none() && !row.is_lost);
            paths.extend(listed.map(|row| row.place.path.as_path()));
        }
        let mut others: Vec<&Path> = self.rows.there_now().collect();
        let words = words_of(gone);
        others.sort_by_cached_key(|path| {
            let own = words_of(path);
            let alike = own.iter().filter(|word| words.contains(word)).count();
            (
                path.extension() != gone.extension(),
                usize::MAX - alike,
                own.len().abs_diff(words.len()),
                path.parent() != gone.parent(),
                *path,
            )
        });
        paths.extend(others);
        let mut takers: Vec<Taker> = Vec::new();
        for path in paths {
            if takers.len() == MOST {
                break;
            }
            if !takers.iter().any(|it| it.path == path) {
                takers.push(self.taker(path));
            }
        }
        takers
    }

    pub(super) fn give_asked(&mut self, asked: &Give, cx: &mut Context<Self>) {
        let Some(model) = self.wanted().map(|row| row.place.path.clone()) else {
            return;
        };
        match asked {
            Give::List => {
                let takers = self.takers(&model);
                self.view.update(cx, |view, cx| view.offer(takers, cx));
            }
            Give::Model(to) => self.give_over(model, What::Model { to: to.clone() }, cx),
            Give::Part { from, to } => {
                let view = self.view.read(cx);
                let file = self.file_of(&model);
                // Another one may be on its way.
                let shown = view.shown().filter(|it| Some(&it.file) == file.as_ref());
                let Some(places) = shown.map(|it| it.opened.places().clone()) else {
                    return;
                };
                let (from, to) = (from.clone(), to.clone());
                self.give_over(model, What::Part { places, from, to }, cx);
            }
        }
    }

    /// Those of these models that were looked at.
    fn known_of(&self, models: &[PathBuf]) -> Vec<(SharedString, PathBuf)> {
        let known = self.kept.known();
        let known = known.filter(|(_, path)| models.iter().any(|model| *model == **path));
        known
            .map(|(file, path)| (file.clone(), path.to_owned()))
            .collect()
    }

    /// Gives it on the disk, in all the files that say it or in none, then here.
    fn give_over(&mut self, model: PathBuf, what: What, cx: &mut Context<Self>) {
        let (Some(folder), Some(disk)) = (self.folder().cloned(), self.back.disk()) else {
            return;
        };
        if self.kept.is_saving || !self.varying.begin() {
            return;
        }
        self.view.update(cx, |view, _| view.trials.finish());
        self.keep_trials(cx);
        let order = Order {
            folder,
            model,
            what,
        };
        let known = self.known_of(&order.models());
        let round = self.varying.round();
        cx.spawn(async move |library, cx| {
            let done = cx.background_spawn(async move {
                let (written, done) = disk.aside(&order.models(), |trials| order.give(trials));
                let is_done = matches!(done, Some(Ok(_)));
                let again = is_done.then(|| Again::read(&disk, &order.folder, known));
                (order, written, done, again)
            });
            let (order, written, done, again) = done.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() != round {
                    return;
                }
                library.varying.end();
                library.trials_written(written, cx);
                match (done, again) {
                    (Some(Ok(given)), Some(again)) => library.gave(order, given, again, cx),
                    (Some(Err(why)), _) => library.not_given(&why, cx),
                    _ => {
                        let what = "What is tried on it cannot be written, and would be lost.";
                        let failure = Toast::failure("Nothing was given").detail(what);
                        toast(failure.keyed(REFUSED), cx);
                    }
                }
            });
        })
        .detach();
    }

    fn gave(&mut self, order: Order, given: Given, again: Again, cx: &mut Context<Self>) {
        let was_on = self.is_on(&order.model);
        self.read_over(&order, again, cx);
        if given.holders.is_empty() {
            let nothing = Toast::notice("Nothing was given");
            return toast(nothing.detail("Nothing says it any more."), cx);
        }
        let name = match &order.what {
            What::Part { to, .. } => last_of(to),
            What::Model { to } => self.taker(to).name,
        };
        if let What::Model { to } = &order.what
            && let Some(variant) = was_on
        {
            self.goes_to(to, variant, cx);
        }
        toast::withdraw(REFUSED, cx);
        let detail = said_of(&given);
        self.varying.steps.push(Done::Gave(Box::new(Gave {
            order,
            given: Arc::new(given),
            after: self.varying.tries,
        })));
        self.say_last(cx);
        let library = cx.weak_entity();
        let said = Toast::success(format!("Given to {name}"))
            .detail(detail)
            .action("Undo", move |_, cx: &mut App| {
                // The window may be closed.
                let _ = library.update(cx, Self::undo);
            });
        toast(said.keyed(DONE), cx);
    }

    fn not_given(&mut self, why: &GiveError, cx: &mut Context<Self>) {
        message_line("warning", None, None, &format!("nothing is given: {why}"));
        if is_other(why) {
            // Nobody told it: it is seen as it is.
            self.variants_again(cx);
        }
        let failure = Toast::failure("Nothing was given");
        toast(
            failure
                .detail(sentence(&shown(&why.to_string())))
                .keyed(REFUSED),
            cx,
        );
    }

    /// Whether the library is on a model, and on which of its variants.
    fn is_on(&self, model: &Path) -> Option<Option<SharedString>> {
        let chosen = self.rows.chosen().filter(|it| it.path == *model);
        chosen
            .filter(|_| self.tabs.is_library())
            .map(|it| it.variant.clone())
    }

    /// The library goes to another model with the variant it was on.
    fn goes_to(&mut self, model: &Path, variant: Option<SharedString>, cx: &mut Context<Self>) {
        let place = Row::of(Path::new(""), model.to_owned()).place;
        if self.rows.choose_place(&place.wearing(variant)) {
            self.list.bring_chosen();
            self.show_chosen(cx);
        }
    }

    /// The files of the models of an order were written by the core: what was known of them is
    /// forgotten, and is what was read since.
    fn read_over(&mut self, order: &Order, again: Again, cx: &mut Context<Self>) {
        self.varying.writes += 1;
        for model in order.models() {
            self.kept.unmark(&model);
            for tried in again.tried.of(&model) {
                let variant = tried.variant.as_ref().filter(|it| it.is_there);
                self.kept
                    .mark(&model, variant.map(|it| it.file.as_str()), true);
            }
        }
        for (file, model, came) in again.came {
            // Nothing else took it away.
            let worn = self.view.update(cx, |view, _| {
                view.trials.forget_model(&file);
                view.trials.variants.worn(&file)
            });
            self.varying.leaving = Some(worn);
            self.came(&file, &model, came, cx);
            self.varying.leaving = None;
        }
        self.say_gone(cx);
        match again.listing {
            Some(listing) => {
                self.takes_listing(listing, cx);
                let now = cx.background_executor().now();
                self.variants_left(Some(now), cx);
            }
            None => self.variants_again(cx),
        }
        self.count_exports(cx);
        cx.notify();
    }

    /// What was given is taken back, in all the files or in none.
    pub(super) fn take_gift_back(&mut self, last: Box<Gave>, cx: &mut Context<Self>) {
        self.view.update(cx, |view, _| view.trials.finish());
        self.keep_trials(cx);
        let Some(disk) = self.back.disk() else { return };
        if !self.varying.begin() {
            return self.varying.steps.push(Done::Gave(last));
        }
        toast::withdraw(DONE, cx);
        let known = self.known_of(&last.order.models());
        let round = self.varying.round();
        cx.spawn(async move |library, cx| {
            let done = cx.background_spawn(async move {
                let Gave { order, given, .. } = &*last;
                let (written, done) = disk.aside(&order.models(), |trials| {
                    Variants::of(&order.folder)?.take_back(trials, given)
                });
                let is_done = matches!(done, Some(Ok(())));
                let again = is_done.then(|| Again::read(&disk, &order.folder, known));
                (last, written, done, again)
            });
            let (last, written, done, again) = done.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() != round {
                    return;
                }
                library.varying.end();
                library.trials_written(written, cx);
                match (done, again) {
                    (Some(Ok(())), Some(again)) => library.gift_taken_back(*last, again, cx),
                    (Some(Err(why)), _) => library.gift_stays(last, &why, cx),
                    _ => library.varying.steps.push(Done::Gave(last)),
                }
                library.say_last(cx);
            });
        })
        .detach();
    }

    fn gift_taken_back(&mut self, last: Gave, again: Again, cx: &mut Context<Self>) {
        let order = last.order;
        let was_on = match &order.what {
            What::Part { .. } => None,
            What::Model { to } => self.is_on(to),
        };
        self.read_over(&order, again, cx);
        let title = match &order.what {
            What::Part { to, .. } => format!("What {} was given is taken back", last_of(to)),
            What::Model { .. } => {
                let name = Row::of(Path::new(""), order.model.clone()).name;
                format!("The variants of {name} are its own again")
            }
        };
        if let Some(variant) = was_on.flatten() {
            self.goes_to(&order.model, Some(variant), cx);
        }
        toast(Toast::notice(title).keyed(DONE), cx);
    }

    fn gift_stays(&mut self, last: Box<Gave>, why: &GiveError, cx: &mut Context<Self>) {
        let is_tried_since = last.after != self.varying.tries;
        let detail = match is_other(why) {
            true if is_tried_since => {
                "Something else is tried since. Take it back first.".to_owned()
            }
            true => "It was changed elsewhere since.".to_owned(),
            false => sentence(&shown(&why.to_string())),
        };
        // The disk may allow it later, and so may what is tried.
        if is_tried_since || !is_other(why) {
            self.varying.steps.push(Done::Gave(last));
        }
        toast(Toast::notice("Nothing was undone").detail(detail), cx);
    }
}

/// Whether a file is not the one that was read.
fn is_other(why: &GiveError) -> bool {
    matches!(
        why,
        GiveError::File(_, VariantError::Changed | VariantError::NotThere)
    )
}

/// The words of the name of a model, to tell which others are like it.
fn words_of(model: &Path) -> Vec<String> {
    let name = model.file_stem().unwrap_or_default().to_string_lossy();
    let name = name.to_lowercase();
    let words = name.split(|c: char| !c.is_alphanumeric());
    let words = words.filter(|word| !word.is_empty());
    words.map(str::to_owned).collect()
}

/// In how many files something was given, and what was left.
fn said_of(given: &Given) -> String {
    let is_kept = |holder: &&Holder| matches!(holder, Holder::Variant(_));
    let kept = given.holders.iter().filter(is_kept).count();
    let is_tried = kept < given.holders.len();
    let mut said = match kept {
        0 => "In what is tried and not kept".to_owned(),
        1 => "In 1 variant".to_owned(),
        many => format!("In {} variants", grouped(many as u64)),
    };
    if kept > 0 && is_tried {
        said.push_str(", and in what is tried");
    }
    said.push('.');
    if !given.stayed.is_empty() {
        said.push_str(" Something else is tried on that model: what was tried on this one waits.");
    }
    match given.unread.len() {
        0 => {}
        1 => said.push_str(" 1 file that is not understood is left."),
        many => said.push_str(&format!(
            " {} files that are not understood are left.",
            grouped(many as u64)
        )),
    }
    said
}
