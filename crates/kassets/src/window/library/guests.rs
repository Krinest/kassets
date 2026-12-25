//! What the model that is worked on is compared with: another model of the folder, one of its
//! variants, or the model itself without what is tried on it. It is read here, away from the window
//! and after what is looked at, and nothing of it is written.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_design_system::{Toast, toast};
use gpui_kit::{App, Context, SharedString};
use kassets_core::changes::Changes;
use kassets_core::scripts::is_script;
use kassets_core::solids::Detail;
use kassets_core::variants::Variant;
use kassets_render::{Loader, Unread, With};

use super::Library;
use crate::output::shown;
use crate::window::choice::How;
use crate::window::rows::Row;
use crate::window::said::{Model, sentence};
use crate::window::variants::{NOT_KEPT, Of, as_was};
use crate::window::view::{Ask, Guest, Offer, Who};

/// How many of the last models that were looked at are offered.
const LAST: usize = 5;
/// Every line of the list is laid out at each image while it is open: some dozens of them at most.
const MOST: usize = 60;

#[derive(Default)]
pub struct Guests {
    /// Made with the first comparison.
    loader: Option<Loader>,
    asked: Option<Asked>,
    /// The models that were looked at, the last one first.
    last: Vec<Row>,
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
        self.last.clear();
        if let Some(loader) = &self.loader {
            loader.leave();
        }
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
                if let Some(loader) = &self.guests.loader {
                    loader.leave();
                }
            }
        }
        cx.notify();
    }

    /// Two models that are chosen are compared. Otherwise the comparison ends, or the list opens.
    fn compare_by_key(&mut self, cx: &mut Context<Self>) {
        if let Some((first, second)) = self.two_chosen() {
            self.choose(first, How::Alone, cx);
            if let Some(file) = self.file_of(&second.place.path) {
                let of = self.view.read(cx).trials.variants.worn(&file);
                let who = Who {
                    of,
                    is_as_kept: false,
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
    fn two_chosen(&self) -> Option<(usize, Row)> {
        if !self.tabs.is_library() || self.rows.count_chosen() != 2 {
            return None;
        }
        let all = (0..self.rows.len()).filter_map(|index| Some((index, self.rows.get(index)?)));
        let mut chosen = all.filter(|(_, row)| self.rows.is_chosen(row));
        let (first, _) = chosen.next()?;
        let (_, second) = chosen.next()?;
        Some((first, second.clone()))
    }

    /// What it wears, and its changes: as it was kept, or with what is tried on it.
    fn worn_by(&self, who: &Who, cx: &App) -> (SharedString, Changes) {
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

    pub(super) fn compare_with(&mut self, who: &Who, cx: &mut Context<Self>) {
        let Some(folder) = self.folder() else { return };
        let root = folder.root();
        let made = || Row::of(root, root.join(who.of.file.as_ref()));
        let row = self.row_of(&who.of.file).unwrap_or_else(made);
        if self.guests.loader.is_none() {
            match self.loader.beside() {
                Ok(loader) => self.guests.loader = Some(loader),
                Err(error) => {
                    let failure = Toast::failure(format!("{} is not compared", row.name));
                    return toast(failure.detail(sentence(&error.to_string())), cx);
                }
            }
        }
        let (wears, changes) = self.worn_by(who, cx);
        let trials = &self.view.read(cx).trials;
        let asked = Asked {
            path: row.place.path.clone(),
            who: who.clone(),
            name: row.name.clone(),
            changes: Arc::new(changes.clone()),
            kept: trials.variants.get(&who.of).cloned(),
        };
        self.guests.asked = Some(asked);
        let guest = Guest::new(who, row.name, wears, changes);
        self.view
            .update(cx, |view, cx| view.expect_guest(guest, cx));
        self.ask_guest(cx);
    }

    /// The model of a file, as the window writes it.
    fn row_of(&self, file: &SharedString) -> Option<Row> {
        let is_it = |row: &&Row| self.file_of(&row.place.path).as_ref() == Some(file);
        let last = self.guests.last.iter().find(is_it);
        let listed = || {
            let mut all = (0..self.rows.len()).filter_map(|index| self.rows.get(index));
            all.find(is_it)
        };
        last.or_else(listed).cloned()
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
        let who = asked.who.clone();
        let now = self.view.read(cx).trials.variants.get(&who.of).cloned();
        let is_other = |now: &Arc<Variant>| {
            let before = asked.kept.as_ref();
            before.is_none_or(|before| before.changes != now.changes)
        };
        if let Some(now) = now.filter(is_other) {
            let (_, changes) = self.worn_by(&who, cx);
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

    fn can_compare(&self, cx: &App) -> bool {
        let view = self.view.read(cx);
        let Some(shown) = view.shown() else {
            return false;
        };
        let trials = &view.trials;
        self.rows.len() > 1
            || self.guests.last.len() > 1
            || !trials.variants.list(&shown.file).is_empty()
            || trials.is_unkept(&trials.variants.worn(&shown.file))
    }

    /// Itself and its variants, the last models that were looked at, then those of the list.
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
        let own = own.filter_map(|of| {
            let is_worn = of == worn;
            // What is seen now is only of use beside what it was before the trial.
            if is_worn && !trials.is_unkept(&of) {
                return None;
            }
            let who = Who {
                of,
                is_as_kept: is_worn,
            };
            let (name, changes) = self.worn_by(&who, cx);
            let picture = self.varying.picture(&who.of, &changes);
            Some(Offer {
                who,
                name,
                line: None,
                picture,
            })
        });
        let mut offers: Vec<Offer> = own.collect();
        let listed = (0..self.rows.len()).filter_map(|index| self.rows.get(index));
        let mut given = vec![file];
        for row in self.guests.last.iter().chain(listed) {
            if offers.len() >= MOST {
                break;
            }
            let Some(file) = self.file_of(&row.place.path) else {
                continue;
            };
            if row.is_lost || given.contains(&file) {
                continue;
            }
            let of = trials.variants.worn(&file);
            let variant = trials.variants.get(&of);
            let variant = variant.map(|variant| shown(&variant.name).into());
            let pictures = self.pictures.as_ref();
            offers.push(Offer {
                who: Who {
                    of,
                    is_as_kept: false,
                },
                name: row.name.clone(),
                line: variant.or_else(|| row.folder.clone()),
                picture: pictures.and_then(|it| it.there(&row.place.path)),
            });
            given.push(file);
        }
        offers
    }
}
