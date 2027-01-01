//! What the model that is worked on is compared with: another model of the folder, one of its
//! variants, the model itself without what is tried on it, or as it is now. It is read here, away
//! from the window and after what is looked at, and nothing of it is written. The model as it is now
//! is not read: the view holds what it saw.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_design_system::{Toast, toast};
use gpui_kit::{App, AppContext, Context, SharedString};
use kassets_core::changes::Changes;
use kassets_core::scripts::is_script;
use kassets_core::solids::Detail;
use kassets_core::variants::{Variant, VariantError, Variants};
use kassets_render::{Loader, Unread, With};

use super::Library;
use crate::output::shown;
use crate::window::choice::How;
use crate::window::pictures::Shown;
use crate::window::rows::Row;
use crate::window::said::{Model, sentence};
use crate::window::tabs::Id;
use crate::window::variants::{NOT_KEPT, Of, as_was};
use crate::window::view::{Ask, Guest, Offer, Who};

/// How many of the last models that were looked at are offered.
const LAST: usize = 5;
/// Every line of the list is laid out at each image while it is open: some dozens of them at most.
pub(super) const MOST: usize = 60;
/// Of them, those that are kept for the files, which come after the models.
pub(super) const FILES: usize = 15;
/// The first line of the list.
const NOW: &str = "As it is now";

#[derive(Default)]
pub struct Guests {
    /// Made with the first comparison.
    loader: Option<Loader>,
    asked: Option<Asked>,
    /// How many were chosen: the last one is the guest, whatever the time a variant takes to be read.
    turn: u64,
    /// The models that were looked at, the last one first.
    last: Vec<Row>,
    /// The tab whose model is the guest as it was: it goes with that tab.
    frozen_in: Option<Id>,
}

/// The guest, as it was when it was chosen: what is tried here since is not put on it.
struct Asked {
    path: PathBuf,
    who: Who,
    name: SharedString,
    changes: Arc<Changes>,
    /// Its variant, as it was kept.
    kept: Option<Arc<Variant>>,
}

impl Guests {
    /// Another folder is opened.
    pub fn leave(&mut self) {
        self.asked = None;
        self.frozen_in = None;
        self.turn += 1;
        self.last.clear();
        if let Some(loader) = &self.loader {
            loader.leave();
        }
    }

    /// The models that were looked at, the last one first.
    pub fn last(&self) -> &[Row] {
        &self.last
    }

    /// This model is looked at.
    pub fn look_at(&mut self, row: &Row) {
        self.last.retain(|it| it.place != row.place);
        self.last.insert(0, row.clone());
        // One of them is the one that is shown.
        self.last.truncate(LAST + 1);
    }
}

impl Library {
    pub(super) fn guest_asked(&mut self, asked: &Ask, cx: &mut Context<Self>) {
        match asked {
            Ask::Key => self.compare_by_key(cx),
            Ask::List => {
                self.draw_variants(cx);
                self.offer_guests(cx);
            }
            Ask::With(who) => self.compare_with(who, cx),
            Ask::End => {
                self.guests.asked = None;
                self.guests.frozen_in = None;
                self.guests.turn += 1;
                if let Some(loader) = &self.guests.loader {
                    loader.leave();
                }
            }
        }
        cx.notify();
    }

    /// Two models that are chosen are compared. Otherwise the comparison ends, or the list opens.
    pub(super) fn compare_by_key(&mut self, cx: &mut Context<Self>) {
        if let Some((first, second)) = self.two_chosen() {
            self.choose(first, How::Alone, cx);
            if let Some(of) = self.of_row(&second, cx) {
                let who = Who {
                    of,
                    is_as_kept: false,
                    is_now: false,
                };
                self.compare_with(&who, cx);
            }
            return;
        }
        self.view
            .update(cx, |view, cx| match view.guesting.is_on() {
                true => view.end_comparing(cx),
                false => view.call_guests(cx),
            });
    }

    /// When there are two of them: where the first one is in the list, and the other one.
    pub(super) fn two_chosen(&self) -> Option<(usize, Row)> {
        if !self.tabs.is_library() || self.rows.count_chosen() != 2 {
            return None;
        }
        let all = (0..self.rows.len()).filter_map(|index| Some((index, self.rows.get(index)?)));
        let mut chosen = all.filter(|(_, row)| self.rows.is_chosen(row));
        let (first, one) = chosen.next()?;
        // The first one may have several rows.
        let (_, second) = chosen.find(|(_, row)| row.number != one.number)?;
        Some((first, second.clone()))
    }

    /// A variant of the list, or a model with the one it wears.
    fn of_row(&self, row: &Row, cx: &App) -> Option<Of> {
        let file = self.file_of(&row.place.path)?;
        Some(match &row.place.variant {
            Some(_) => Of {
                file,
                variant: row.place.variant.clone(),
            },
            None => self.view.read(cx).trials.variants.worn(&file),
        })
    }

    /// What it wears, and its changes: as it was kept, or with what is tried on it. `read` is its
    /// variant, when only the disk has it.
    fn worn_by(&self, who: &Who, read: Option<&Variant>, cx: &App) -> (SharedString, Changes) {
        if let Some(variant) = read {
            return (shown(&variant.name).into(), variant.changes.clone());
        }
        let trials = &self.view.read(cx).trials;
        let changes = match who.is_as_kept {
            true => trials.variants.kept(&who.of),
            false => trials.of(&who.of),
        };
        let is_tried = !who.is_as_kept && trials.is_unkept(&who.of);
        let wears = match (trials.variants.get(&who.of), is_tried) {
            (Some(variant), true) => format!("{}, changed", shown(&variant.name)).into(),
            (Some(variant), false) => shown(&variant.name).into(),
            (None, true) => NOT_KEPT.into(),
            (None, false) => as_was(&who.of.file).into(),
        };
        (wears, changes.cloned().unwrap_or_default())
    }

    /// Reads the variant of a model that was not looked at here, away from the window. Whether there
    /// is one to read: `then` is told of it, unless another guest was chosen meanwhile.
    fn read_variant(
        &self,
        of: &Of,
        then: impl FnOnce(&mut Self, Result<Variant, VariantError>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> bool {
        let is_known = self.view.read(cx).trials.variants.get(of).is_some();
        let (Some(folder), Some(file)) = (self.folder().cloned(), of.variant.clone()) else {
            return false;
        };
        if is_known {
            return false;
        }
        let turn = self.guests.turn;
        let read = cx.background_spawn(async move { Variants::of(&folder)?.open(&file) });
        cx.spawn(async move |library, cx| {
            let read = read.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.guests.turn == turn {
                    then(library, read, cx);
                }
            });
        })
        .detach();
        true
    }

    pub(super) fn compare_with(&mut self, who: &Who, cx: &mut Context<Self>) {
        if who.is_now {
            return self.freeze(cx);
        }
        self.guests.turn += 1;
        let asked = who.clone();
        let then = move |library: &mut Self,
                         read: Result<Variant, VariantError>,
                         cx: &mut Context<Self>| {
            match read {
                Ok(variant) => library.compare_as(&asked, Some(variant), cx),
                Err(error) => {
                    let failure = Toast::failure("The variant is not compared");
                    toast(failure.detail(sentence(&shown(&error.to_string()))), cx);
                }
            }
        };
        if !self.read_variant(&who.of, then, cx) {
            self.compare_as(who, None, cx);
        }
    }

    /// The model that is shown becomes its own guest, as it is now. Nothing reads it, and nothing that
    /// is said of the disk, of the variants or of the sizes reaches it: it is asked for nothing.
    fn freeze(&mut self, cx: &mut Context<Self>) {
        self.guests.turn += 1;
        self.guests.asked = None;
        if let Some(loader) = &self.guests.loader {
            loader.leave();
        }
        self.guests.frozen_in = Some(self.tabs.shown());
        self.view.update(cx, |view, cx| view.freeze_guest(cx));
    }

    /// A tab was closed: the model as it was in it goes too.
    pub(super) fn guest_tab_closed(&mut self, tab: Id, cx: &mut Context<Self>) {
        if self.guests.frozen_in.take_if(|it| *it == tab).is_some() {
            self.view.update(cx, |view, cx| view.end_comparing(cx));
        }
    }

    fn compare_as(&mut self, who: &Who, read: Option<Variant>, cx: &mut Context<Self>) {
        let Some(folder) = self.folder() else { return };
        let root = folder.root();
        let path = root.join(who.of.file.as_ref());
        // Not the one of a variant, which has another name.
        let row = self.rows.find(&path).cloned();
        let row = row.unwrap_or_else(|| Row::of(root, path));
        if self.guests.loader.is_none() {
            match self.loader.beside() {
                Ok(loader) => self.guests.loader = Some(loader),
                Err(error) => {
                    let failure = Toast::failure(format!("{} is not compared", row.name));
                    return toast(failure.detail(sentence(&error.to_string())), cx);
                }
            }
        }
        let (wears, changes) = self.worn_by(who, read.as_ref(), cx);
        let trials = &self.view.read(cx).trials;
        let asked = Asked {
            path: row.place.path.clone(),
            who: who.clone(),
            name: row.name.clone(),
            changes: Arc::new(changes.clone()),
            kept: (read.map(Arc::new)).or_else(|| trials.variants.get(&who.of).cloned()),
        };
        self.guests.asked = Some(asked);
        self.guests.frozen_in = None;
        let guest = Guest::new(who, row.name, wears, changes);
        self.view
            .update(cx, |view, cx| view.expect_guest(guest, cx));
        self.ask_guest(cx);
    }

    /// Asks for the guest, with its own settings when it is a script.
    fn ask_guest(&self, cx: &App) {
        let (Some(folder), Some(asked), Some(loader)) =
            (self.folder(), &self.guests.asked, &self.guests.loader)
        else {
            return;
        };
        let with = match is_script(&asked.path) {
            true => With {
                kept: asked.changes.choices().clone(),
                placed: asked.changes.placed().clone(),
                detail: Detail::Fine,
                typed: self.view.read(cx).typed(),
            },
            false => With::default(),
        };
        loader.ask_again(folder, &asked.path, &with);
    }

    /// Something changed on the disk: the guest is read again if it is of it. Its variant may have
    /// been kept again, which is the one thing here that changes what it wears.
    pub(super) fn look_at_guest(&mut self, cx: &mut Context<Self>) {
        let Some(asked) = &self.guests.asked else {
            return;
        };
        let then =
            |library: &mut Self, read: Result<Variant, VariantError>, cx: &mut Context<Self>| {
                // One that went, or that is not understood any more, stays as it was.
                library.guest_kept_again(read.ok(), cx);
            };
        if !self.read_variant(&asked.who.of, then, cx) {
            self.guest_kept_again(None, cx);
        }
    }

    fn guest_kept_again(&mut self, read: Option<Variant>, cx: &mut Context<Self>) {
        let Some(asked) = &self.guests.asked else {
            return;
        };
        let who = asked.who.clone();
        let known = || self.view.read(cx).trials.variants.get(&who.of).cloned();
        let now = read.clone().map(Arc::new).or_else(known);
        let is_other = |now: &Arc<Variant>| {
            let before = asked.kept.as_ref();
            before.is_none_or(|before| before.changes != now.changes)
        };
        if let Some(now) = now.filter(is_other) {
            let (_, changes) = self.worn_by(&who, read.as_ref(), cx);
            if let Some(asked) = &mut self.guests.asked {
                asked.changes = Arc::new(changes);
                asked.kept = Some(now);
            }
        }
        self.ask_guest(cx);
    }

    /// The loader of the guest may have an answer.
    pub(super) fn guest_answered(&mut self, cx: &mut Context<Self>) {
        let answer = self.guests.loader.as_ref().and_then(Loader::take);
        let (Some(answer), Some(asked)) = (answer, &self.guests.asked) else {
            return;
        };
        let (name, file) = (asked.name.clone(), asked.who.of.file.clone());
        let why = match answer {
            Ok(loaded) if loaded.prepared.bounds.is_some() => {
                let model = Model::of(name, file, loaded);
                let changes = asked.changes.clone();
                return self
                    .view
                    .update(cx, |view, cx| view.guest_read(model, changes, cx));
            }
            Ok(_) => "There is nothing to see in it.".to_owned(),
            Err(Unread::Untrusted(_)) => "The scripts of its project are not run.".to_owned(),
            Err(error) => sentence(&shown(&error.to_string())),
        };
        let said = why.clone().into();
        let is_seen = self
            .view
            .update(cx, |view, cx| view.guest_refused(said, cx));
        if !is_seen {
            let failure = Toast::failure(format!("{name} is not compared"));
            toast(failure.detail(why), cx);
            self.view.update(cx, |view, cx| view.end_comparing(cx));
        }
    }

    /// Says to the view whether the model may be compared, and with what as long as it is asked.
    pub(super) fn offer_guests(&mut self, cx: &mut Context<Self>) {
        let can_be = self.can_compare(cx);
        let is_listed = self.view.read(cx).guesting.is_listed();
        let offers = is_listed.then(|| self.guests_offered(cx));
        self.view.update(cx, |view, _| {
            view.guesting.can_be = can_be;
            if let Some(offers) = offers {
                view.guesting.offers = offers;
            }
        });
    }

    /// It can always be compared with itself as it is now.
    fn can_compare(&self, cx: &App) -> bool {
        self.view.read(cx).shown().is_some()
    }

    /// Itself as it is now, then itself and its variants, the last models that were looked at, then
    /// those of the list. The files that are apart come after all the models.
    fn guests_offered(&self, cx: &App) -> Vec<Offer> {
        let view = self.view.read(cx);
        let Some(file) = view.shown().map(|shown| shown.file.clone()) else {
            return Vec::new();
        };
        let trials = &view.trials;
        let worn = trials.variants.worn(&file);
        let variants = trials.variants.list(&file).iter();
        let own = [Of::opened(&file)].into_iter();
        let own = own.chain(variants.map(|variant| Of::on(&file, variant)));
        let changes = trials.of(&worn).cloned().unwrap_or_default();
        let now = Offer {
            who: Who {
                of: worn.clone(),
                is_as_kept: false,
                is_now: true,
            },
            name: NOW.into(),
            line: None,
            picture: self.varying.picture(&worn, &changes),
        };
        let own = own.filter_map(|of| {
            let is_worn = of == worn;
            // What is seen now is only of use beside what it was before the trial.
            if is_worn && !trials.is_unkept(&of) {
                return None;
            }
            let who = Who {
                of,
                is_as_kept: is_worn,
                is_now: false,
            };
            let (name, changes) = self.worn_by(&who, None, cx);
            let picture = self.varying.picture(&who.of, &changes);
            Some(Offer {
                who,
                name,
                line: None,
                picture,
            })
        });
        let mut offers: Vec<Offer> = [now].into_iter().chain(own).collect();
        let (rows, last) = (&self.rows, &self.guests.last);
        let near = move || {
            let listed = (0..rows.len()).filter_map(move |index| rows.get(index));
            last.iter().chain(listed)
        };
        if !self.rows.are_apart() {
            self.offer(&mut offers, near(), &file, MOST, cx);
            return offers;
        }
        let kept = self.rows.files().take(FILES).count();
        let models = near().filter(|row| row.is_script());
        let models = models.chain(self.rows.scripts());
        self.offer(&mut offers, models, &file, MOST - kept, cx);
        let files = near().filter(|row| !row.is_script());
        self.offer(&mut offers, files.chain(self.rows.files()), &file, MOST, cx);
        offers
    }

    /// Adds these to what is offered, each once, until there are so many. Not what is of `file`, the
    /// model that is shown.
    fn offer<'a>(
        &self,
        offers: &mut Vec<Offer>,
        rows: impl Iterator<Item = &'a Row>,
        file: &str,
        most: usize,
        cx: &App,
    ) {
        for row in rows {
            if offers.len() >= most {
                break;
            }
            let Some(of) = self.of_row(row, cx) else {
                continue;
            };
            let is_given = offers.iter().any(|offer| offer.who.of == of);
            if !row.is_lost && *of.file != *file && !is_given {
                offers.push(self.offer_of(row, &of, cx));
            }
        }
    }

    /// A model of the list, under its name, or one of its variants, under both.
    fn offer_of(&self, row: &Row, of: &Of, cx: &App) -> Offer {
        let path = &row.place.path;
        let trials = &self.view.read(cx).trials;
        let (name, line, picture) = match &row.place.variant {
            Some(file) => {
                let model = self.rows.find(path).map(|model| model.name.clone());
                let picture = match self.varying.shots.look(&(path.clone(), file.clone())) {
                    Shown::Picture(picture, _) => Some(picture),
                    _ => None,
                };
                (model, Some(row.name.clone()), picture)
            }
            None => {
                let variant = trials.variants.get(of);
                let variant = variant.map(|variant| shown(&variant.name).into());
                let line = variant.or_else(|| row.folder.clone());
                let picture = self.pictures.as_ref().and_then(|it| it.there(path));
                (Some(row.name.clone()), line, picture)
            }
        };
        // The list has no titles: each file says that it is one.
        let line = match self.rows.are_apart() && !row.is_script() {
            true => {
                let file = format!("File · {}", row.format);
                Some(
                    line.map_or(file.clone(), |line| format!("{file} · {line}"))
                        .into(),
                )
            }
            false => line,
        };
        Offer {
            who: Who {
                of: of.clone(),
                is_as_kept: false,
                is_now: false,
            },
            name: name.unwrap_or_else(|| row.name.clone()),
            line,
            picture,
        }
    }
}
