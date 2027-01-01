//! The texture of what is chosen: the line that says it, and the page where another one is chosen,
//! which takes the place of the list of the parts.
//!
//! A texture is worn as soon as it is pointed at, by the pointer or by the arrows, and goes away
//! with them: only a click or Enter leaves something behind. The page knows nothing of what wears
//! the texture but for two functions, [`ModelView::worn_there`] and [`ModelView::wear_there`]. The
//! looks that are kept come first in it, and are worn like them.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_design_system::color::mix;
use gpui_design_system::motion::{ENTER, HOVER, PANEL};
use gpui_design_system::theme::radius;
use gpui_design_system::{
    Button, CutText, GroupHeading, Icon, KeyList, ListKeys, ProgressRing, SearchField, Skeleton,
    Type, enter, fade, follow_theme, icon, palette, pressable, quoted_title, selectable, space,
    tipped,
};
use gpui_kit::base::input::{InputEvent, InputState, MoveLeft, MoveRight};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Div, ElementId, Entity, EventEmitter, FocusHandle,
    Focusable, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ObjectFit, ParentElement, PathPromptOptions, Role, ScrollHandle, SharedString, Stateful,
    StatefulInteractiveElement, Styled, StyledImage, Subscription, Task, TestSupportExt, Window,
    canvas, div, img, point, px,
};
use kassets_core::Folder;
use kassets_core::changes::{Appearance, LayerChange, Said, Setting, Worn};
use kassets_core::looks::KeptLook;
use kassets_core::search::{Index, Query};
use kassets_core::sisters::{Entry, Set, Textures};
use kassets_core::solids::grouped;
use kassets_render::Wrong;

use super::ModelView;
use super::changing::colour_of;
use super::panel::HEAD;
use crate::output::{message_line, shown};
use crate::window::card::Card;
use crate::window::item::since;
use crate::window::pictures::{Pictures, Shown};
use crate::window::trials::{Change, Texture, Wearing, first};
use crate::window::variants::as_was;

/// How long the pointer, or the keys, stay on a texture before it is read: those that are only gone
/// over cost nothing.
const REST: Duration = Duration::from_millis(70);

/// The line of the texture, and the picture in it.
pub const ROW: f32 = 56.0;
const ROW_PICTURE: f32 = 44.0;

/// Of a tile: three of them fill the panel.
const LEAST: f32 = 90.0;
const GAP: f32 = 2.0;
const PAD: f32 = 4.0;
const PICTURE: f32 = 86.0;
const TILE: f32 = PICTURE + 2.0 * PAD + 33.0;

/// How far the page comes from.
const SLIDE: f32 = 24.0;

/// The tile that gives back what the model has.
const AS_OPENED: &str = "texture-as-opened";
/// The one that keeps the look of what is chosen.
const KEEP: &str = "look-keep";

const NO_CHOOSER: &str = "No window to choose a file opens on this desktop.";

/// Something about a texture that the user has to know.
pub struct Trouble {
    pub title: SharedString,
    pub why: SharedString,
}

impl EventEmitter<Trouble> for ModelView {}

pub struct Texturing {
    is_open: bool,
    /// Of the line, then of the list of the page.
    row: FocusHandle,
    focus: FocusHandle,
    input: Entity<InputState>,
    _typed: Subscription,
    keys: ListKeys,
    scroll: ScrollHandle,
    /// Those of the opened folder, once the page was shown.
    listed: Option<Listed>,
    listing: Option<Task<()>>,
    /// The folder changed while it was listed.
    is_due: bool,
    /// Those that were taken from elsewhere, the last one first.
    elsewhere: Vec<Elsewhere>,
    /// The tiles of the page.
    shelf: Rc<Shelf>,
    /// The tile the keys are on. None for the one that is worn.
    hot: Option<SharedString>,
    /// The tile under the pointer.
    pointed: Option<SharedString>,
    /// The tile whose texture is tried, once it is pointed at for a [while](REST).
    wanted: Option<SharedString>,
    resting: Option<Task<()>>,
    /// The tile of the texture that was there before it is pointed at another one.
    current: Option<SharedString>,
    /// What the line says. It stays while the line folds away.
    pub wearing: Option<Wearing>,
    /// None when they cannot be made: the names are then there alone.
    pictures: Option<Pictures>,
    /// What was looked at for this image.
    seen: Vec<PathBuf>,
    /// What was already said to be wrong.
    said: HashSet<String>,
    /// The window of the desktop that chooses a file is there.
    is_asking: bool,
}

/// The textures of the opened folder.
pub struct Listed {
    textures: Textures,
    sets: Vec<Set>,
    /// Each of them by the file of its colour.
    by_file: HashMap<PathBuf, usize>,
}

struct Elsewhere {
    worn: Worn,
    /// Finds it by the words of its path.
    index: Index,
}

impl Elsewhere {
    fn new(worn: Worn) -> Self {
        let files = worn.files().values();
        Self {
            index: Index::new(files.map(|file| PathBuf::from(file.path()))),
            worn,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tile {
    AsOpened,
    /// By its place among them.
    Elsewhere(usize),
    Listed(usize),
    Look(usize),
    /// Asks for a name.
    Keep,
}

/// What a tile puts on what is chosen.
enum Put {
    /// None is what the model has.
    Texture(Option<Worn>),
    Look(Arc<Appearance>),
}

/// The tiles, with what tells each from the others, and the names of their groups.
#[derive(Default)]
struct Shelf {
    tiles: Vec<(SharedString, Tile)>,
    groups: Vec<(SharedString, usize)>,
}

impl Shelf {
    fn at(&self, key: &SharedString) -> Option<usize> {
        self.tiles.iter().position(|(own, _)| own == key)
    }

    fn put(&mut self, name: SharedString, tiles: impl Iterator<Item = (SharedString, Tile)>) {
        let before = self.tiles.len();
        self.tiles.extend(tiles);
        if self.tiles.len() > before {
            self.groups.push((name, self.tiles.len() - before));
        }
    }
}

impl Listed {
    /// It asks the disk for the names of the folder, and opens no file.
    fn of(folder: &Folder) -> Self {
        let mut textures = Textures::default();
        let files = folder.textures().files.into_iter();
        let inside = files.filter_map(|file| Some(file.strip_prefix(folder.root()).ok()?.into()));
        textures.add(inside.map(Entry::new).collect::<Vec<_>>());
        let sets = textures.sets();
        let files = sets.iter().map(|set| set.file.clone());
        Self {
            by_file: files.zip(0..).collect(),
            textures,
            sets,
        }
    }

    /// By folder, those that are found or all of them.
    fn groups(&self, query: Option<&Query>) -> Vec<(&Path, Vec<usize>)> {
        let Some(query) = query else {
            let folder = |at: &usize| self.sets[*at].file.parent();
            let all: Vec<usize> = (0..self.sets.len()).collect();
            let groups = all.chunk_by(|one, other| folder(one) == folder(other));
            let groups = groups.map(|all| (folder(&all[0]).unwrap_or(Path::new("")), all.to_vec()));
            return groups.collect();
        };
        let found = self.textures.search(query).into_iter().map(|group| {
            let sets = group.files.iter();
            let sets = sets.filter_map(|file| self.by_file.get(*file).copied());
            (group.folder, sets.collect())
        });
        found.collect()
    }
}

/// What tells a texture from the others, by the file it is known by.
fn key_of(path: &str) -> SharedString {
    format!("texture-{path}").into()
}

fn key_of_look(look: &KeptLook) -> SharedString {
    format!("look-of-{}", look.file).into()
}

impl Texturing {
    pub fn new(window: &mut Window, cx: &mut Context<ModelView>) -> Self {
        let input = cx.new(|cx| {
            let mut input = InputState::new(window, cx);
            follow_theme(&mut input, cx);
            input
        });
        let typed = cx.subscribe_in(
            &input,
            window,
            |view: &mut ModelView, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => view.texture_typed(cx),
                InputEvent::PressEnter { .. } => view.take_hot(window, cx),
                InputEvent::Focus | InputEvent::Blur => {}
            },
        );
        Self {
            is_open: false,
            row: cx.focus_handle().tab_stop(true),
            focus: cx.focus_handle().tab_stop(true),
            input,
            _typed: typed,
            keys: ListKeys::new(),
            scroll: ScrollHandle::new(),
            listed: None,
            listing: None,
            is_due: false,
            elsewhere: Vec::new(),
            shelf: Rc::default(),
            hot: None,
            pointed: None,
            wanted: None,
            resting: None,
            current: None,
            wearing: None,
            pictures: None,
            seen: Vec::new(),
            said: HashSet::new(),
            is_asking: false,
        }
    }

    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// Whether the keyboard is on its search.
    pub fn is_typed(&self, window: &Window, cx: &App) -> bool {
        self.input.focus_handle(cx).contains_focused(window, cx)
    }

    pub fn has_keys(&self, window: &Window, cx: &App) -> bool {
        self.is_typed(window, cx) || self.focus.contains_focused(window, cx)
    }

    /// Whether the keyboard is on its list.
    pub fn is_in_list(&self, window: &Window) -> bool {
        self.focus.is_focused(window)
    }

    pub fn has_pictures(&mut self, pictures: Pictures) {
        self.pictures = Some(pictures);
    }

    /// Another folder is opened: nothing of the one before is left.
    fn leave(&mut self) {
        self.listed = None;
        self.listing = None;
        self.is_due = false;
        self.elsewhere.clear();
        self.shelf = Rc::default();
        self.said.clear();
        if let Some(pictures) = &mut self.pictures {
            pictures.leave();
        }
    }

    /// The textures that were given to the picture and cannot be seen on it, those that were not
    /// said yet.
    pub fn troubles(&mut self, wrong: Vec<Wrong>) -> Vec<Trouble> {
        let new = wrong.into_iter();
        let new = new.filter(|it| self.said.insert(it.file.path().to_owned()));
        let troubles = new.map(|Wrong { file, why }| {
            let name = Path::new(file.path()).file_name().unwrap_or_default();
            let name = shown(&name.to_string_lossy());
            Trouble {
                title: format!("{} cannot be worn", quoted_title(&name)).into(),
                why: shown(&why).into(),
            }
        });
        troubles.collect()
    }

    /// What there is to show of the picture of a file, `side` pixels of the interface wide.
    fn look(&mut self, file: PathBuf, side: f32, window: &Window, cx: &App) -> Option<Shown> {
        let pictures = self.pictures.as_mut()?;
        let now = cx.background_executor().now();
        let shown = pictures.look(&file, side * window.scale_factor(), now);
        self.seen.push(file);
        Some(shown)
    }

    /// Finds the tiles again: the folder, what is looked for or what came from elsewhere is not the
    /// same.
    fn arrange(&mut self, root: Option<&Path>, looks: Option<&[KeptLook]>, cx: &App) {
        let query = Query::new(&self.input.read(cx).value());
        let mut shelf = Shelf::default();
        // A layer has none.
        let is_layer = looks.is_none();
        // There is a project to keep it in.
        let is_new = !is_layer && query.is_none() && root.is_some();
        let mut new = is_new.then_some((KEEP.into(), Tile::Keep));
        // Without one that is kept, it takes no line of its own: the textures would be further down.
        if let Some(looks) = looks.filter(|looks| !looks.is_empty()) {
            let is_found = |look: &KeptLook| {
                let name = || Index::new([PathBuf::from(&look.name)]);
                query.as_ref().is_none_or(|query| name().count(query) > 0)
            };
            let found = looks.iter().enumerate().filter(|(_, it)| is_found(it));
            let found = found.map(|(at, look)| (key_of_look(look), Tile::Look(at)));
            shelf.put("Looks".into(), found.chain(new.take()));
        }
        if query.is_none() {
            let as_opened = (SharedString::from(AS_OPENED), Tile::AsOpened);
            let name = if is_layer { "Layer" } else { "Model" };
            shelf.put(name.into(), new.into_iter().chain([as_opened]));
        }
        let is_found = |it: &Elsewhere| {
            let found = |query| it.index.count(query) > 0;
            query.as_ref().is_none_or(found)
        };
        let all = self.elsewhere.iter().enumerate();
        let all = all.filter(|(_, it)| is_found(it));
        let all = all.map(|(at, it)| (key_of(first(&it.worn)), Tile::Elsewhere(at)));
        shelf.put("Elsewhere".into(), all);
        if let Some(listed) = &self.listed {
            for (folder, sets) in listed.groups(query.as_ref()) {
                let name = match folder.as_os_str().is_empty() {
                    true => root.and_then(Path::file_name).unwrap_or_default(),
                    false => folder.as_os_str(),
                };
                let key = |at: usize| key_of(&listed.sets[at].file.to_string_lossy());
                let tiles = sets.into_iter().map(|at| (key(at), Tile::Listed(at)));
                shelf.put(shown(&name.to_string_lossy()).into(), tiles);
            }
        }
        self.shelf = Rc::new(shelf);
    }

    fn tile(&self, key: &SharedString) -> Option<Tile> {
        Some(self.shelf.tiles[self.shelf.at(key)?].1)
    }

    /// What a tile puts there. None when it puts nothing, is not there any more, or cannot be written
    /// in the changes.
    fn put_by(&self, key: &SharedString, looks: &[KeptLook]) -> Option<Put> {
        Some(match self.tile(key)? {
            Tile::AsOpened => Put::Texture(None),
            Tile::Elsewhere(at) => Put::Texture(Some(self.elsewhere.get(at)?.worn.clone())),
            Tile::Listed(at) => {
                let set = self.listed.as_ref()?.sets.get(at)?;
                Put::Texture(Some(Worn::inside(&set.files)?))
            }
            Tile::Look(at) => Put::Look(Arc::new(looks.get(at)?.look.clone())),
            Tile::Keep => return None,
        })
    }

    /// The tile the keys are on.
    fn hot(&self) -> Option<&SharedString> {
        self.hot.as_ref().or(self.current.as_ref())
    }

    fn hot_at(&self) -> Option<usize> {
        self.shelf.at(self.hot()?)
    }

    fn put_elsewhere(&mut self, worn: &Worn) {
        self.elsewhere.retain(|it| it.worn != *worn);
        self.elsewhere.insert(0, Elsewhere::new(worn.clone()));
    }
}

fn is_elsewhere(worn: &Worn) -> bool {
    worn.files().values().any(|file| file.is_elsewhere())
}

#[cfg(test)]
impl ModelView {
    /// What tells each tile of the page from the others.
    pub fn texture_tiles_there(&self) -> Vec<String> {
        let tiles = self.texturing.shelf.tiles.iter();
        tiles.map(|(key, _)| key.to_string()).collect()
    }

    /// The same without the looks.
    pub fn textures_there(&self) -> Vec<String> {
        let mut tiles = self.texture_tiles_there();
        tiles.retain(|key| !key.starts_with("look-"));
        tiles
    }

    /// The textures whose pictures are asked for.
    pub fn textures_asked(&self) -> usize {
        let pictures = self.texturing.pictures.as_ref();
        pictures.map_or(0, |pictures| pictures.asked().len())
    }
}

impl ModelView {
    /// What is worn at the place the line and the page are about: what is chosen in the stack.
    fn worn_there(&self) -> Option<Wearing> {
        let on = self.stacking.on();
        self.trials.wearing(&self.parts.looked().pieces, on)
    }

    /// Tells what is worn there. None is what the model has, and nothing for a layer.
    fn wear_there(
        &mut self,
        how: fn(LayerChange) -> Change,
        worn: Option<Worn>,
        cx: &mut Context<Self>,
    ) {
        let said = worn.map_or(Said::AsOpened, Said::To);
        self.tell_change(how(LayerChange::Setting(Setting::Texture(said))), cx);
    }

    /// The opened folder is there. Its textures are listed when the page is first shown.
    pub fn open_folder(&mut self, folder: &Folder) {
        self.folder = Some(folder.clone());
        if let Some(pictures) = &mut self.texturing.pictures {
            pictures.open(folder);
        }
    }

    pub(super) fn leave_folder(&mut self) {
        self.texturing.is_open = false;
        self.texturing.leave();
        self.looking.leave();
        self.stacking.forget();
        self.folder = None;
    }

    /// The same folder was listed again: files may have come, or gone.
    pub fn folder_again(&mut self, folder: &Folder, cx: &mut Context<Self>) {
        self.open_folder(folder);
        if self.texturing.listed.is_some() || self.texturing.listing.is_some() {
            self.list_textures(cx);
        }
    }

    /// These files of the folder are not what they were: the pictures of the page and what the
    /// model wears are read again.
    pub fn textures_changed(&mut self, saved: &[PathBuf], cx: &mut Context<Self>) {
        if let Some(pictures) = &self.texturing.pictures {
            pictures.look_again(saved);
        }
        self.texturing.said.clear();
        if let Some(card) = &mut self.card {
            card.read_again(self.guesting.is_frozen());
        }
        cx.notify();
    }

    /// Something was read in the background: a texture that is worn, a picture of the page, the places of a
    /// movement, or the pieces of the model.
    pub fn woken(&mut self, cx: &mut Context<Self>) {
        let is_waiting = |card: &Card| card.is_waiting() || card.is_guest_waiting();
        let is_waiting = self.card.as_ref().is_some_and(is_waiting);
        // A movement that waited may be noted now.
        let has_noted = self.has_noted();
        if is_waiting || has_noted || self.has_broken() || self.has_panel() {
            cx.notify();
        }
    }

    /// Lists the textures of the folder, away from the window. Those that are shown stay until then.
    fn list_textures(&mut self, cx: &mut Context<Self>) {
        if self.texturing.listing.is_some() {
            self.texturing.is_due = true;
            return;
        }
        let Some(folder) = self.folder.clone() else {
            return;
        };
        let list = cx.background_spawn(async move { Listed::of(&folder) });
        self.texturing.listing = Some(cx.spawn(async move |view, cx| {
            let listed = list.await;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                view.texturing.listing = None;
                view.texturing.listed = Some(listed);
                view.arrange_textures(cx);
                if std::mem::take(&mut view.texturing.is_due) {
                    view.list_textures(cx);
                }
            });
        }));
    }

    fn arrange_textures(&mut self, cx: &mut Context<Self>) {
        let root = self.folder.as_ref().map(Folder::root);
        let is_layer = self.stacking.on().is_some();
        let looks = (!is_layer).then(|| self.looking.kept());
        self.texturing.arrange(root, looks, cx);
        cx.notify();
    }

    /// The looks of the project are others.
    pub(super) fn looks_changed(&mut self, cx: &mut Context<Self>) {
        self.arrange_textures(cx);
        // The one that is pointed at may be another one.
        self.try_again(cx);
    }

    /// The file of the kept look the keys are on.
    pub(super) fn hot_look(&self) -> Option<String> {
        match self.texturing.tile(self.texturing.hot()?)? {
            Tile::Look(at) => Some(self.looking.kept().get(at)?.file.clone()),
            _ => None,
        }
    }

    /// Shows the page over the list of the parts. There has to be something to paint: what is chosen,
    /// or the whole model.
    pub(super) fn open_textures(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.texturing.is_open || self.parts.looked().pieces.is_empty() {
            return;
        }
        self.texturing.is_open = true;
        self.texturing.hot = None;
        self.texturing.pointed = None;
        self.texturing.scroll.set_offset(point(px(0.0), px(0.0)));
        // It may come from an earlier step of the history.
        let worn = self.worn_there().and_then(|it| it.worn().cloned());
        if let Some(worn) = worn.filter(is_elsewhere)
            && !self.texturing.elsewhere.iter().any(|it| it.worn == worn)
        {
            self.texturing.put_elsewhere(&worn);
        }
        if self.texturing.listed.is_none() {
            self.list_textures(cx);
        }
        self.texturing.input.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        self.arrange_textures(cx);
    }

    /// Goes back to the list and the controls, where they were. What was only pointed at goes away.
    pub(super) fn close_textures(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shut_textures(cx);
        window.focus(&self.texturing.row, cx);
    }

    /// The same, and the keyboard is left where it is.
    pub(super) fn shut_textures(&mut self, cx: &mut Context<Self>) {
        self.let_go(cx);
        self.looking.give_up();
        self.texturing.is_open = false;
        cx.notify();
    }

    /// The texture that is pointed at is given back at once.
    pub(super) fn let_go(&mut self, cx: &mut Context<Self>) {
        self.texturing.wanted = None;
        self.texturing.resting = None;
        self.texturing.pointed = None;
        if self.trials.is_trying() {
            self.trials.change(Change::GivenUp, None, Vec::new);
            cx.notify();
        }
    }

    /// Something else is chosen while the page is there: it is about that from now on.
    pub(super) fn textures_of_another(&mut self, cx: &mut Context<Self>) {
        self.let_go(cx);
        self.looking.give_up();
        self.texturing.hot = None;
        if self.texturing.is_open {
            self.arrange_textures(cx);
        }
    }

    /// The model was read again: what is pointed at is tried on the new one.
    pub(super) fn try_again(&mut self, cx: &mut Context<Self>) {
        if self.texturing.wanted.is_some() {
            self.rest(cx);
        }
    }

    /// Tries the texture of a tile, or gives back what there was, once it is wanted long enough.
    fn want(&mut self, key: Option<SharedString>, cx: &mut Context<Self>) {
        if self.texturing.wanted != key {
            self.texturing.wanted = key;
            self.rest(cx);
        }
    }

    fn rest(&mut self, cx: &mut Context<Self>) {
        self.texturing.resting = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(REST).await;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                view.texturing.resting = None;
                let wanted = view.texturing.wanted.as_ref();
                let looks = view.looking.kept();
                match wanted.and_then(|key| view.texturing.put_by(key, looks)) {
                    Some(Put::Texture(worn)) => view.wear_there(Change::Tried, worn, cx),
                    Some(Put::Look(look)) => view.tell_look(Change::TriedLook(look), cx),
                    None if view.trials.is_trying() => view.tell_change(Change::GivenUp, cx),
                    None => {}
                }
            });
        }));
    }

    /// The keys, or the pointer, are on a tile.
    fn heat(&mut self, at: usize, cx: &mut Context<Self>) {
        if !self.texturing.is_open {
            return;
        }
        let Some((key, _)) = self.texturing.shelf.tiles.get(at).cloned() else {
            return;
        };
        self.texturing.hot = Some(key.clone());
        self.want(Some(key), cx);
        cx.notify();
    }

    fn point_at_texture(
        &mut self,
        at: usize,
        key: &SharedString,
        is_there: bool,
        cx: &mut Context<Self>,
    ) {
        if is_there {
            self.texturing.pointed = Some(key.clone());
            self.heat(at, cx);
        } else if self.texturing.pointed.as_ref() == Some(key) {
            self.texturing.pointed = None;
            self.want(None, cx);
        }
    }

    /// Puts what a tile has there, in one step, or asks for the name of what is kept.
    fn take_texture(&mut self, key: SharedString, cx: &mut Context<Self>) {
        if self.texturing.tile(&key) == Some(Tile::Keep) {
            self.texturing.hot = Some(key);
            return self.name_look(None, cx);
        }
        let Some(put) = self.texturing.put_by(&key, self.looking.kept()) else {
            return;
        };
        self.texturing.wanted = None;
        self.texturing.resting = None;
        self.texturing.hot = Some(key);
        match put {
            Put::Texture(worn) => self.wear_there(Change::Done, worn, cx),
            Put::Look(look) => self.tell_look(Change::DoneLook(look), cx),
        }
    }

    /// Enter: takes what the keys are on, and goes back.
    pub(super) fn take_hot(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.texturing.is_open {
            return;
        }
        // Several that differ, and nobody pointed at anything: there is nothing to take.
        let Some(at) = self.texturing.hot_at() else {
            return;
        };
        let (key, tile) = self.texturing.shelf.tiles[at].clone();
        self.take_texture(key, cx);
        if tile != Tile::Keep {
            self.close_textures(window, cx);
        }
    }

    fn texture_typed(&mut self, cx: &mut Context<Self>) {
        self.let_go(cx);
        self.arrange_textures(cx);
        self.texturing.scroll.set_offset(point(px(0.0), px(0.0)));
        // The best is the first one.
        let is_empty = self.texturing.input.read(cx).value().is_empty();
        let first = self.texturing.shelf.tiles.first();
        self.texturing.hot = first.filter(|_| !is_empty).map(|(key, _)| key.clone());
    }

    /// Left and right are for the tiles as long as nothing is written.
    fn beside_hot(&mut self, by: isize, cx: &mut Context<Self>) -> bool {
        if !self.texturing.input.read(cx).value().is_empty() {
            return false;
        }
        let last = self.texturing.shelf.tiles.len().saturating_sub(1);
        let hot = self.texturing.hot_at();
        let at = hot.map_or(0, |at| at.saturating_add_signed(by).min(last));
        if hot != Some(at) {
            self.heat(at, cx);
        }
        true
    }

    /// Asks the desktop for a file, from anywhere on the disk.
    fn ask_elsewhere(&mut self, cx: &mut Context<Self>) {
        if self.texturing.is_asking {
            return;
        }
        self.texturing.is_asking = true;
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn(async move |view, cx| {
            let answer = match answer.await {
                Ok(Ok(paths)) => Ok(paths.unwrap_or_default()),
                Ok(Err(error)) => Err(format!("{error:#}")),
                Err(_) => Err("no answer".into()),
            };
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                view.texturing.is_asking = false;
                match answer {
                    Ok(paths) => {
                        if let Some(path) = paths.into_iter().next() {
                            view.take_elsewhere(path, cx);
                        }
                    }
                    Err(error) => {
                        let what = format!("no file chooser: {error}");
                        message_line("warning", None, None, &what);
                        cx.emit(Trouble {
                            title: "No file can be chosen".into(),
                            why: NO_CHOOSER.into(),
                        });
                    }
                }
            });
        })
        .detach();
    }

    /// A file was chosen, with those that go with it. They are looked for beside it, away from the
    /// window, and are worn at once.
    pub fn take_elsewhere(&mut self, file: PathBuf, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        let (named, root) = (file.clone(), folder.root().to_owned());
        let find = cx.background_spawn(async move { Worn::chosen(&folder, &file) });
        cx.spawn(async move |view, cx| {
            let worn = find.await;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                // Another folder may be opened, or something else be done.
                let is_same = view.folder.as_ref().is_some_and(|it| it.root() == root);
                if is_same && view.texturing.is_open {
                    view.wear_elsewhere(worn, &named, cx);
                }
            });
        })
        .detach();
    }

    fn wear_elsewhere(&mut self, worn: Option<Worn>, file: &Path, cx: &mut Context<Self>) {
        let Some(worn) = worn else {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            return cx.emit(Trouble {
                title: format!("{} is not a texture", quoted_title(&shown(&name))).into(),
                why: "Kassets reads PNG, JPEG and TGA files.".into(),
            });
        };
        let key = key_of(first(&worn));
        // It may be one of the folder after all.
        if is_elsewhere(&worn) || self.texturing.shelf.at(&key).is_none() {
            self.texturing.put_elsewhere(&worn);
            self.arrange_textures(cx);
        }
        self.texturing.wanted = None;
        self.texturing.resting = None;
        self.texturing.hot = Some(key);
        self.wear_there(Change::Done, Some(worn), cx);
    }

    /// Reads what the line and the page have to say.
    pub(super) fn hold_texture(&mut self, wearing: Wearing) {
        if !self.trials.is_trying() {
            self.texturing.current = match &wearing.texture {
                _ if wearing.kinds > 1 => None,
                Some(Texture::Worn(worn)) => Some(key_of(first(worn))),
                _ => Some(AS_OPENED.into()),
            };
        }
        self.texturing.wearing = Some(wearing);
    }

    /// A new image begins for the pictures of the textures.
    pub(super) fn begin_pictures(&mut self) {
        self.texturing.seen.clear();
        if let Some(pictures) = &mut self.texturing.pictures {
            pictures.begin();
        }
    }

    /// All that is in sight was looked at: the pictures of the others are not asked for any more.
    pub(super) fn end_pictures(&mut self, window: &mut Window) {
        let seen = std::mem::take(&mut self.texturing.seen);
        if let Some(pictures) = &mut self.texturing.pictures {
            pictures.in_sight(seen);
            if pictures.end(window) {
                window.request_animation_frame();
            }
        }
    }

    /// Has to be drawn after the line and the page, which are then laid out.
    pub(super) fn pictures_end(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        let end = canvas(
            move |_, window, cx| {
                let _ = view.update(cx, |view, _| view.end_pictures(window));
            },
            |_, (), _, _| {},
        );
        end.absolute().size_0()
    }

    /// The line of the controls: the texture, and what it is made of.
    pub(super) fn texture_row(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let colors = palette(cx);
        let wearing = self.texturing.wearing.clone()?;
        let (name, words) = match &wearing.texture {
            // What is mixed says how: so many textures, and some places without.
            _ if wearing.kinds > 1 && wearing.has_none => match wearing.kinds - 1 {
                1 => ("1 texture, some without".into(), None),
                many => (
                    format!("{} textures, some without", grouped(many as u64)).into(),
                    None,
                ),
            },
            _ if wearing.kinds > 1 => (
                format!("{} textures", grouped(wearing.kinds as u64)).into(),
                None,
            ),
            Some(texture) => (texture.name(), Some(texture.words())),
            None => (SharedString::from("No texture"), None),
        };
        let file = self.file_of(wearing.texture.as_ref());
        let picture = file.and_then(|file| self.texturing.look(file, ROW_PICTURE, window, cx));
        let glyph = Icon::Lucide("image");
        let picture = square("part-texture", picture, ROW_PICTURE, glyph, window, cx);
        let has_keys = self.texturing.row.is_focused(window) && window.last_input_was_keyboard();
        let ring = fade("part-texture-ring", has_keys, HOVER, window, cx);
        let said = match &words {
            Some(words) => format!("Texture: {name}, {words}"),
            None => format!("Texture: {name}"),
        };
        let button = div()
            .id("part-texture")
            .role(Role::Button)
            .aria_label(said)
            .track_focus(&self.texturing.row)
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(ROW - 4.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .pl(px(4.0))
            .pr(px(6.0))
            .rounded(radius::LIST_ROW)
            .cursor_pointer()
            .on_click(cx.listener(|view, _, window, cx| view.open_textures(window, cx)))
            .child(picture)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(12.5))
                            .line_height(px(17.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors.text)
                            .child(CutText::new("part-texture-name", name)),
                    )
                    .children(words.map(|words| {
                        div()
                            .text_size(px(11.5))
                            .line_height(px(15.0))
                            .text_color(colors.mute)
                            .child(CutText::new("part-texture-words", words).two_lines())
                    })),
            )
            .child(
                icon(Icon::Lucide("chevron-right"))
                    .flex_none()
                    .size(px(13.0))
                    .text_color(colors.faint),
            )
            .children((ring > 0.0).then(|| {
                let frame = div().absolute().inset_0().rounded(radius::LIST_ROW);
                frame
                    .border_1()
                    .border_color(colors.ring_ink().opacity(ring))
            }));
        let button = pressable(button, move |button, hover, pressed| {
            button.bg(colors.hover.opacity(hover.max(pressed)))
        });
        let around = div()
            .id("part-texture-around")
            .flex_1()
            .min_w_0()
            .flex()
            .child(button);
        let around = tipped(around, "Choose a texture (T)", ROW, window, cx);
        Some(around.into_any_element())
    }

    /// The picture of a texture where there is little room.
    pub(super) fn little(
        &mut self,
        id: &str,
        texture: &Texture,
        side: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let file = self.file_of(Some(texture));
        let picture = file.and_then(|file| self.texturing.look(file, side, window, cx));
        square(id, picture, side, Icon::Lucide("image"), window, cx)
    }

    /// The file whose picture stands for a texture.
    fn file_of(&self, texture: Option<&Texture>) -> Option<PathBuf> {
        texture?.file(self.folder.as_ref()?)
    }

    /// The page, over what is under the head of the panel. None when it is away.
    pub(super) fn texture_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (f32, Option<AnyElement>) {
        let share = fade("textures-there", self.texturing.is_open, PANEL, window, cx);
        if share <= 0.0 {
            return (0.0, None);
        }
        let colors = palette(cx);
        let page = div()
            .id("texture-page")
            .absolute()
            .top_0()
            .left(px((1.0 - share) * SLIDE))
            .size_full()
            .occlude()
            .flex()
            .flex_col()
            .bg(colors.side)
            .opacity(share)
            .child(self.texture_head(cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .px(px(6.0))
                    .child(self.texture_tiles(cx))
                    .children(self.no_texture_said(cx)),
            )
            .test_support();
        (share, Some(page.into_any_element()))
    }

    fn texture_head(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let back = Button::icon("textures-back", Icon::Lucide("arrow-left"), "Back (Escape)")
            .on_click(cx.listener(|view, _, window, cx| view.close_textures(window, cx)));
        let field = SearchField::new(
            "textures-search",
            &self.texturing.input,
            "Search the textures",
        );
        let field = field.placeholder("Texture").moves(&self.texturing.keys);
        let elsewhere = Button::icon("texture-elsewhere", Icon::Folder, "From elsewhere")
            .disabled(self.texturing.is_asking || self.folder.is_none())
            .on_click(cx.listener(|view, _, _, cx| view.ask_elsewhere(cx)));
        let (left, right) = (cx.weak_entity(), cx.weak_entity());
        let field = div()
            .flex_1()
            .min_w_0()
            .capture_action(move |_: &MoveLeft, _, cx| {
                let is_ours = left.update(cx, |view, cx| view.beside_hot(-1, cx));
                if is_ours.unwrap_or(false) {
                    cx.stop_propagation();
                }
            })
            .capture_action(move |_: &MoveRight, _, cx| {
                let is_ours = right.update(cx, |view, cx| view.beside_hot(1, cx));
                if is_ours.unwrap_or(false) {
                    cx.stop_propagation();
                }
            })
            .child(field);
        let row = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(back)
            .child(field)
            .child(elsewhere);
        div()
            .flex_none()
            .flex()
            .items_center()
            .h(px(HEAD))
            .px(px(9.0))
            // The field of a name takes the colour of what is around it.
            .text_color(palette(cx).text)
            .child(self.asked_look(row, cx))
    }

    fn texture_tiles(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.texturing.listed.is_none() && self.folder.is_some() {
            let ghosts = (0..9_usize).map(|at| {
                let ghost = Skeleton::new(("texture-ghost", at)).w(px(PICTURE));
                div().p(px(PAD)).child(ghost.h(px(PICTURE)))
            });
            let ghosts = div().flex().flex_wrap().gap(px(GAP)).children(ghosts);
            return ghosts.into_any_element();
        }
        let shelf = self.texturing.shelf.clone();
        let (count, names) = (shelf.tiles.len(), shelf.clone());
        let view = cx.weak_entity();
        let tile = move |at: usize, window: &mut Window, cx: &mut App| {
            // It is what is drawn: it is there.
            let tile = view.update(cx, |view, cx| view.texture_tile(at, window, cx));
            let tile = tile.ok().flatten();
            tile.unwrap_or_else(|| div().into_any_element())
        };
        let view = cx.weak_entity();
        let on_choose = move |at: usize, _: &mut Window, cx: &mut App| {
            let _ = view.update(cx, |view, cx| view.heat(at, cx));
        };
        let sizes: Vec<usize> = shelf.groups.iter().map(|(_, count)| *count).collect();
        let heading = move |at: usize, _: &mut Window, _: &mut App| {
            GroupHeading::new(names.groups[at].0.clone())
        };
        KeyList::new("textures", "Textures", &self.texturing.scroll, None)
            .track_focus(&self.texturing.focus)
            .moved_by(&self.texturing.keys)
            .chosen(self.texturing.hot_at())
            .on_choose(on_choose)
            .uniform_rows(
                count,
                px(TILE),
                move |at| ElementId::Name(shelf.tiles[at].0.clone()),
                tile,
            )
            .tiles(px(LEAST), px(GAP))
            .groups(palette(cx).side, sizes, heading)
            .into_any_element()
    }

    fn texture_tile(
        &mut self,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let colors = palette(cx);
        let (key, tile) = self.texturing.shelf.tiles.get(at)?.clone();
        let is_layer = self.stacking.on().is_some();
        let root = self.folder.as_ref().map(|folder| folder.root().to_owned());
        let of_worn = |worn: &Worn| {
            let texture = Texture::Worn(worn.clone());
            (texture.name(), Some(PathBuf::from(first(worn))))
        };
        let mut tint: Option<Hsla> = None;
        let (name, file, words) = match tile {
            Tile::Look(at) => {
                let look = self.looking.kept().get(at)?;
                let said = look.look.settings();
                let worn = said.texture.clone().and_then(Said::value);
                tint = said.tint.and_then(Said::value).map(colour_of);
                let file = worn.as_ref().and_then(|worn| of_worn(worn).1);
                (shown(&look.name).into(), file, None)
            }
            Tile::Keep => {
                let texture = self.texturing.wearing.as_ref();
                let texture = texture.and_then(|it| it.texture.clone());
                ("Keep this one".into(), self.file_of(texture.as_ref()), None)
            }
            Tile::AsOpened => {
                let wearing = self.texturing.wearing.as_ref();
                let own = wearing.and_then(|it| it.opened.clone());
                let file = self.shown.as_ref().map(|shown| shown.file.clone());
                let name = match is_layer {
                    true => "No texture",
                    false => as_was(&file.unwrap_or_default()),
                };
                (SharedString::from(name), self.file_of(own.as_ref()), None)
            }
            Tile::Elsewhere(at) => {
                let worn = &self.texturing.elsewhere.get(at)?.worn;
                let (name, file) = of_worn(worn);
                (name, file, Some(Texture::Worn(worn.clone()).words()))
            }
            Tile::Listed(at) => {
                let set = self.texturing.listed.as_ref()?.sets.get(at)?;
                let words = Worn::inside(&set.files).map(|worn| Texture::Worn(worn).words());
                (shown(&set.name).into(), Some(set.file.clone()), words)
            }
        };
        // One from elsewhere is whole already.
        let file = root.zip(file).map(|(root, file)| root.join(file));
        let has_no_file = file.is_none();
        let picture = file.and_then(|file| self.texturing.look(file, PICTURE, window, cx));
        let glyph = Icon::Lucide("image");
        let picture = square(&key, picture, PICTURE, glyph, window, cx);
        let is_chosen = self.texturing.current.as_ref() == Some(&key);
        let is_hot = self.texturing.hot() == Some(&key);
        let part = |name: &str| SharedString::from(format!("{key}-{name}"));
        let ring = fade(part("chosen"), is_chosen, HOVER, window, cx);
        let mark = match tile {
            Tile::AsOpened if !is_layer => Some(Icon::Lucide("rotate-ccw")),
            Tile::Keep => Some(Icon::Plus),
            _ => None,
        };
        // A look without a picture is the colour it gives.
        let plain = tint.filter(|_| has_no_file);
        let plain = plain.map(|tint| div().absolute().inset_0().rounded(px(5.0)).bg(tint));
        let own = mark.map(|glyph| {
            let mark = div().size(px(22.0)).rounded_full().bg(colors.card);
            let mark = mark
                .flex()
                .items_center()
                .justify_center()
                .child(icon(glyph).size(px(13.0)).text_color(colors.text));
            let middle = div().absolute().inset_0().flex();
            middle.items_center().justify_center().child(mark)
        });
        let framed = div()
            .relative()
            .size(px(PICTURE))
            .child(picture)
            .children(plain)
            .children(own)
            .children((ring > 0.0).then(|| {
                let frame = div().absolute().inset(px(-3.0)).rounded(px(8.0));
                frame
                    .border_1()
                    .border_color(colors.ring_ink().opacity(ring))
            }));
        let said = match &words {
            Some(words) => format!("{name}, {words}"),
            None => name.to_string(),
        };
        let taken = key.clone();
        let element = div()
            .id(key.clone())
            .role(Role::ListItem)
            .aria_label(said)
            .aria_selected(is_chosen)
            .w_full()
            .h(px(TILE))
            .p(px(PAD))
            .rounded(radius::LIST_ROW)
            .cursor_pointer()
            .flex()
            .flex_col()
            .items_center()
            .on_click(cx.listener(move |view, _, _, cx| view.take_texture(taken.clone(), cx)))
            .child(framed)
            .child(
                div()
                    .w_full()
                    .mt(px(4.0))
                    .px(px(1.0))
                    .ui_text()
                    .text_size(px(11.0))
                    .line_height(px(14.0))
                    .text_color(if is_hot || is_chosen {
                        colors.text
                    } else {
                        colors.mute
                    })
                    .child(CutText::new(part("name"), name).two_lines()),
            );
        let element = selectable(element, is_hot, move |element, hover, hot| {
            element.bg(mix(colors.hover.opacity(hover), colors.sel, hot))
        });
        let kept = match tile {
            Tile::Look(at) => self.looking.kept().get(at).map(|look| look.file.clone()),
            _ => None,
        };
        let around = div()
            .id(part("around"))
            .w_full()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |view, event: &MouseDownEvent, window, cx| {
                    if let Some(file) = kept.clone() {
                        cx.stop_propagation();
                        view.open_kept_menu(file, event.position, window, cx);
                    }
                }),
            )
            .on_hover(cx.listener(move |view, is_there, _, cx| {
                view.point_at_texture(at, &key, *is_there, cx);
            }))
            .child(element);
        Some(around.into_any_element())
    }

    /// Why there is nothing to choose.
    fn no_texture_said(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let listed = self.texturing.listed.as_ref()?;
        let typed = self.texturing.input.read(cx).value();
        let (id, title) = match self.texturing.shelf.tiles.is_empty() {
            true => {
                let words = quoted_title(&typed);
                (
                    "no-texture-found",
                    format!("“{words}” is not in the textures"),
                )
            }
            false if listed.sets.is_empty() && typed.trim().is_empty() => {
                ("no-texture", "No texture in this folder".to_owned())
            }
            false => return None,
        };
        let title = SharedString::from(title);
        let said = div()
            .w_full()
            .ui_text()
            .text_size(px(13.0))
            .line_height(px(19.0))
            .text_color(palette(cx).mute)
            .child(title.clone());
        // Under the tiles that are always there.
        let above = match id {
            "no-texture" => {
                let groups = self.texturing.shelf.groups.iter();
                let lines: usize = groups.map(|(_, count)| count.div_ceil(3)).sum();
                120.0 + lines as f32 * (TILE + 40.0)
            }
            _ => 40.0,
        };
        let nothing = div()
            .id(id)
            .role(Role::Status)
            .aria_label(title)
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .pt(px(above))
            .px(space::MD)
            .text_center()
            .child(enter("no-texture-said", 0, said));
        Some(nothing.test_support().into_any_element())
    }
}

/// The picture of a texture in its place, or what is known of it until it is there. `glyph` stands
/// for one that has none.
fn square(
    id: &str,
    picture: Option<Shown>,
    side: f32,
    glyph: Icon,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let colors = palette(cx);
    let part = |name: &str| SharedString::from(format!("{id}-{name}"));
    let corner = px(if side < 24.0 { 4.0 } else { 5.0 });
    let is_being_made = matches!(
        picture,
        Some(Shown::Awaited {
            is_being_made: true
        })
    );
    let making = fade(part("making"), is_being_made, HOVER, window, cx);
    let (image, share, why) = match picture {
        Some(Shown::Picture(image, came)) => {
            let (share, is_coming) = since(came, ENTER, cx);
            if is_coming {
                window.request_animation_frame();
            }
            (Some(image), share, None)
        }
        Some(Shown::Unshown(_, why)) => (None, 0.0, Some(why)),
        _ => (None, 0.0, None),
    };
    let (glyph, ink) = match why {
        Some(_) => (Icon::Warning, colors.fail),
        None => (glyph, colors.faint),
    };
    let size = match side {
        ..24.0 => 10.0,
        ..60.0 => 15.0,
        _ => 18.0,
    };
    let empty = (share < 1.0).then(|| {
        let glyph = icon(glyph).flex_none().size(px(size));
        div()
            .size_full()
            .rounded(corner)
            .bg(colors.card2)
            .flex()
            .items_center()
            .justify_center()
            .child(glyph.text_color(ink.opacity(1.0 - making)))
    });
    let ring = (making > 0.0).then(|| {
        let ring = ProgressRing::unknown(part("making")).size(px(size));
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .opacity(making)
            .child(ring.label("Making the picture"))
    });
    let image = image.map(|image| {
        img(image)
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .object_fit(ObjectFit::Cover)
            .rounded(corner)
            .opacity(share)
    });
    let edge = div().absolute().inset_0().rounded(corner);
    let place: Stateful<Div> = div()
        .id(part("picture"))
        .relative()
        .flex_none()
        .size(px(side))
        .children(empty)
        .children(image)
        .children(ring)
        .child(edge.border_1().border_color(colors.line2));
    match why {
        Some(why) => tipped(place, shown(&why), side, window, cx).into_any_element(),
        None => place.into_any_element(),
    }
}
