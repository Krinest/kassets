//! The column at the left of the list: the objects, every model, the favourites, those whose size is
//! corrected, the variants, the checks, the categories with their counts, then the files that are no
//! models and those that have no shape, and last what an engine gets. One of them is chosen, and the list is
//! about it. The categories are changed here: they take the models that are dropped on them, go one into
//! another, and are renamed in place. What they are is said by [`Shelf`](super::shelf::Shelf), and every
//! change goes through `filing`.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_design_system::motion::{HOVER, PANEL};
use gpui_design_system::theme::radius;
use gpui_design_system::{
    Carry, CarryPlace, Icon, KeyList, Listing, Menu, Placement, Rename, TreeRow, Type, carrying,
    changed, fade, icon, meta, palette, presence, pressable, tipped,
};
use gpui_kit::{
    AnyElement, App, AppContext, Context, ElementId, Entity, FocusHandle, FontWeight,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement,
    Pixels, Point, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled,
    WeakEntity, Window, canvas, div, point, px,
};
use kassets_core::Folder;
use kassets_core::solids::grouped;

use super::filing::What;
use super::scaling::{Of, size_entry};
use super::{Library, Page, text};
use crate::output::shown;
use crate::window::rows::{Part, Rows};

/// Of the head of the column, and of the one of the list beside it.
pub const HEAD: f32 = 46.0;
/// On each side of the rows, and between those of several kinds.
const SIDE: f32 = 8.0;
const GAP: f32 = 12.0;
/// The place where a new category is made.
const PLACE: f32 = 36.0;

const NEW: &str = "New category";
const OBJECTS: &str = "Objects";
const FAVOURITES: &str = "Favourites";
const FILES: &str = "Files";
const ANIMATIONS: &str = "Animations";
const VARIANTS: &str = "Variants";
const CHECKS: &str = "Checks";
const EXPORTS: &str = "Exports";
const CORRECTED: &str = "Corrected";
const ENGINE: &str = "For the engine";

/// What can be chosen in the column. Those that are no categories have their own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Entry {
    /// The models that no other one places, with what they are made of under them.
    Objects,
    #[default]
    All,
    Favourites,
    /// Those whose size the project corrects, by what corrects them.
    Corrected,
    /// Those of every model, together by model.
    Variants,
    /// What is wrong with the models of the project: its list is not one of models.
    Checks,
    /// The exports of the whole project: the same.
    Exports,
    /// By its id, which it keeps under another name.
    Category(usize),
    /// The files that no script made, in a folder that has scripts. Nothing is dropped there.
    Files,
    /// The files without a shape. The same.
    Animations,
    /// What the project gives an engine: a page in the place of the list and of the picture.
    Engine,
}

impl Entry {
    /// Those that are no category, by the word that is kept of each. The checks and what an engine gets
    /// are not: they are done when they are asked for.
    const WORDS: [(Self, &'static str); 7] = [
        (Self::Objects, "objects"),
        (Self::All, "all"),
        (Self::Favourites, "favourites"),
        (Self::Corrected, "corrected"),
        (Self::Variants, "variants"),
        (Self::Files, "files"),
        (Self::Animations, "animations"),
    ];
}

/// Models that are carried, by their numbers.
#[derive(Clone)]
pub struct Models(pub Rc<[usize]>);

/// A category that is carried, by its id.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Held(usize);

/// The name that is being typed.
enum Naming {
    Category(usize),
    /// The category is only made once it has its name: it is one change with what goes in it.
    New {
        models: Rc<[usize]>,
        name: String,
    },
}

/// A row of the column.
#[derive(Clone)]
struct Line {
    /// None for the room between two kinds.
    entry: Option<Entry>,
    name: SharedString,
    count: usize,
}

pub struct Column {
    pub(super) focus: FocusHandle,
    scroll: ScrollHandle,
    chosen: Entry,
    /// The category to choose once they are known.
    awaited: Option<String>,
    /// The entry to choose once it has something: the one the folder was left on, or the objects the
    /// first time. None once one is chosen.
    pub(super) coming: Option<Entry>,
    naming: Option<Naming>,
    lines: Listing<Line>,
    /// The one that was opened last: what it offers is of one category.
    menu: Option<Entity<Menu>>,
    /// How far the list was scrolled in each.
    left: HashMap<Entry, f32>,
    /// The height there is for the rows.
    room: Rc<Cell<f32>>,
}

impl Column {
    pub fn new(cx: &App) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
            chosen: Entry::All,
            awaited: None,
            coming: Some(Entry::Objects),
            naming: None,
            lines: Listing::default().at_rest(),
            menu: None,
            left: HashMap::new(),
            room: Rc::default(),
        }
    }

    /// Another folder is opened.
    pub fn leave(&mut self) {
        self.chosen = Entry::All;
        self.awaited = None;
        self.coming = Some(Entry::Objects);
        self.naming = None;
        self.left.clear();
    }

    /// Whether a name is being typed in it.
    pub fn is_naming(&self) -> bool {
        self.naming.is_some()
    }
}

/// Whether the models of a list are all in it still, in the same order.
fn is_kept(before: &[usize], after: &[usize]) -> bool {
    let mut after = after.iter();
    before.iter().all(|one| after.any(|it| it == one))
}

impl Library {
    /// The name of the category the list is about, or that it will be about once they are known.
    /// None for every model.
    pub fn chosen_category(&self) -> Option<&str> {
        match self.column.chosen {
            Entry::Category(id) => self.filing.shelf.get(id).map(|kind| kind.name.as_str()),
            Entry::Objects
            | Entry::All
            | Entry::Favourites
            | Entry::Corrected
            | Entry::Variants
            | Entry::Checks
            | Entry::Exports
            | Entry::Files
            | Entry::Animations
            | Entry::Engine => self.column.awaited.as_deref(),
        }
    }

    /// Shows the category of this name, or every model when there is none. It waits for the
    /// categories when they are not known yet.
    pub fn choose_category(&mut self, name: Option<String>, cx: &mut Context<Self>) {
        let kind = name
            .as_deref()
            .and_then(|name| self.filing.shelf.named(name));
        let entry = kind.map_or(Entry::All, |kind| Entry::Category(kind.id));
        self.look_in(entry, cx);
        self.column.awaited = name.filter(|_| !self.filing.is_known());
    }

    /// The entry of this word is chosen once it has something, or the objects when there is none: it is
    /// the first time, or an earlier version kept nothing of it.
    pub(super) fn await_entry(&mut self, word: Option<&str>) {
        let mut entries = Entry::WORDS.into_iter();
        let entry = entries.find(|(_, its)| Some(*its) == word);
        self.column.coming = Some(entry.map_or(Entry::Objects, |(entry, _)| entry));
    }

    /// The word to keep of what the list is about. None for a category, and for every model as long as
    /// there are no objects to choose instead.
    pub(super) fn entry_word(&self) -> Option<&'static str> {
        let entry = self.column.coming.unwrap_or(self.column.chosen);
        if self.column.awaited.is_some() || entry == Entry::All && !self.has_objects() {
            return None;
        }
        let mut entries = Entry::WORDS.into_iter();
        entries.find(|(its, _)| *its == entry).map(|(_, word)| word)
    }

    /// Whether the objects are others than all the models, or may be: as long as a script is to be read.
    pub(super) fn has_objects(&self) -> bool {
        self.rows.has_pieces() || self.is_reading_objects()
    }

    /// Whether what the scripts place may still change which models are objects: one that is not
    /// read is counted among them, in case it says so.
    fn is_reading_objects(&self) -> bool {
        let is_whole = matches!(&self.page, Page::Open(open) if open.is_whole);
        let is_coming = !is_whole && self.rows.expects_scripts();
        // Without pictures nothing says what a script places.
        let may_read = self.pictures.is_some();
        may_read && (is_coming || self.rows.unknown() > 0)
    }

    /// Goes to the entry that is awaited once it has something. Not when someone went elsewhere, or
    /// scrolled, meanwhile.
    fn follow_coming(&mut self, cx: &mut Context<Self>) {
        let Some(entry) = self.column.coming else {
            return;
        };
        let is_whole = matches!(&self.page, Page::Open(open) if open.is_whole);
        let is_there = match entry {
            Entry::Objects => self.has_objects(),
            Entry::Favourites => self.rows.has_favourite(),
            Entry::Corrected => self.rows.has_corrected(),
            Entry::Variants => self.rows.has_variant(),
            Entry::Files => self.rows.files().next().is_some(),
            Entry::Animations => self.rows.counts().shapeless > 0,
            Entry::All | Entry::Category(_) | Entry::Checks | Entry::Exports | Entry::Engine => {
                true
            }
        };
        if is_there && self.is_untouched() {
            self.look_in_as_left(entry, cx);
        } else if !self.is_untouched() || is_whole && entry == Entry::Objects {
            self.column.coming = None;
        }
    }

    /// What was looked at last among the files is the export of a script now, and that script is
    /// chosen: the list is where it is, and not about the files that are left.
    pub(super) fn leave_the_files(&mut self, cx: &mut Context<Self>) {
        if self.column.chosen == Entry::Files {
            self.look_in_as_left(Entry::All, cx);
            self.column.coming = Some(Entry::Objects);
        } else if self.column.coming == Some(Entry::Files) {
            self.column.coming = Some(Entry::Objects);
        }
    }

    /// The list is about this, and still goes where it was when the folder was left.
    fn look_in_as_left(&mut self, entry: Entry, cx: &mut Context<Self>) {
        let (first, is_brought) = (self.back.first.take(), self.back.is_brought);
        self.look_in(entry, cx);
        self.back.first = first;
        self.back.is_brought = is_brought;
    }

    /// What the list is about, but for every model.
    pub(super) fn chosen_name(&self) -> Option<&str> {
        match self.column.chosen {
            Entry::Favourites => Some(FAVOURITES),
            Entry::Corrected => Some(CORRECTED),
            Entry::Variants => Some(VARIANTS),
            Entry::Checks => Some(CHECKS),
            Entry::Exports => Some(EXPORTS),
            Entry::Files => Some(FILES),
            Entry::Animations => Some(ANIMATIONS),
            Entry::Engine => Some(ENGINE),
            _ => self.chosen_category(),
        }
    }

    /// The list is about this now. It comes back where it was left.
    pub(super) fn look_in(&mut self, entry: Entry, cx: &mut Context<Self>) {
        self.column.awaited = None;
        self.column.coming = None;
        if self.column.chosen == entry {
            return;
        }
        // The list does not go back to where it was.
        self.back.first = None;
        self.back.is_brought = false;
        let was = self.column.chosen;
        if was == Entry::Engine {
            self.engine.forget();
        }
        self.column.chosen = entry;
        let is_searched = self.rows.query().is_some();
        if !is_searched {
            self.column.left.insert(was, self.list.scrolled());
        }
        let part = self.part();
        if !is_searched && part != Part::Variants {
            self.leave_the_variant();
        }
        self.relist(cx, |rows| rows.look_at(part));
        self.list.back_to_the_top();
        if let Some(left) = self.column.left.get(&entry).filter(|_| !is_searched) {
            self.list.scroll_to(*left);
        }
        self.count_changed(cx);
        // What changed where nothing is watched is seen too.
        if entry == Entry::Exports {
            self.count_all_exports(cx);
        }
    }

    pub(super) fn column_entry(&self) -> Entry {
        self.column.chosen
    }

    fn part(&self) -> Part {
        match self.column.chosen {
            Entry::Objects => Part::Objects,
            Entry::All | Entry::Checks | Entry::Exports | Entry::Engine => Part::Models,
            Entry::Favourites => Part::Favourites,
            Entry::Corrected => Part::Corrected,
            Entry::Variants => Part::Variants,
            Entry::Files => Part::Files,
            Entry::Animations => Part::Shapeless,
            Entry::Category(id) => match self.filing.shelf.index_of(id) {
                Some(at) => Part::Category(at),
                None => Part::Models,
            },
        }
    }

    /// Changes what is in the list. The picture only follows when the model it is of was chosen with
    /// others that are still there.
    pub(super) fn relist(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Rows)) {
        let before = self.rows.chosen().cloned();
        change(&mut self.rows);
        if self.tabs.is_library() && self.rows.chosen() != before.as_ref() {
            self.show_chosen(cx);
        }
        self.follow_files(cx);
        self.say_count(cx);
        cx.notify();
    }

    /// The files may have gone apart from the models, or come back among them: the column says where
    /// the list is now, and is not about what has nothing any more. To call when the rows are others.
    pub(super) fn follow_files(&mut self, cx: &mut Context<Self>) {
        let is_in_files = self.rows.part() == Part::Files;
        if is_in_files != (self.column.chosen == Entry::Files) {
            self.column.chosen = if is_in_files {
                Entry::Files
            } else {
                Entry::All
            };
            self.column.awaited = None;
            // They were of other lists.
            self.column.left.clear();
            self.list.bring_chosen_back();
        }
        let is_on_a_file = self.rows.is_on_a_file();
        // A file was the last one that was looked at, before the folder was opened again.
        let is_free = self.column.awaited.is_none() && !self.is_used;
        let is_back_on_a_file = is_free && self.back.is_brought && is_on_a_file;
        let shelf = &self.filing.shelf;
        let is_empty = match self.column.chosen {
            Entry::Files => self.rows.files().next().is_none(),
            Entry::Favourites => !self.rows.has_favourite(),
            // A file that an object places is under it.
            Entry::Objects => {
                !self.has_objects() || is_back_on_a_file && self.rows.chosen_index().is_none()
            }
            // A script that is started there is on its way.
            Entry::Category(id) if self.rows.are_apart() && self.starting.fresh.is_none() => shelf
                .index_of(id)
                .is_some_and(|at| !self.rows.has_model_in(at)),
            Entry::All => is_back_on_a_file,
            Entry::Category(_)
            | Entry::Corrected
            | Entry::Variants
            | Entry::Checks
            | Entry::Exports
            | Entry::Animations
            | Entry::Engine => false,
        };
        if is_empty {
            let to = if is_on_a_file {
                Entry::Files
            } else {
                Entry::All
            };
            self.look_in_as_left(to, cx);
        }
        self.follow_coming(cx);
    }

    /// The categories are others, or have other models.
    pub(super) fn reshelved(&mut self, cx: &mut Context<Self>) {
        let shelf = &self.filing.shelf;
        if self.filing.is_known()
            && let Some(name) = self.column.awaited.take()
            && let Some(kind) = shelf.named(&name)
        {
            self.column.chosen = Entry::Category(kind.id);
        }
        let mut is_gone = false;
        if let Entry::Category(id) = self.column.chosen {
            is_gone = shelf.get(id).is_none();
        }
        if is_gone {
            self.column.chosen = Entry::All;
        }
        let (of, kinds, part) = (shelf.of().to_vec(), shelf.list().len(), self.part());
        let entry = self.column.chosen;
        let is_first = self.rows.counts().categories.is_empty();
        let before = self.rows.tops().to_vec();
        self.relist(cx, |rows| rows.file(&of, kinds, part));
        if is_gone {
            self.list.back_to_the_top();
        } else if self.column.chosen == entry && !is_first && !is_kept(&before, self.rows.tops()) {
            // A model that goes elsewhere does not take the list with it. When others only come
            // between, what is looked at stays in its place.
            self.list.stay();
        }
        self.bring_fresh(cx);
        self.categories_for_limits(cx);
    }

    /// Some files are seen to have no shape: they are not with the models.
    pub(super) fn sort_shapes(&mut self, cx: &mut Context<Self>) {
        let shapeless = self.pictures.as_mut().and_then(|it| it.shapeless());
        if let Some(paths) = shapeless {
            self.relist(cx, |rows| rows.set_shapeless(&paths));
            if self.column.chosen == Entry::Animations && self.rows.counts().shapeless == 0 {
                self.look_in(Entry::All, cx);
            }
        }
    }

    /// These models, by their numbers, become favourites or no longer are, but for those that left the
    /// folder. It is shown and written at once.
    pub(super) fn favour(
        &mut self,
        models: Vec<usize>,
        are_favourites: bool,
        cx: &mut Context<Self>,
    ) {
        let models = self.rows.there(models);
        if models.is_empty() {
            return;
        }
        let rows = models
            .iter()
            .filter_map(|model| self.rows.of_number(*model));
        let paths: Vec<PathBuf> = rows.map(|row| row.place.path.clone()).collect();
        self.keep_favourites(&paths, are_favourites, cx);
        self.relist(cx, |rows| rows.favour(&models, are_favourites));
        if self.column.chosen == Entry::Favourites {
            // Those that leave the list do not take it with them.
            self.list.stay();
        }
        self.leave_no_favourite(cx);
    }

    /// The list is about every model once there is no favourite any more.
    pub(super) fn leave_no_favourite(&mut self, cx: &mut Context<Self>) {
        if self.column.chosen == Entry::Favourites && !self.rows.has_favourite() {
            self.look_in(Entry::All, cx);
        }
    }

    /// The same once there is no variant any more.
    pub(super) fn leave_no_variant(&mut self, cx: &mut Context<Self>) {
        if self.column.chosen == Entry::Variants && !self.rows.has_variant() {
            self.look_in(Entry::All, cx);
        }
    }

    /// Whether these models are all in this category already.
    fn is_all_in(&self, models: &Models, id: usize) -> bool {
        let shelf = &self.filing.shelf;
        let at = shelf.index_of(id);
        let mut models = models.0.iter();
        models.all(|model| shelf.of().get(*model).copied().flatten() == at)
    }

    /// Gives a category another name. One that is taken merges it into the one that has it.
    fn rename(&mut self, id: usize, to: &str, cx: &mut Context<Self>) {
        let to = to.split_whitespace().collect::<Vec<_>>().join(" ");
        let shelf = &self.filing.shelf;
        let Some(from) = shelf.get(id).map(|kind| kind.name.clone()) else {
            return;
        };
        if to.is_empty() || to == from {
            return;
        }
        if let Some(there) = shelf.named(&to)
            && self.column.chosen == Entry::Category(id)
        {
            self.column.chosen = Entry::Category(there.id);
        }
        self.ask_for(What::Rename { from, to }, cx);
    }

    /// The name of a category becomes a field, or no longer is one.
    fn name(&mut self, id: usize, is_typed: bool, cx: &mut Context<Self>) {
        if is_typed {
            self.column.naming = Some(Naming::Category(id));
        } else if matches!(self.column.naming, Some(Naming::Category(named)) if named == id) {
            self.column.naming = None;
        }
        cx.notify();
    }

    /// A new category for these models: its name is typed first.
    fn name_new(&mut self, models: &Models, cx: &mut Context<Self>) {
        let models = self.rows.there(models.0.to_vec());
        if models.is_empty() {
            return;
        }
        self.column.naming = Some(Naming::New {
            models: models.into(),
            name: self.filing.shelf.free(NEW),
        });
        cx.notify();
    }

    /// The field of the new category is left: its models go there, unless it was given up.
    fn made_new(&mut self, cx: &mut Context<Self>) {
        if let Some(Naming::New { models, name }) =
            (self.column.naming).take_if(|naming| matches!(naming, Naming::New { .. }))
        {
            self.file(models.to_vec(), name, cx);
        }
        cx.notify();
    }

    /// A key while the column has the keyboard. Whether it was for it: its list has already taken the
    /// arrows and F2.
    pub(super) fn column_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.column.focus.is_focused(window) {
            return false;
        }
        let pressed = &event.keystroke;
        let held = pressed.modifiers;
        if held.control || held.alt || held.platform {
            return false;
        }
        match pressed.key.as_str() {
            "escape" if !matches!(self.column.chosen, Entry::All | Entry::Objects) => {
                self.look_in(Entry::All, cx);
            }
            "enter" | "escape" => window.focus(&self.list.focus, cx),
            "menu" => self.open_menu_of_chosen(window, cx),
            "f10" if held.shift => self.open_menu_of_chosen(window, cx),
            _ => return false,
        }
        true
    }

    /// Under the row of the chosen category.
    fn open_menu_of_chosen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = self.column.chosen;
        let is_it = |entry| entry == Some(chosen);
        let lines = &self.column.lines;
        let at = lines.rows().position(|line| is_it(line.value.entry));
        let scroll = &self.column.scroll;
        if let Some(row) = at.and_then(|at| scroll.bounds_for_item(at)) {
            let under = row.bottom() + scroll.offset().y;
            self.open_menu(chosen, point(row.left(), under), window, cx);
        }
    }

    /// Only that of `All` and of a category has something.
    fn open_menu(
        &mut self,
        entry: Entry,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let menu = match entry {
            Entry::All => {
                let library = cx.weak_entity();
                cx.new(|cx| {
                    let menu = Menu::new("column-more", "All", cx).context();
                    limits_entry(menu, "Limits of the project…", None, library)
                })
            }
            Entry::Category(id) => match self.category_menu(id, cx) {
                Some(menu) => menu,
                None => return,
            },
            Entry::Objects
            | Entry::Favourites
            | Entry::Corrected
            | Entry::Variants
            | Entry::Checks
            | Entry::Exports
            | Entry::Files
            | Entry::Animations
            | Entry::Engine => return,
        };
        menu.update(cx, |menu, cx| menu.open_at(Some(at), window, cx));
        self.column.menu = Some(menu);
        cx.notify();
    }

    fn category_menu(&self, id: usize, cx: &mut Context<Self>) -> Option<Entity<Menu>> {
        let name = self.filing.shelf.get(id).map(|kind| kind.name.clone())?;
        let is_changed = self.filing.is_changed(&name);
        let (naming, resetting) = (cx.weak_entity(), cx.weak_entity());
        let [library, sizing] = [(); 2].map(|()| cx.weak_entity());
        Some(cx.new(|cx| {
            let menu = Menu::new("column-more", "Category", cx).context();
            let menu = menu.entry(
                "column-rename",
                "Rename",
                Some(Icon::Edit),
                move |window, cx| {
                    // The window may be closed.
                    let _ = naming.update(cx, |this, cx| {
                        // What the field gives the keyboard back to.
                        window.focus(&this.column.focus, cx);
                        this.name(id, true, cx);
                    });
                },
            );
            let menu = limits_entry(menu, "Limits…", Some(name.clone()), library);
            let menu = size_entry(menu, "column-size", Of::Category(id), sizing);
            if !is_changed {
                return menu;
            }
            let reset = move |_: &mut Window, cx: &mut App| {
                let what = What::Reset(name.clone());
                let _ = resetting.update(cx, |this, cx| this.ask_for(what, cx));
            };
            menu.entry("column-reset", "As the folders", Some(Icon::Folder), reset)
        }))
    }

    /// What is in the column now. While something is looked for, what finds nothing is not.
    fn lines(&self) -> Vec<(String, Line)> {
        let counts = self.rows.counts();
        let line = |entry, name: &str, count| Line {
            entry: Some(entry),
            name: name.to_owned().into(),
            count,
        };
        let gap = |key: &str| {
            let gap = Line {
                entry: None,
                name: SharedString::default(),
                count: 0,
            };
            (key.to_owned(), gap)
        };
        // Other entries that are no categories come here.
        let mut lines = Vec::new();
        if self.has_objects() || self.column.chosen == Entry::Objects {
            let objects = line(Entry::Objects, OBJECTS, counts.objects);
            lines.push(("objects".to_owned(), objects));
        }
        lines.push(("all".to_owned(), line(Entry::All, "All", counts.models)));
        if counts.favourites > 0 || self.column.chosen == Entry::Favourites {
            let favourites = line(Entry::Favourites, FAVOURITES, counts.favourites);
            lines.push(("favourites".to_owned(), favourites));
        }
        if counts.corrected > 0 || self.column.chosen == Entry::Corrected {
            let corrected = line(Entry::Corrected, CORRECTED, counts.corrected);
            lines.push(("corrected".to_owned(), corrected));
        }
        if counts.variants > 0 || self.column.chosen == Entry::Variants {
            let variants = line(Entry::Variants, VARIANTS, counts.variants);
            lines.push(("variants".to_owned(), variants));
        }
        let checks = self.checks.count().unwrap_or_default();
        lines.push(("checks".to_owned(), line(Entry::Checks, CHECKS, checks)));
        if self.all_exports.has_records() || self.column.chosen == Entry::Exports {
            let late = self.all_exports.count().unwrap_or_default();
            lines.push(("exports".to_owned(), line(Entry::Exports, EXPORTS, late)));
        }
        let kinds = self.filing.shelf.list().iter().enumerate();
        let kinds = kinds.filter_map(|(at, kind)| {
            let entry = Entry::Category(kind.id);
            let count = counts.categories.get(at).copied().unwrap_or(0);
            let is_named =
                matches!(self.column.naming, Some(Naming::Category(id)) if id == kind.id);
            let is_there = count > 0 || self.column.chosen == entry || is_named;
            let key = format!("category-{}", kind.id);
            is_there.then(|| (key, line(entry, &shown(&kind.name), count)))
        });
        let kinds: Vec<_> = kinds.collect();
        if !kinds.is_empty() {
            lines.push(gap("before-categories"));
            lines.extend(kinds);
        }
        let has_files = counts.files > 0 || self.column.chosen == Entry::Files;
        let has_animations = counts.shapeless > 0 || self.column.chosen == Entry::Animations;
        if has_files || has_animations {
            lines.push(gap("before-files"));
        }
        if has_files {
            let files = line(Entry::Files, FILES, counts.files);
            lines.push(("files".to_owned(), files));
        }
        if has_animations {
            let animations = line(Entry::Animations, ANIMATIONS, counts.shapeless);
            lines.push(("animations".to_owned(), animations));
        }
        lines.push(gap("before-engine"));
        lines.push(("engine".to_owned(), line(Entry::Engine, ENGINE, 0)));
        lines
    }

    /// The column, of this width from the start, also while it comes.
    pub(super) fn categories(
        &mut self,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let colors = palette(cx);
        let head = div()
            .flex_none()
            .flex()
            .items_center()
            .h(px(HEAD))
            .px(px(SIDE))
            .child(self.folder_button(window, cx));
        let is_making = matches!(self.column.naming, Some(Naming::New { .. }));
        let is_carried = self.filing.is_known() && carrying::<Models>(cx).is_some();
        let has_place = is_making || is_carried;
        let place = fade("column-place", has_place, PANEL, window, cx) * PLACE;
        let room = match self.column.room.get() {
            // It was never laid out.
            0.0 => f32::from(window.viewport_size().height),
            room => room,
        };
        let list = self.category_list(px((room - place).max(0.0)), window, cx);
        let measured = self.column.room.clone();
        let measure = canvas(
            move |bounds, window, _| {
                let height = f32::from(bounds.size.height);
                if measured.replace(height) != height {
                    window.request_animation_frame();
                }
            },
            |_, (), _, _| {},
        );
        let rows = div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .px(px(SIDE))
            .child(measure.absolute().top_0().left_0().size_full())
            .child(list)
            .child(presence("column-new-there", has_place, self.new_place(cx)));
        div()
            .relative()
            .flex_none()
            .w(px(width))
            .h_full()
            .flex()
            .flex_col()
            .bg(colors.rail)
            .border_r_1()
            .border_color(colors.line)
            .child(head)
            .child(rows)
            .child(div().absolute().children(self.column.menu.clone()))
    }

    fn category_list(
        &mut self,
        most: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> KeyList {
        let now = cx.background_executor().now();
        let lines = self.lines();
        let entries: Vec<Option<Entry>> = lines.iter().map(|(_, line)| line.entry).collect();
        let at = |entry| entries.iter().position(|one| *one == Some(entry));
        let chosen = at(self.column.chosen);
        self.column.lines.sync(lines, now, cx.reduce_motion());
        let rows = self.column.lines.rows();
        let rows: Vec<(String, Line, Placement)> = rows
            .map(|row| (row.key.to_owned(), row.value.clone(), row.placement))
            .collect();

        let choose = {
            let (library, entries) = (cx.weak_entity(), entries.clone());
            move |to: usize, _: &mut Window, cx: &mut App| {
                // Over the room between two kinds.
                let is_back = chosen.is_some_and(|at| to < at);
                let next = if is_back {
                    to.checked_sub(1)
                } else {
                    Some(to + 1)
                };
                let next = || entries.get(next?).copied().flatten();
                let entry = entries.get(to).copied().flatten().or_else(next);
                if let Some(entry) = entry {
                    // It is what is drawn: it is there.
                    let _ = library.update(cx, |this, cx| this.look_in(entry, cx));
                }
            }
        };
        let library = cx.weak_entity();
        let rename = move |at: usize, _: &mut Window, cx: &mut App| {
            if let Some(Some(Entry::Category(id))) = entries.get(at) {
                let _ = library.update(cx, |this, cx| this.name(*id, true, cx));
            }
        };
        let list = KeyList::new("column", "Categories", &self.column.scroll, most)
            .track_focus(&self.column.focus)
            .chosen(chosen)
            .on_choose(choose)
            .on_rename(rename);
        rows.into_iter().fold(list, |list, (key, line, placement)| {
            let row = self.category_row(&line, window, cx);
            list.item(format!("column-row-{key}"), placement, row)
        })
    }

    /// The number on the line of an entry.
    pub(super) fn count_said(&self, entry: Entry, count: usize) -> SharedString {
        match entry {
            // Nothing is known before the first check.
            Entry::Checks if self.checks.count().is_none() => SharedString::default(),
            // How many are out of date: none has no number.
            Entry::Exports if count == 0 => SharedString::default(),
            // It would fall as the scripts are read: it is said once it is known.
            Entry::Objects if self.is_reading_objects() => SharedString::default(),
            // What waits, and not how many there are.
            Entry::Engine => self.engine.count(),
            _ => grouped(count as u64).into(),
        }
    }

    fn category_row(&self, line: &Line, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(entry) = line.entry else {
            return div().h(px(GAP)).into_any_element();
        };
        let (id, glyph) = match entry {
            Entry::Objects => ("column-objects".to_owned(), Some(Icon::Lucide("package"))),
            Entry::All => ("column-all".to_owned(), Some(Icon::Lucide("layout-grid"))),
            Entry::Favourites => ("column-favourites".to_owned(), Some(Icon::Lucide("star"))),
            Entry::Corrected => ("column-corrected".to_owned(), Some(Icon::Lucide("scaling"))),
            Entry::Variants => ("column-variants".to_owned(), Some(Icon::Lucide("bookmark"))),
            Entry::Checks => (
                "column-checks".to_owned(),
                Some(Icon::Lucide("list-checks")),
            ),
            Entry::Exports => (
                "column-exports".to_owned(),
                Some(Icon::Lucide("refresh-cw")),
            ),
            Entry::Category(id) => (format!("column-{id}"), None),
            Entry::Files => ("column-files".to_owned(), Some(Icon::Lucide("box"))),
            Entry::Animations => (
                "column-animations".to_owned(),
                Some(Icon::Lucide("clapperboard")),
            ),
            Entry::Engine => ("column-engine".to_owned(), Some(Icon::Lucide("upload"))),
        };
        let count = self.count_said(entry, line.count);
        let counted = changed(&ElementId::from(format!("{id}-count")), &count, window, cx);
        let row = TreeRow::new(id.clone(), line.name.clone())
            .selected(self.column.chosen == entry)
            .trailing(div().opacity(counted).child(meta(count, cx)))
            .on_click(cx.listener(move |this, _, _, cx| this.look_in(entry, cx)));
        let row = match glyph {
            Some(glyph) => row.leading(mark(glyph, cx)),
            None => row,
        };
        let kind = match entry {
            Entry::All => {
                let open = cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.open_menu(Entry::All, event.position, window, cx);
                });
                let around = div().on_mouse_down(MouseButton::Right, open);
                return around.child(row).into_any_element();
            }
            Entry::Objects
            | Entry::Corrected
            | Entry::Variants
            | Entry::Checks
            | Entry::Exports
            | Entry::Files
            | Entry::Animations
            | Entry::Engine => {
                return row.into_any_element();
            }
            Entry::Favourites => {
                let [asked, dropped] = [(); 2].map(|()| cx.weak_entity());
                let place = CarryPlace::new(format!("{id}-place")).takes(
                    move |models: &Models, cx| {
                        let library = asked.upgrade();
                        library.is_some_and(|it| !it.read(cx).rows.are_favourites(&models.0))
                    },
                    move |models: &Models, _, cx| {
                        // The window may be closed.
                        let _ = dropped.update(cx, |this, cx| {
                            this.favour(models.0.to_vec(), true, cx);
                        });
                    },
                );
                return place.child(row).into_any_element();
            }
            Entry::Category(kind) => kind,
        };

        let is_named = matches!(self.column.naming, Some(Naming::Category(id)) if id == kind);
        let (naming, keeping) = (cx.weak_entity(), cx.weak_entity());
        let row = row.rename(Rename::new(
            is_named,
            move |is_typed, _, cx| {
                // The window may be closed.
                let _ = naming.update(cx, |this, cx| this.name(kind, is_typed, cx));
            },
            move |name, _, cx| {
                let _ = keeping.update(cx, |this, cx| this.rename(kind, &name, cx));
                Ok(())
            },
        ));
        let is_held = carrying::<Held>(cx).is_some_and(|held| held.0 == kind);
        let away = fade(format!("{id}-away"), is_held, HOVER, window, cx);
        let carried = Carry::new(format!("{id}-carry"), Held(kind), line.name.clone()).child(row);
        let [asked, filed, merged] = [(); 3].map(|()| cx.weak_entity());
        let place = CarryPlace::new(format!("{id}-place"))
            .takes(
                move |models: &Models, cx| {
                    let library = asked.upgrade();
                    library.is_some_and(|library| !library.read(cx).is_all_in(models, kind))
                },
                move |models: &Models, _, cx| {
                    let _ = filed.update(cx, |this, cx| {
                        let to = this.filing.shelf.get(kind).map(|kind| kind.name.clone());
                        if let Some(to) = to {
                            this.file(models.0.to_vec(), to, cx);
                        }
                    });
                },
            )
            .takes(
                move |held: &Held, _| held.0 != kind,
                move |held: &Held, _, cx| {
                    let _ = merged.update(cx, |this, cx| {
                        let to = this.filing.shelf.get(kind).map(|kind| kind.name.clone());
                        if let Some(to) = to {
                            this.rename(held.0, &to, cx);
                        }
                    });
                },
            )
            .child(carried);
        div()
            .opacity(1.0 - 0.55 * away)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.open_menu(entry, event.position, window, cx);
                }),
            )
            .child(place)
            .into_any_element()
    }

    /// Where models are dropped for a new category, then its name while it is typed.
    fn new_place(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = palette(cx);
        let (is_typed, name) = match &self.column.naming {
            Some(Naming::New { name, .. }) => (true, shown(name)),
            _ => (false, NEW.to_owned()),
        };
        let [dropped, leaving, keeping] = [(); 3].map(|()| cx.weak_entity());
        let field = Rename::new(
            is_typed,
            move |is_typed, _, cx| {
                if !is_typed {
                    let _ = leaving.update(cx, Self::made_new);
                }
            },
            move |typed, _, cx| {
                let _ = keeping.update(cx, |this, _| {
                    if let Some(Naming::New { name, .. }) = &mut this.column.naming
                        && !typed.is_empty()
                    {
                        typed.as_ref().clone_into(name);
                    }
                });
                Ok(())
            },
        );
        let row = TreeRow::new("column-new", name)
            .leading(mark(Icon::Plus, cx))
            .rename(field);
        let place = CarryPlace::new("column-new-place")
            .takes(
                |_: &Models, _| true,
                move |models: &Models, _, cx| {
                    let _ = dropped.update(cx, |this, cx| this.name_new(models, cx));
                },
            )
            .child(row);
        div()
            .h(px(PLACE))
            .pt(px(4.0))
            // Nothing is made with a name that is given up. The field says it is left, not why.
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, _, _| {
                if event.keystroke.key == "escape" {
                    this.column.naming = None;
                }
            }))
            .child(
                div()
                    .rounded(radius::LIST_ROW)
                    .border_1()
                    .border_dashed()
                    .border_color(colors.focus_line)
                    .child(place),
            )
    }

    /// The name of the folder, which changes it.
    fn folder_button(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = palette(cx);
        let path = match &self.page {
            Page::Open(open) => open.folder.as_ref().map_or(&*open.path, Folder::root),
            _ => Path::new(""),
        };
        // The root of the disk has no name.
        let name = text(path.file_name().map_or(path, Path::new));
        let element = div()
            .id("folder")
            .role(Role::Button)
            .aria_label(format!("{name}: open another folder"))
            .flex()
            .items_center()
            .gap(px(8.0))
            .min_w_0()
            .h(px(30.0))
            .px(px(9.0))
            .rounded(radius::BUTTON)
            .cursor_pointer()
            .ui_text()
            .text_size(px(13.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.text)
            .on_click(cx.listener(|this, _, _, cx| this.choose_folder(cx)))
            .child(
                icon(Icon::Folder)
                    .flex_none()
                    .size(px(15.0))
                    .text_color(colors.faint),
            )
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(name),
            )
            .child(
                icon(Icon::Choose)
                    .flex_none()
                    .size(px(12.0))
                    .text_color(colors.faint),
            );
        let element = pressable(element, move |element, hover, pressed| {
            let shown = hover.max(pressed);
            element.bg(colors.hover.opacity(shown))
        });
        let around = div().id("folder-around").min_w_0().child(element);
        tipped(around, "Open another folder (Ctrl O)", 30.0, window, cx)
    }
}

/// What opens the page of the limits, of the project or of a category.
fn limits_entry(
    menu: Menu,
    words: &'static str,
    category: Option<String>,
    library: WeakEntity<Library>,
) -> Menu {
    let open = move |window: &mut Window, cx: &mut App| {
        let (library, category) = (library.clone(), category.clone());
        // Once the menu has given the keyboard back.
        window.defer(cx, move |window, cx| {
            // The window may be closed.
            let _ = library.update(cx, |this, cx| this.open_limits(category, window, cx));
        });
    };
    menu.entry("column-limits", words, Some(Icon::Lucide("ruler")), open)
}

/// Before the name of a row that is no category.
fn mark(glyph: Icon, cx: &App) -> impl IntoElement + use<> {
    let glyph = icon(glyph).flex_none().size(px(14.0));
    glyph.text_color(palette(cx).faint)
}
