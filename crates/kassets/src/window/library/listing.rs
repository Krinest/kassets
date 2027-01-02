//! The models in the column: a list, or a grid once it is wide. Only what is in sight is built, and
//! its pictures are the first ones asked for.

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_design_system::motion::PANEL;
use gpui_design_system::{
    Button, Carry, GroupHeading, Icon, KeyList, ListKeys, SplitChange, TreeNode, Type, icon,
    palette,
};
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, Context, ElementId, FocusHandle, InteractiveElement,
    IntoElement, Modifiers, MouseButton, MouseDownEvent, ParentElement, Pixels, ScrollHandle,
    SharedString, Styled, Window, canvas, div, point, px,
};
use kassets_core::solids::grouped;

use super::column::{Entry, Models};
use super::{Library, Page};
use crate::output::shown;
use crate::window::choice::{At, How};
use crate::window::item::{Branch, GAP, Item, ROW, Tiles, picture_width, since};
use crate::window::rows::{Line, Part, Row};
use crate::window::widths;

/// Of the name of a category in the list, which stays over its models.
const HEADING: f32 = 32.0;
/// On each side of the list.
const SIDE: f32 = 8.0;

/// Where the list is, and what of it is in sight.
pub struct List {
    pub focus: FocusHandle,
    /// The keys of the search that move in it.
    pub keys: ListKeys,
    scroll: ScrollHandle,
    /// Goes up when the list starts again from its top: it then looks for no row where it was.
    epoch: u64,
    /// The chosen model may be out of sight, and is not brought there: the list is not told of it.
    is_aside: bool,
    /// Whether the chosen model was whole in the last image.
    has_chosen: bool,
    /// Where it was then.
    pub(super) chosen_at: Option<Bounds<Pixels>>,
    /// Those that are carried together: the chosen ones.
    together: Rc<[usize]>,
    /// How many models a line had in the last image, and the height of one.
    lines: (usize, f32),
    /// The first row in sight in the last image.
    top: usize,
    /// What was laid out for this image.
    seen: Rc<RefCell<Vec<Seen>>>,
}

struct Seen {
    index: usize,
    bounds: Bounds<Pixels>,
    /// Not only near what is in sight.
    is_visible: bool,
    is_whole: bool,
}

impl List {
    pub fn new(cx: &App) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            keys: ListKeys::new(),
            scroll: ScrollHandle::new(),
            epoch: 0,
            is_aside: false,
            has_chosen: false,
            chosen_at: None,
            together: Rc::default(),
            lines: (1, ROW),
            top: 0,
            seen: Rc::default(),
        }
    }

    /// How far it is scrolled down, in pixels.
    pub fn scrolled(&self) -> f32 {
        -f32::from(self.scroll.offset().y)
    }

    /// The first row in sight.
    #[cfg(test)]
    pub fn first(&self) -> usize {
        (self.scrolled() / ROW) as usize
    }

    /// Shows its first models, wherever the chosen one is.
    pub fn back_to_the_top(&mut self) {
        self.scroll.set_offset(point(px(0.0), px(0.0)));
        self.epoch += 1;
        self.is_aside = true;
    }

    /// Stays where it is, and follows none of its models: they changed places.
    pub fn stay(&mut self) {
        self.epoch += 1;
        self.is_aside = true;
    }

    /// It was scrolled so far when it was left.
    pub fn scroll_to(&self, down: f32) {
        self.scroll.set_offset(point(px(0.0), px(-down)));
    }

    /// The chosen model comes into sight, if it is not there.
    pub fn bring_chosen(&mut self) {
        self.is_aside = false;
    }

    /// The same, also when the list is not drawn before a tab is left.
    pub fn bring_chosen_back(&mut self) {
        self.is_aside = false;
        self.has_chosen = true;
    }

    /// The chosen model stays where it is, in sight or not.
    pub fn leave_chosen(&mut self) {
        self.is_aside = true;
    }

    /// It was not drawn, and comes back where it was left.
    pub fn come_back(&mut self) {
        self.is_aside = !self.has_chosen;
    }
}

/// Beside the name of a model that is gone, over its variants.
fn not_there(cx: &App) -> impl IntoElement + use<> {
    div()
        .ui_text()
        .text_size(px(11.5))
        .text_color(palette(cx).wait)
        .child("Not there")
}

/// The rows of the list as objects that hold others, in bands under their tiles when there are tiles
/// for them.
fn as_a_tree(
    list: KeyList,
    lines: Rc<[Line]>,
    small: Option<Tiles>,
    cx: &Context<Library>,
) -> KeyList {
    let nodes = lines.clone();
    let node = move |index: usize| match (nodes[index].at.under, nodes[index].unfolded) {
        (Some(_), _) => TreeNode::leaf(2),
        (None, Some(is_unfolded)) => TreeNode::branch(1, is_unfolded),
        (None, None) => TreeNode::leaf(1),
    };
    let (library, folds) = (cx.weak_entity(), lines.clone());
    let on_fold = move |index: usize, is_unfolded: bool, _: &mut Window, cx: &mut App| {
        // It is what is drawn: it is there.
        let object = folds[index].at.number;
        let _ = library.update(cx, |this, cx| this.fold(object, is_unfolded, cx));
    };
    let list = list.tree(node, on_fold);
    let Some(small) = small else {
        return list;
    };
    let library = cx.weak_entity();
    let heading = move |index: usize, _: &mut Window, cx: &mut App| {
        let object = lines[index].at.number;
        let library = library.upgrade();
        let name = library.and_then(|it| it.read(cx).rows.of_number(object).map(Row::said));
        let name = name.unwrap_or_default();
        let sign = icon(Icon::Lucide("component")).size(px(12.0));
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(sign.text_color(palette(cx).faint))
            .child(format!("{name} · made of"))
    };
    list.band(px(small.least), px(small.height()))
        .band_heading(heading)
}

/// Where else a model is, in the words of its row: two names, or how many there are.
fn within(users: &[&Row], is_under_one: bool) -> Option<SharedString> {
    let what = match users {
        [] => return None,
        [one] => one.said().to_string(),
        [one, other] => format!("{} · {}", one.said(), other.said()),
        many if is_under_one => format!("{} others", grouped(many.len() as u64)),
        many => format!("{} models", grouped(many.len() as u64)),
    };
    let word = if is_under_one { "also in" } else { "in" };
    Some(format!("{word} {what}").into())
}

impl Library {
    /// The list, in a column of this width.
    pub(super) fn models(&mut self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        self.list.seen.borrow_mut().clear();
        self.list.together = self.rows.chosen_numbers().into();
        let inside = width - 2.0 * SIDE;
        let tiles = self.widths.is_grid().then(|| Tiles::of(inside));
        let small = self.widths.is_grid().then(|| Tiles::of_pieces(inside));
        // A model may be in sight as an object and as a piece: it has one picture for both.
        let wide = picture_width(tiles);
        self.list.lines = match tiles {
            Some(tiles) => {
                let width = f32::from(self.list.scroll.bounds().size.width);
                let columns = (width + GAP) / (tiles.least + GAP);
                ((columns as usize).max(1), tiles.height() + GAP)
            }
            None => (1, ROW),
        };
        // Its lines are those of the last image, which may be of another width.
        let laid_out = f32::from(self.list.scroll.bounds().size.width);
        if tiles.is_none() || (laid_out - (width - 2.0 * SIDE)).abs() < 2.0 {
            self.go_back();
        }
        // One that folds away is drawn from here for a moment, once the list does not have it any more.
        let (lines, epoch) = (self.rows.lines(), self.list.epoch);
        let (library, drawn) = (cx.weak_entity(), lines.clone());
        let item = move |index: usize, window: &mut Window, cx: &mut App| {
            // It is what is drawn: it is there.
            let line = drawn[index];
            let own = match line.at.under {
                Some(_) => small,
                None => tiles,
            };
            let item = library.update(cx, |this, cx| {
                this.item(index, line, (own, wide), window, cx)
            });
            item.ok()
                .flatten()
                .unwrap_or_else(|| div().into_any_element())
        };
        let library = cx.weak_entity();
        let on_choose = move |index, held: Modifiers, window: &mut Window, cx: &mut App| {
            // Of those held, only Shift chooses by the keys.
            if !held.control {
                let how = How::held(held);
                let _ = library.update(cx, |this, cx| this.asked(index, how, window, cx));
            }
        };
        let keys = lines.clone();
        let key = move |index: usize| ElementId::Integer((epoch << 32) | keys[index].key as u64);
        let chosen = self.rows.chosen_index().filter(|_| !self.list.is_aside);
        let height = tiles.map_or(ROW, |tiles| tiles.height());
        let list = KeyList::new("models", "Models", &self.list.scroll, None)
            .track_focus(&self.list.focus)
            .moved_by(&self.list.keys)
            .chosen(chosen)
            .on_choose_with(on_choose)
            .uniform_rows(self.rows.len(), px(height), key, item);
        let list = match tiles {
            Some(tiles) => list.tiles(px(tiles.least), px(GAP)),
            None => list,
        };
        let list = match self.rows.is_tree() {
            true => as_a_tree(list, lines, small, cx),
            false => list,
        };
        let groups = self.rows.groups();
        let list = match groups.is_empty() {
            true => list,
            false => {
                let kinds = self.filing.shelf.list();
                let name = |at: usize| match self.rows.part() {
                    Part::Variants => {
                        let model = self.rows.of_number(at);
                        let name = model.map(Row::said).unwrap_or_default();
                        (name, model.is_some_and(|row| row.is_lost))
                    }
                    Part::Corrected => (self.scaling.groups[at].clone(), false),
                    _ => (shown(&kinds[at].name).into(), false),
                };
                let names = groups.iter().map(|(at, _)| name(*at));
                let names: Vec<(SharedString, bool)> = names.collect();
                let heading = move |at: usize, _: &mut Window, cx: &mut App| {
                    let (name, is_lost) = names[at].clone();
                    let heading = GroupHeading::new(name);
                    match is_lost {
                        // The heading of the kit has no name that is struck: the rows under it do.
                        true => heading.trailing(not_there(cx)),
                        false => heading,
                    }
                };
                let sizes: Vec<usize> = groups.iter().map(|(_, count)| *count).collect();
                list.groups(palette(cx).side, sizes, heading)
            }
        };
        let library = cx.weak_entity();
        // After the list, which has then laid out its models.
        let sighted = canvas(
            move |_, window, cx| {
                let _ = library.update(cx, |this, cx| this.sighted(window, cx));
            },
            |_, (), _, _| {},
        );
        div()
            .size_full()
            .px(px(SIDE))
            .child(list)
            .child(sighted.absolute().size_0())
            .into_any_element()
    }

    fn item(
        &mut self,
        index: usize,
        line: Line,
        (tiles, wide): (Option<Tiles>, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        #[cfg(test)]
        {
            self.built += 1;
        }
        let row = self.rows.of_number(line.at.number)?;
        // Not when it folds away.
        let is_there = self.rows.line(index).is_some_and(|it| it.at == line.at);
        let now = cx.background_executor().now();
        let width = wide * window.scale_factor();
        let path = &row.place.path;
        let variant = row.place.variant.clone();
        let picture = self.pictures.as_mut().map(|pictures| match &variant {
            Some(file) => self.varying.shots.look(&(path.clone(), file.clone())),
            None => pictures.look(path, width, now),
        });
        let naming = self.varying.naming.as_ref().filter(|it| it.is_row);
        let is_named = naming.is_some_and(|it| it.on.model == *path && it.on.of.variant == variant);
        let id = self.rows.id_of(line.at)?;
        let naming = is_named
            .then(|| self.naming_field(format!("{id}-naming"), cx))
            .flatten();
        let on_count = cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.list_variants_of(line.at, cx);
        });
        // Those that are found come from everywhere.
        let is_mixed = self.rows.query().is_some()
            && matches!(
                self.column_entry(),
                Entry::Objects | Entry::All | Entry::Favourites
            );
        let number = line.at.number;
        let on_fold = cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.fold(number, line.unfolded == Some(false), cx);
        });
        let branch = self.rows.is_tree().then(|| match line.at.under {
            Some(_) => Branch::Piece {
                times: line.times,
                is_last: line.is_last,
            },
            None => Branch::Object {
                pieces: self.rows.count_pieces(number),
                is_unfolded: line.unfolded == Some(true),
            },
        });
        let shelf = &self.filing.shelf;
        let at = shelf.of().get(row.number).copied().flatten();
        let at = at.filter(|_| is_mixed);
        let category = at.map(|at| shown(&shelf.list()[at].name).into());
        let item = Item {
            id,
            row,
            branch,
            within: within(&self.rows.placed_in(line), line.at.under.is_some()),
            category,
            query: self.rows.query(),
            // What was wrong was of its model, which is said to be gone.
            mark: self
                .rows
                .mark(&row.place)
                .filter(|_| variant.is_none() || !row.is_lost),
            picture,
            is_tried: match &variant {
                Some(file) => self.kept.is_tried_on(path, Some(file)),
                None => self.kept.unkept(path).is_some(),
            },
            is_chosen: self.rows.is_chosen(row),
            is_current: is_there && self.rows.chosen_index() == Some(index),
            // A variant is of its model, which says it.
            placed: self
                .rows
                .placed_of(path)
                .map(|it| &it.placed)
                .filter(|placed| variant.is_none() && !placed.is_empty())
                .cloned(),
            naming,
            on_count: Box::new(on_count),
            on_fold: Box::new(on_fold),
        };
        let carried = match self.rows.count_chosen() > 1 && self.rows.is_chosen(row) {
            true => (self.list.together.clone(), "models".into()),
            false => (Rc::from([row.number]), row.name.clone()),
        };
        let on_click = cx.listener(move |this, event: &ClickEvent, window, cx| {
            let how = How::held(event.modifiers());
            // Others may have come before it since it was drawn.
            if let Some(index) = this.rows.index_at(line.at) {
                this.choose(index, how, cx);
            }
            if event.click_count() == 2 && how == How::Alone {
                this.open_chosen(window, cx);
            }
        });
        let element = item.draw(tiles, on_click, window, cx);
        let element = match row.is_lost || variant.is_some() {
            // Nothing is changed of one that is not in the folder, and a variant goes nowhere without
            // its model.
            true => element,
            false => {
                let (models, label) = carried;
                let id = SharedString::from(format!("carry-{}", line.key));
                let count = models.len();
                let carry = Carry::new(id, Models(models), label).count(count);
                carry.child(element).into_any_element()
            }
        };
        let (share, is_coming) = since(row.arrived, PANEL, cx);
        if is_coming {
            window.request_animation_frame();
        }
        let seen = self.list.seen.clone();
        let is_cut = !self.rows.groups().is_empty();
        let heading = px(if is_cut { HEADING } else { 0.0 });
        let look = canvas(
            move |bounds, window, _| {
                if !is_there {
                    return;
                }
                let mask = window.content_mask().bounds;
                let shown = mask.intersect(&bounds).size.height;
                let clear = mask.top() + heading;
                seen.borrow_mut().push(Seen {
                    index,
                    bounds,
                    is_visible: shown > px(0.0),
                    is_whole: shown > bounds.size.height - px(1.0)
                        && bounds.top() > clear - px(1.0),
                });
            },
            |_, (), _, _| {},
        );
        let left = row
            .leaving
            .map_or((0.0, false), |at| since(Some(at), PANEL, cx));
        if left.1 {
            window.request_animation_frame();
        }
        let around = div().relative().w_full().opacity(share * (1.0 - left.0));
        let is_variant = variant.is_some();
        let on_right = cx.listener(move |this, event: &MouseDownEvent, window, cx| {
            cx.stop_propagation();
            let Some(index) = this.rows.index_at(line.at) else {
                return;
            };
            let is_chosen = this
                .rows
                .get(index)
                .is_some_and(|it| this.rows.is_chosen(it));
            // One of several is for all of them.
            if !is_chosen || is_variant {
                this.choose(index, How::Alone, cx);
            }
            match is_variant {
                true => this.menu_of_chosen(event.position, window, cx),
                false => this.open_model_menu(event.position, window, cx),
            }
        });
        let around = around.on_mouse_down(MouseButton::Right, on_right);
        // Said in full: after the item, its own place would be one line lower.
        let look = look.absolute().top_0().left_0().size_full();
        Some(around.child(element).child(look).into_any_element())
    }

    /// Once every model is there, the list goes back to where it was left, unless someone was there
    /// before. What it held may have changed: its place is the one of a model.
    fn go_back(&mut self) {
        let is_whole = matches!(&self.page, Page::Open(open) if open.is_whole);
        // The categories say in which order they are, and the entry which ones.
        if self.column.coming.is_some()
            || !is_whole
            || !(self.filing.is_known() || self.filing.refused.is_some())
        {
            return;
        }
        let is_untouched = self.is_untouched();
        let Some(first) = self.back.first.take().filter(|_| is_untouched) else {
            return;
        };
        let row = self.rows.find(&first);
        match row.and_then(|row| self.rows.index_of(&row.place)) {
            // What is unfolded in a grid takes room that the list alone knows.
            Some(_) if self.has_bands() => self.list.bring_chosen(),
            Some(index) => {
                let down = self.down_to(index);
                self.list.back_to_the_top();
                self.list.scroll_to(down);
            }
            None => self.list.bring_chosen(),
        }
    }

    /// Whether what an object holds is in a band under its tile.
    fn has_bands(&self) -> bool {
        self.widths.is_grid() && self.rows.is_tree()
    }

    /// The first model in sight, or the object it is under. None when the list is at its top.
    pub(super) fn first_in_sight(&self) -> Option<&Row> {
        let index = match self.has_bands() {
            true => self.list.top,
            false => self.first_laid_out()?,
        };
        let line = self.rows.line(index).filter(|_| index > 0)?;
        self.rows.of_number(line.at.under.unwrap_or(line.at.number))
    }

    fn first_laid_out(&self) -> Option<usize> {
        // A line that is there but for a pixel is whole.
        let (columns, height) = self.list.lines;
        let down = self.list.scrolled() + 1.0;
        let blocks = self.blocks();
        let (first, count, top) = blocks.into_iter().rfind(|(_, _, top)| *top <= down)?;
        let line = ((down - top) / height) as usize;
        let line = line.min(count.div_ceil(columns).saturating_sub(1));
        Some(first + line * columns)
    }

    /// How far the list is scrolled when this model is the first in sight.
    pub(super) fn down_to(&self, index: usize) -> f32 {
        let (columns, height) = self.list.lines;
        let mut blocks = self.blocks().into_iter();
        let block = blocks.rfind(|(first, ..)| *first <= index);
        block.map_or(0.0, |(first, _, top)| {
            top + ((index - first) / columns) as f32 * height
        })
    }

    /// The groups of the list, or the whole of it: the index of the first model of each, how many
    /// it has, and where it is.
    fn blocks(&self) -> Vec<(usize, usize, f32)> {
        let (columns, height) = self.list.lines;
        let groups = self.rows.groups();
        if groups.is_empty() {
            return vec![(0, self.rows.len(), 0.0)];
        }
        let gap = if self.widths.is_grid() { GAP } else { 0.0 };
        let (mut first, mut top) = (0, 0.0);
        let blocks = groups.iter().map(|(_, count)| {
            let block = (first, *count, top);
            first += count;
            top += HEADING + count.div_ceil(columns) as f32 * height - gap;
            block
        });
        blocks.collect()
    }

    /// The keys ask for a model.
    fn asked(&mut self, index: usize, how: How, window: &Window, cx: &mut Context<Self>) {
        // The list was not told of the chosen one: it counted from its first model, or its last.
        let index = match self.rows.chosen_index().filter(|_| self.list.is_aside) {
            Some(chosen) if self.rows.query().is_none() => chosen,
            _ if self.is_finding(window, cx) && !self.has_told() => 0,
            _ => index,
        };
        self.choose(index, how, cx);
    }

    /// Whether the list knows which of its models is the chosen one.
    fn has_told(&self) -> bool {
        !self.list.is_aside && self.rows.chosen_index().is_some()
    }

    /// The list is laid out: what is in sight is known.
    fn sighted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut seen = self.list.seen.take();
        let chosen = self.rows.chosen_index();
        self.list.has_chosen = seen
            .iter()
            .any(|it| it.is_whole && Some(it.index) == chosen);
        let at = seen.iter().find(|it| Some(it.index) == chosen);
        self.list.chosen_at = at.map(|it| it.bounds);
        let visible = seen.iter().filter(|it| it.is_visible).map(|it| it.index);
        self.list.top = visible.min().unwrap_or_default();
        if self.varying.naming.as_ref().is_some_and(|it| it.is_row) && at.is_none() {
            // Its row is out of sight, and the field with it.
            self.varying.naming = None;
        }
        if self.list.is_aside && self.list.has_chosen {
            self.list.is_aside = false;
            window.request_animation_frame();
        }
        // On its way out for the tab of a model, it asks for nothing more.
        if !self.tabs.is_library() {
            seen.clear();
        }
        seen.sort_by_key(|it| (!it.is_visible, it.index));
        let rows = seen.iter().filter_map(|it| self.rows.get(it.index));
        // A model of several rows has one picture.
        let mut had = HashSet::new();
        let rows = rows.filter(|row| had.insert(row.number));
        // A variant whose model is gone keeps the picture it had.
        let (lost, rows): (Vec<_>, Vec<_>) = rows.partition(|row| {
            let is_variant = row.place.variant.is_some();
            is_variant && self.is_absent(row) && self.moving.only(&row.place.path).is_none()
        });
        let lost = lost
            .into_iter()
            .filter_map(|row| Some((row.place.path.clone(), row.place.variant.clone()?)));
        let lost: Vec<_> = lost.collect();
        let is_there = |row: &&Row| row.place.variant.is_some() || !self.is_absent(row);
        let rows = rows.into_iter().filter(is_there);
        let places = rows.map(|row| (row.place.path.clone(), row.place.variant.clone()));
        let (variants, models): (Vec<_>, Vec<_>) = places.partition(|(_, file)| file.is_some());
        let paths: Vec<PathBuf> = models.into_iter().map(|(path, _)| path).collect();
        let variants = variants.into_iter();
        let variants = variants.filter_map(|(path, file)| Some((path, file?)));
        let is_grid = self.widths.is_grid();
        self.varying.shots.in_sight(variants.collect(), is_grid);
        self.varying.shots.stay(lost);
        let paths = self.with_put_first(paths);
        let Some(pictures) = &mut self.pictures else {
            return;
        };
        pictures.in_sight(paths);
        if pictures.end(window) {
            window.request_animation_frame();
        }
        self.shots_go_on(cx);
    }

    /// The count of a model leads to its variants: the list over the view, once it is shown.
    pub(super) fn list_variants_of(&mut self, row: At, cx: &mut Context<Self>) {
        if let Some(index) = self.rows.index_at(row) {
            self.choose(index, How::Alone, cx);
            let model = self.rows.of_number(row.number);
            self.varying.opens = model.map(|row| row.place.path.clone());
            cx.notify();
        }
    }

    /// Unfolds an object of the list, or folds it.
    fn fold(&mut self, object: usize, is_unfolded: bool, cx: &mut Context<Self>) {
        self.is_used = true;
        let before = self.rows.chosen().cloned();
        self.relist(cx, |rows| rows.fold(object, is_unfolded));
        if self.rows.chosen() != before.as_ref() {
            // It was on one of its pieces.
            self.list.bring_chosen();
        }
    }

    /// Unfolds the object the keys are on, or folds the one that is unfolded, also from what is under it.
    /// Whether there is one.
    pub(super) fn turn_fold(&mut self, cx: &mut Context<Self>) -> bool {
        let line = self.rows.chosen_index();
        let Some(line) = line.and_then(|index| self.rows.line(index)) else {
            return false;
        };
        match (line.at.under, line.unfolded) {
            (Some(object), _) => self.fold(object, false, cx),
            (None, Some(is_unfolded)) => self.fold(line.at.number, !is_unfolded, cx),
            (None, None) => return false,
        }
        true
    }

    /// From the list to the grid, or back. Whether there is a grid.
    pub(super) fn turn(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        if !self.widths.has_grid() || !self.tabs.is_library() || self.is_checking() {
            return false;
        }
        let whole = f32::from(window.viewport_size().width);
        self.widths.turn(whole - widths::column(whole));
        cx.notify();
        true
    }

    /// The line between the list and the picture moves.
    pub(super) fn resize(&mut self, change: SplitChange, cx: &mut Context<Self>) {
        let is_done = matches!(change, SplitChange::Done(_));
        self.widths.resize(change.size().into(), is_done);
        cx.notify();
    }

    /// The button that turns the list into a grid.
    pub(super) fn turn_button(&self, cx: &mut Context<Self>) -> Option<Button> {
        let (glyph, tooltip) = match self.widths.is_grid() {
            true => ("layout-list", "List (G)"),
            false => ("layout-grid", "Grid (G)"),
        };
        let button = Button::icon("layout", Icon::Lucide(glyph), tooltip);
        let button = button.on_click(cx.listener(|this, _, window, cx| {
            this.turn(window, cx);
        }));
        self.widths.has_grid().then_some(button)
    }
}
