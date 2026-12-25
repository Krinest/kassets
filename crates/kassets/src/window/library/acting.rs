//! What is done to a variant that is kept: another name, a copy, or its end. It is asked for from the
//! list over the view, from the library and by their keys, and all of it can be taken back. The files
//! are only written by the core, which refuses what something else has changed since.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_design_system::{Icon, Menu, Rename, Toast, TreeRow, toast};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Entity, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Pixels, Point, SharedString, StatefulInteractiveElement, Styled, Window, div,
};
use kassets_core::Folder;
use kassets_core::changes::Changes;
use kassets_core::variants::{
    Deleted, Variant, VariantError, Variants, folded, name_of as as_name,
};

use super::Library;
use super::filing::DONE;
use super::variants::Done;
use super::written::{Disk, Place};
use crate::output::{message_line, shown};
use crate::window::rows::Row;
use crate::window::said::sentence;
use crate::window::trials::{Moved, TakenOut};
use crate::window::variants::Of;

/// The toast of what could not be done.
const REFUSED: &str = "variant-not-changed";

/// A variant, and the path of its model.
#[derive(Clone, PartialEq)]
pub struct On {
    pub model: PathBuf,
    pub of: Of,
}

/// The name of a variant that is being typed.
pub struct Naming {
    pub on: On,
    name: SharedString,
    /// In its row of the library, and not over the view.
    pub is_row: bool,
}

#[derive(Clone)]
pub enum Act {
    Rename(SharedString),
    Duplicate,
    Delete,
}

/// What the disk did.
enum Written {
    Renamed {
        before: Arc<Variant>,
        now: Arc<Variant>,
    },
    Copied {
        copy: Arc<Variant>,
    },
    Deleted {
        variant: Arc<Variant>,
        deleted: Arc<Deleted>,
        /// What was tried on it goes with it.
        tried: Option<Tried>,
    },
}

/// A trial that was taken away from the disk.
struct Tried {
    changes: Changes,
    moved: Option<Moved>,
}

/// What can be taken back.
pub struct Acted {
    on: On,
    what: What,
    /// How many times something was tried before: what was done last is taken back first.
    pub after: u64,
}

enum What {
    Renamed {
        before: Arc<Variant>,
        now: Arc<Variant>,
    },
    Copied(Arc<Variant>),
    Deleted {
        name: String,
        deleted: Arc<Deleted>,
        /// What was tried on it. None when its model was not looked at.
        out: Option<Box<TakenOut>>,
        /// The same, as it was on the disk.
        tried: Option<Tried>,
        is_tried: bool,
        /// The library was on it.
        was_chosen: bool,
    },
}

impl Act {
    /// For the background. `known` is the variant as the window read it.
    fn write(
        &self,
        folder: &Folder,
        file: &str,
        known: Option<Arc<Variant>>,
    ) -> Result<Written, VariantError> {
        let variants = Variants::of(folder)?;
        let variant = match known {
            Some(known) => known,
            None => Arc::new(variants.open(file)?),
        };
        Ok(match self {
            Self::Rename(name) => Written::Renamed {
                now: Arc::new(variants.rename(&variant, name)?),
                before: variant,
            },
            Self::Duplicate => {
                let name = variants.free_name(&variant)?;
                let copy = Arc::new(variants.duplicate(&variant, &name)?);
                Written::Copied { copy }
            }
            Self::Delete => Written::Deleted {
                deleted: Arc::new(variants.delete(&variant)?),
                variant,
                tried: None,
            },
        })
    }

    fn refused(&self) -> &'static str {
        match self {
            Self::Rename(_) => "renamed",
            Self::Duplicate => "duplicated",
            Self::Delete => "deleted",
        }
    }
}

impl What {
    /// For the background. The variant that is there again, if there is one.
    fn take_back(&self, folder: &Folder) -> Result<Option<Variant>, VariantError> {
        let variants = Variants::of(folder)?;
        match self {
            Self::Renamed { before, now } => variants.take_back_kept(now, Some(before), &[])?,
            Self::Copied(copy) => variants.take_back_kept(copy, None, &[])?,
            Self::Deleted { deleted, .. } => return variants.put_back(deleted).map(Some),
        }
        Ok(None)
    }
}

impl Tried {
    /// For the background. None when nothing is tried there.
    fn take(disk: &Disk, place: Place) -> Option<Self> {
        let read = disk.read(&place).ok()?;
        if read.changes == place.as_kept() {
            return None;
        }
        disk.throw(place);
        Some(Self {
            changes: read.changes,
            moved: read.moved,
        })
    }
}

fn place_on(folder: Folder, model: PathBuf, variant: &Arc<Variant>) -> Place {
    Place {
        folder,
        model,
        variant: Some(variant.clone()),
    }
}

impl Library {
    /// The variant that the library is on, when it is in the list.
    fn chosen_variant(&self) -> Option<On> {
        let place = self.rows.chosen().filter(|it| it.variant.is_some())?;
        self.rows.chosen_index()?;
        if self.rows.count_chosen() > 1 || !self.tabs.is_library() {
            return None;
        }
        Some(On {
            model: place.path.clone(),
            of: Of {
                file: self.file_of(&place.path)?,
                variant: place.variant.clone(),
            },
        })
    }

    /// A key while the keyboard is on the list of the library. Whether it was for the variant.
    pub(super) fn chosen_variant_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(on) = self.chosen_variant() else {
            return false;
        };
        let pressed = &event.keystroke;
        let held = pressed.modifiers;
        if pressed.key == "menu" && !held.modified() || pressed.key == "f10" && held.shift {
            if let Some(row) = self.list.chosen_at {
                self.open_variant_menu(on, row.bottom_left(), window, cx);
            }
            return true;
        }
        self.variant_key(on, true, event, window, cx)
    }

    /// The same in the list over the view, on the row that is pointed at or on what is worn.
    pub(super) fn key_in_list(
        &mut self,
        model: PathBuf,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(file) = self.file_of(&model) else {
            return;
        };
        let worn = || self.view.read(cx).trials.variants.worn(&file);
        let pointed = self.varying.pointed.clone();
        let of = pointed.filter(|it| it.file == file).unwrap_or_else(worn);
        if self.varying.naming.is_none()
            && of.variant.is_some()
            && self.variant_key(On { model, of }, false, event, window, cx)
        {
            cx.stop_propagation();
        }
    }

    fn variant_key(
        &mut self,
        on: On,
        is_row: bool,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let held = event.keystroke.modifiers;
        let is_control = held.control && !(held.shift || held.alt || held.platform);
        match event.keystroke.key.as_str() {
            "f2" if !held.modified() => self.ask_name(on, is_row, window, cx),
            "delete" if !held.modified() => self.act(on, Act::Delete, cx),
            "d" if is_control => self.act(on, Act::Duplicate, cx),
            _ => return false,
        }
        true
    }

    /// What a variant offers, in a row of the library or of the list over the view.
    pub(super) fn variant_menu(on: &On, is_row: bool, cx: &mut Context<Self>) -> Entity<Menu> {
        let library = cx.weak_entity();
        let pick = |act: fn(&mut Self, On, bool, &mut Window, &mut Context<Self>)| {
            let (library, on) = (library.clone(), on.clone());
            move |window: &mut Window, cx: &mut App| {
                // The window may be closed.
                let _ = library.update(cx, |library, cx| {
                    act(library, on.clone(), is_row, window, cx);
                });
            }
        };
        let file = on.of.variant.clone().unwrap_or_default();
        let open = pick(|library, _, _, window, cx| library.open_chosen(window, cx));
        let rename = pick(|library, on, is_row, window, cx| {
            library.ask_name(on, is_row, window, cx);
        });
        let copy = pick(|library, on, _, _, cx| library.act(on, Act::Duplicate, cx));
        let delete = pick(|library, on, _, _, cx| library.act(on, Act::Delete, cx));
        cx.new(|cx| {
            let menu = Menu::new(format!("variant-{file}-more"), "Variant", cx).context();
            let menu = match is_row {
                true => {
                    let glyph = Some(Icon::Lucide("box"));
                    menu.entry("of-variant-open", "Open in a tab", glyph, open)
                }
                false => menu,
            };
            menu.entry("of-variant-rename", "Rename", Some(Icon::Edit), rename)
                .entry("of-variant-copy", "Duplicate", Some(Icon::Copy), copy)
                .danger("of-variant-delete", "Delete", delete)
        })
    }

    /// Opens the menu of the variant that the library is on.
    pub(super) fn menu_of_chosen(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(on) = self.chosen_variant() {
            self.open_variant_menu(on, at, window, cx);
        }
    }

    fn open_variant_menu(
        &mut self,
        on: On,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let menu = Self::variant_menu(&on, true, cx);
        menu.update(cx, |menu, cx| menu.open_at(Some(at), window, cx));
        self.varying.menu = Some(menu);
        cx.notify();
    }

    /// The name of a variant becomes a field, in its row or over the view.
    fn ask_name(&mut self, on: On, is_row: bool, window: &mut Window, cx: &mut Context<Self>) {
        let file = on.of.variant.as_ref();
        let named = self.varying.named(&on.model, file);
        let known = self.view.read(cx).trials.variants.get(&on.of);
        let name = known.map(|it| it.name.clone().into()).or(named);
        let Some(name) = name else { return };
        let naming = Naming { on, name, is_row };
        if is_row {
            // What the field gives the keyboard back to.
            window.focus(&self.list.focus, cx);
            self.varying.naming = Some(naming);
            return cx.notify();
        }
        // The list closes first, and gives the keyboard back. It says so to the library.
        let toggle = self.varying.toggle.borrow_mut().take();
        let library = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            if let Some((true, toggle)) = toggle {
                toggle.call(window, cx);
            }
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                library.varying.naming = Some(naming);
                cx.notify();
            });
        });
    }

    /// The field of the name that is typed.
    pub(super) fn naming_field(&self, id: String, cx: &mut Context<Self>) -> Option<AnyElement> {
        let naming = self.varying.naming.as_ref()?;
        let (on, [leaving, keeping]) = (naming.on.clone(), [(); 2].map(|()| cx.weak_entity()));
        let rename = Rename::new(
            true,
            move |is_typed, _, cx| {
                if !is_typed {
                    // The window may be closed.
                    let _ = leaving.update(cx, |library, cx| {
                        library.varying.naming = None;
                        cx.notify();
                    });
                }
            },
            move |name, _, cx| {
                let kept = keeping.update(cx, |library, cx| library.rename_variant(&on, &name, cx));
                kept.unwrap_or(Ok(()))
            },
        );
        let around = SharedString::from(format!("{id}-around"));
        let field = TreeRow::new(id, naming.name.clone()).rename(rename);
        // Its clicks are not for the row it is in.
        let around = div().id(around).w_full().child(field);
        let around = around.on_click(|_, _, cx| cx.stop_propagation());
        Some(around.into_any_element())
    }

    /// The name that was typed. Why it cannot be this one, if it cannot.
    fn rename_variant(
        &mut self,
        on: &On,
        name: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), SharedString> {
        let refused = |why: &VariantError| Err(sentence(&why.to_string()).into());
        let Some(name) = as_name(name) else {
            return refused(&VariantError::NotAName);
        };
        let trials = &self.view.read(cx).trials;
        let known = trials.variants.named(&on.of.file, &name);
        let known = known.map(|it| (it.file.clone().into(), it.name.clone().into()));
        let index = self.varying.index();
        let mut listed = index.iter().filter_map(|index| index.get(&on.model));
        let listed = listed.next().into_iter().flatten();
        let mut listed = listed.map(|it| (it.file.clone(), it.name.clone()));
        let same = listed.find(|(_, other)| folded(other) == folded(&name));
        let taken: Option<(SharedString, SharedString)> = known.or(same);
        if let Some((_, other)) = taken.filter(|(file, _)| Some(file) != on.of.variant.as_ref()) {
            return refused(&VariantError::Taken(shown(&other)));
        }
        if self.varying.is_busy || self.kept.is_saving {
            return Err("Something else is being written.".into());
        }
        self.act(on.clone(), Act::Rename(name.into()), cx);
        Ok(())
    }

    /// Does it on the disk, then here.
    pub(super) fn act(&mut self, on: On, act: Act, cx: &mut Context<Self>) {
        let (Some(folder), Some(file)) = (self.folder().cloned(), on.of.variant.clone()) else {
            return;
        };
        if self.kept.is_saving || !self.varying.begin() {
            return;
        }
        self.view.update(cx, |view, _| view.trials.finish());
        self.keep_trials(cx);
        let known = self.view.read(cx).trials.variants.get(&on.of).cloned();
        let named = self.varying.named(&on.model, Some(&file));
        let name = known.as_ref().map(|it| it.name.clone().into()).or(named);
        // What is tried on it is on the disk before it goes.
        let is_end = matches!(act, Act::Delete);
        let disk = self.back.disk().filter(|_| is_end);
        self.varying.leaving = is_end.then(|| on.of.clone());
        let round = self.varying.round();
        cx.spawn(async move |library, cx| {
            let (asked, model) = (act.clone(), on.model.clone());
            let done = cx.background_spawn(async move {
                let mut trials = disk.as_ref().map(|disk| disk.write()).unwrap_or_default();
                let mut done = asked.write(&folder, &file, known);
                // It would be tried on the model, as when something else takes the variant away.
                if let Some(disk) = &disk
                    && let Ok(Written::Deleted { variant, tried, .. }) = &mut done
                {
                    let place = place_on(folder, model, variant);
                    *tried = Tried::take(disk, place);
                    trials.extend(disk.write());
                }
                (trials, done)
            });
            let (trials, done) = done.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() != round {
                    return;
                }
                library.varying.end();
                library.trials_written(trials, cx);
                match done {
                    Ok(done) => library.acted(on, done, cx),
                    Err(why) => library.not_acted(&name.unwrap_or_default(), &act, &why, cx),
                }
                library.varying.leaving = None;
            });
        })
        .detach();
    }

    fn acted(&mut self, on: On, done: Written, cx: &mut Context<Self>) {
        let is_here = self.is_loaded(&on.of, cx);
        let file = on.of.file.clone();
        let (title, detail, what) = match done {
            Written::Renamed { before, now } => {
                let title = format!("{} is now {}", shown(&before.name), shown(&now.name));
                self.variant_is(&file, &now, is_here, cx);
                (title, None, What::Renamed { before, now })
            }
            Written::Copied { copy } => {
                self.variant_is(&file, &copy, is_here, cx);
                if is_here {
                    self.wear(&Of::on(&file, &copy), cx);
                }
                let title = format!("{} kept", shown(&copy.name));
                (title, Some(copy.path()), What::Copied(copy))
            }
            Written::Deleted {
                variant,
                deleted,
                tried,
            } => {
                self.varying.has_no_more(&variant);
                let gone = on.of.variant.as_deref();
                let is_tried = self.kept.is_tried_on(&on.model, gone);
                self.kept.mark(&on.model, gone, false);
                let out = is_here.then(|| {
                    self.view.update(cx, |view, cx| {
                        cx.notify();
                        Box::new(view.trials.take_out(&on.of))
                    })
                });
                let chosen = self.rows.chosen();
                let was_chosen =
                    chosen.is_some_and(|it| it.path == on.model && it.variant == on.of.variant);
                let title = format!("{} deleted", shown(&variant.name));
                let what = What::Deleted {
                    name: variant.name.clone(),
                    deleted,
                    out,
                    tried,
                    is_tried,
                    was_chosen,
                };
                (title, None, what)
            }
        };
        let after = self.varying.tries;
        let acted = Acted { on, what, after };
        self.varying.steps.push(Done::Acted(Box::new(acted)));
        self.say_last(cx);
        toast::withdraw(REFUSED, cx);
        let library = cx.weak_entity();
        let said = Toast::success(title).action("Undo", move |_, cx: &mut App| {
            // The window may be closed.
            let _ = library.update(cx, Self::undo);
        });
        let said = match detail {
            Some(detail) => said.detail(shown(&detail)),
            None => said,
        };
        toast(said.keyed(DONE), cx);
        self.variants_moved(&file, is_here, cx);
    }

    /// Whether the window has read this variant.
    fn is_loaded(&self, of: &Of, cx: &App) -> bool {
        self.view.read(cx).trials.variants.get(of).is_some()
    }

    fn wear(&mut self, of: &Of, cx: &mut Context<Self>) {
        self.view.update(cx, |view, cx| {
            view.trials.wear(of);
            cx.notify();
        });
    }

    /// This is what a variant is now, or a new one.
    fn variant_is(
        &mut self,
        file: &SharedString,
        variant: &Arc<Variant>,
        is_here: bool,
        cx: &mut Context<Self>,
    ) {
        self.varying.now_has(variant);
        if is_here {
            self.view.update(cx, |view, cx| {
                view.trials.put_variant(file, variant.clone());
                cx.notify();
            });
        }
    }

    /// The variants of a model are others, and the window has written it.
    fn variants_moved(&mut self, file: &SharedString, is_here: bool, cx: &mut Context<Self>) {
        self.varying.writes += 1;
        self.list_variants(cx);
        if !is_here && self.kept.row(file).is_some() {
            // It is on its way, as it was before.
            self.variants_again(cx);
        }
        self.draw_again(file, cx);
        self.count_exports(cx);
        cx.notify();
    }

    fn not_acted(&mut self, name: &str, act: &Act, why: &VariantError, cx: &mut Context<Self>) {
        let done = act.refused();
        message_line(
            "warning",
            None,
            None,
            &format!("a variant is not {done}: {why}"),
        );
        let detail = match why {
            VariantError::Changed => "Something else has changed it since.".to_owned(),
            VariantError::NotThere => "It is not there any more.".to_owned(),
            why => sentence(&why.to_string()),
        };
        if matches!(why, VariantError::Changed | VariantError::NotThere) {
            self.variants_again(cx);
        }
        let failure = Toast::failure(format!("{} was not {done}", shown(name)));
        toast(failure.detail(detail).keyed(REFUSED), cx);
    }

    /// Another name, a copy or an end is taken back.
    pub(super) fn take_act_back(&mut self, last: Box<Acted>, cx: &mut Context<Self>) {
        self.view.update(cx, |view, _| view.trials.finish());
        self.keep_trials(cx);
        if let What::Copied(copy) = &last.what
            && self.kept.is_tried_on(&last.on.model, Some(&copy.file))
        {
            let name = shown(&copy.name);
            let why = format!("Something is tried on {name} since. Take it back first.");
            toast(Toast::notice("Nothing was undone").detail(why), cx);
            return self.varying.steps.push(Done::Acted(last));
        }
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        if !self.varying.begin() {
            return self.varying.steps.push(Done::Acted(last));
        }
        toast::withdraw(DONE, cx);
        let round = self.varying.round();
        cx.spawn(async move |library, cx| {
            let done = cx.background_spawn(async move {
                let done = last.what.take_back(&folder);
                (last, done)
            });
            let (last, done) = done.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() != round {
                    return;
                }
                library.varying.end();
                match done {
                    Ok(variant) => library.act_taken_back(*last, variant.map(Arc::new), cx),
                    Err(why) => library.act_stays(last, &why, cx),
                }
                library.say_last(cx);
            });
        })
        .detach();
    }

    fn act_taken_back(&mut self, last: Acted, back: Option<Arc<Variant>>, cx: &mut Context<Self>) {
        let Acted { on, what, .. } = last;
        let file = on.of.file.clone();
        let mut is_here = self.is_loaded(&on.of, cx);
        let mut chosen = false;
        let said = match what {
            What::Renamed { before, now } => {
                self.variant_is(&file, &before, is_here, cx);
                format!("{} is {} again", shown(&now.name), shown(&before.name))
            }
            What::Copied(copy) => {
                self.varying.has_no_more(&copy);
                let of = Of::on(&file, &copy);
                if self.is_loaded(&of, cx) {
                    self.view.update(cx, |view, cx| {
                        if view.trials.take_out(&of).is_worn {
                            view.trials.wear(&on.of);
                        }
                        cx.notify();
                    });
                }
                format!("{} is taken back", shown(&copy.name))
            }
            What::Deleted {
                name,
                out,
                tried,
                is_tried,
                was_chosen,
                ..
            } => {
                let Some(variant) = back else { return };
                if let (Some(tried), Some(disk), Some(folder)) =
                    (tried, self.back.disk(), self.folder().cloned())
                {
                    let place = place_on(folder, on.model.clone(), &variant);
                    disk.give_on(place, tried.changes, tried.moved);
                    self.write_trials_soon(cx);
                }
                self.varying.now_has(&variant);
                self.kept
                    .mark(&on.model, on.of.variant.as_deref(), is_tried);
                // What the window never read of its trial is on the disk still.
                let out = out.filter(|out| out.has_trial() || !is_tried);
                is_here = out.is_some();
                if let Some(out) = out {
                    self.view.update(cx, |view, cx| {
                        view.trials.put_in(&file, variant, *out);
                        cx.notify();
                    });
                }
                chosen = was_chosen;
                format!("{} is there again", shown(&name))
            }
        };
        self.variants_moved(&file, is_here, cx);
        if chosen {
            self.choose_variant(&on, cx);
        }
        let worn = self.view.read(cx).trials.worn();
        if worn.is_none_or(|worn| worn.file != file) {
            // Nothing else tells it.
            toast(Toast::notice(said).keyed(DONE), cx);
        }
    }

    fn act_stays(&mut self, last: Box<Acted>, why: &VariantError, cx: &mut Context<Self>) {
        let is_other = matches!(why, VariantError::Changed | VariantError::NotThere);
        let detail = match &last.what {
            What::Deleted { .. } if is_other => "Another file has taken its place.".to_owned(),
            _ if is_other => "It was changed elsewhere since.".to_owned(),
            _ => sentence(&why.to_string()),
        };
        // The disk may allow it later, and what was deleted is only here.
        if !is_other || matches!(last.what, What::Deleted { .. }) {
            self.varying.steps.push(Done::Acted(last));
        }
        toast(Toast::notice("Nothing was undone").detail(detail), cx);
    }

    /// The library is on this variant, which its model wears already.
    fn choose_variant(&mut self, on: &On, cx: &mut Context<Self>) {
        let place = Row::of(Path::new(""), on.model.clone()).place;
        let place = place.wearing(on.of.variant.clone());
        if self.rows.choose_place(&place) {
            self.varying.on = Some(place);
            self.list.bring_chosen();
            cx.notify();
        }
    }

    /// The library is on the model of the variant it was on: the variants are not in the list that comes.
    /// The model wears it still.
    pub(super) fn leave_the_variant(&mut self) {
        if self.rows.chosen().is_none_or(|it| it.variant.is_none()) {
            return;
        }
        let model = self.rows.chosen_row().map(|row| row.place.clone());
        if model.is_some_and(|model| self.rows.choose_place(&model)) {
            self.varying.on = self.rows.chosen().cloned();
        }
    }

    /// What is chosen in the library is worn. Whether that is all there is to do: its model is the one
    /// that is shown.
    pub(super) fn wear_chosen(&mut self, cx: &mut Context<Self>) -> bool {
        let chosen = self.rows.chosen().cloned();
        let before = std::mem::replace(&mut self.varying.on, chosen.clone());
        self.varying.to_wear = None;
        self.varying.opens = None;
        let Some(chosen) = chosen else { return false };
        let was_worn = before.is_some_and(|it| it.path == chosen.path && it.variant.is_some());
        // A model that was not left for one of its variants stays as it was last seen.
        if chosen.variant.is_none() && !was_worn {
            return false;
        }
        let Some(file) = self.file_of(&chosen.path) else {
            return false;
        };
        let of = Of {
            file,
            variant: chosen.variant,
        };
        let view = self.view.read(cx);
        let is_shown = view.shown().is_some_and(|it| it.file == of.file) && view.told().is_none();
        if of.variant.is_some() && !self.is_loaded(&of, cx) {
            self.varying.to_wear = Some(of);
            return false;
        }
        self.wear(&of, cx);
        is_shown && !self.is_awaiting()
    }

    /// The model wears another variant than the one the library is on: the library goes with it.
    pub(super) fn follow_worn(&mut self, cx: &mut Context<Self>) {
        if !self.tabs.is_library() || self.varying.to_wear.is_some() {
            return;
        }
        let Some(chosen) = self.rows.chosen().filter(|it| it.variant.is_some()) else {
            return;
        };
        let Some(file) = self.file_of(&chosen.path) else {
            return;
        };
        let of = Of {
            file,
            variant: chosen.variant.clone(),
        };
        let worn = self.view.read(cx).trials.variants.worn(&of.file);
        if worn != of && self.is_loaded(&of, cx) {
            let model = chosen.path.clone();
            self.choose_variant(&On { model, of: worn }, cx);
        }
    }
}
