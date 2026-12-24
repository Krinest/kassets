//! The models in the column: a list, or a grid once it is wide. Only what is in sight is built, and
//! its pictures are the first ones asked for.

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_design_system::motion::PANEL;
use gpui_design_system::{Button, Icon, KeyList, ListKeys, SplitChange};
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, ElementId, FocusHandle, IntoElement, Modifiers,
    ParentElement, ScrollHandle, Styled, Window, canvas, div, point, px,
};

use super::{Library, Page};
use crate::window::choice::How;
use crate::window::item::{GAP, Item, ROW, Tiles, picture_width, since};
use crate::window::rows::Row;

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
    /// The number of the model that the list holds in its place when others come or go.
    anchor: Option<usize>,
    /// That one left: for one image, this other one, the first, takes its place under its number.
    heir: Option<(usize, usize)>,
    /// How many models a line had in the last image, and the height of one.
    lines: (usize, f32),
    /// What was laid out for this image.
    seen: Rc<RefCell<Vec<Seen>>>,
}

struct Seen {
    index: usize,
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
            anchor: None,
            heir: None,
            lines: (1, ROW),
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

    /// Some models of the list, which was in this order, left it: what is in sight stays there. The
    /// kit does it as long as the one it holds is in the list, and else the next one stands for it.
    /// Not the chosen one, which would be brought into sight.
    pub fn lose(&mut self, order: &[usize], left: &HashSet<usize>, chosen: Option<usize>) {
        let held = self.heir.or(self.anchor.map(|anchor| (anchor, anchor)));
        let Some((holder, held)) = held.filter(|(holder, _)| left.contains(holder)) else {
            return;
        };
        let Some(at) = order.iter().position(|one| *one == holder) else {
            return;
        };
        let stays = |one: &&usize| !left.contains(one) && Some(**one) != chosen;
        let next = order[at..].iter().find(stays);
        let next = next.or_else(|| order[..at].iter().rev().find(stays));
        self.heir = next.map(|next| (*next, held));
    }

    #[cfg(test)]
    pub fn scroll_to(&self, y: f32) {
        self.scroll.set_offset(point(px(0.0), px(-y)));
    }

    /// Shows this model first, wherever the chosen one is.
    fn put(&mut self, index: usize) {
        self.back_to_the_top();
        let (columns, height) = self.lines;
        let down = (index / columns) as f32 * height;
        self.scroll.set_offset(point(px(0.0), px(-down)));
    }

    /// The chosen model comes into sight, if it is not there.
    pub fn bring_chosen(&mut self) {
        self.is_aside = false;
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

impl Library {
    /// The list, in a column of this width.
    pub(super) fn models(&mut self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        self.list.seen.borrow_mut().clear();
        let tiles = self.widths.is_grid().then(|| Tiles::of(width - 2.0 * SIDE));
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
        let library = cx.weak_entity();
        let item = move |index, window: &mut Window, cx: &mut App| {
            // It is what is drawn: it is there.
            let item = library.update(cx, |this, cx| this.item(index, tiles, window, cx));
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
        let (order, epoch) = (self.rows.order(), self.list.epoch);
        let heir = self.list.heir.take();
        let key = move |index: usize| {
            let number = order[index];
            let held = heir.filter(|(heir, _)| *heir == number);
            let number = held.map_or(number, |(_, held)| held);
            ElementId::Integer((epoch << 32) | number as u64)
        };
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
        let library = cx.weak_entity();
        // After the list, which has then laid out its models.
        let sighted = canvas(
            move |_, window, cx| {
                let _ = library.update(cx, |this, _| this.sighted(window));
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
        tiles: Option<Tiles>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        #[cfg(test)]
        {
            self.built += 1;
        }
        let row = self.rows.get(index)?;
        let now = cx.background_executor().now();
        let width = picture_width(tiles) * window.scale_factor();
        let picture =
            (self.pictures.as_mut()).map(|pictures| pictures.look(&row.place.path, width, now));
        let item = Item {
            row,
            query: self.rows.query(),
            mark: self.rows.mark(&row.place),
            picture,
            is_chosen: self.rows.is_chosen(row),
            is_current: self.rows.chosen() == Some(&row.place),
        };
        let place = row.place.clone();
        let on_click = cx.listener(move |this, event: &ClickEvent, window, cx| {
            let how = How::held(event.modifiers());
            // Others may have come before it since it was drawn.
            if let Some(index) = this.rows.index_of(&place) {
                this.choose(index, how, cx);
            }
            if event.click_count() == 2 && how == How::Alone {
                this.open_chosen(window, cx);
            }
        });
        let element = item.draw(tiles, on_click, window, cx);
        let (share, is_coming) = since(row.arrived, PANEL, cx);
        if is_coming {
            window.request_animation_frame();
        }
        let seen = self.list.seen.clone();
        let look = canvas(
            move |bounds, window, _| {
                let shown = window.content_mask().bounds.intersect(&bounds).size.height;
                seen.borrow_mut().push(Seen {
                    index,
                    is_visible: shown > px(0.0),
                    is_whole: shown > bounds.size.height - px(1.0),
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
        // Said in full: after the item, its own place would be one line lower.
        let look = look.absolute().top_0().left_0().size_full();
        Some(around.child(element).child(look).into_any_element())
    }

    /// Once every model is there, the list goes back to where it was left, unless someone was there
    /// before. What it held may have changed: its place is the one of a model.
    fn go_back(&mut self) {
        let is_whole = matches!(&self.page, Page::Open(open) if open.is_whole);
        if !is_whole {
            return;
        }
        let is_untouched = self.is_untouched();
        let Some(first) = self.back.first.take().filter(|_| is_untouched) else {
            return;
        };
        let row = self.rows.find(&first);
        match row.and_then(|row| self.rows.index_of(&row.place)) {
            Some(index) => self.list.put(index),
            None => self.list.bring_chosen(),
        }
    }

    /// The first model in sight. None when the list is at its top.
    pub(super) fn first_in_sight(&self) -> Option<&Row> {
        let (columns, height) = self.list.lines;
        // A line that is there but for a pixel is whole.
        let line = ((self.list.scrolled() + 1.0) / height) as usize;
        self.rows.get(line * columns).filter(|_| line > 0)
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
    fn sighted(&mut self, window: &mut Window) {
        let mut seen = self.list.seen.take();
        let chosen = self.rows.chosen_index();
        self.list.has_chosen = seen
            .iter()
            .any(|it| it.is_whole && Some(it.index) == chosen);
        let in_sight = || seen.iter().filter(|it| it.is_visible).map(|it| it.index);
        let held =
            chosen.filter(|chosen| !self.list.is_aside && in_sight().any(|it| it == *chosen));
        let held = held.or(in_sight().min());
        let held = held.and_then(|index| self.rows.get(index));
        self.list.anchor = held.map(|row| row.number);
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
        let rows = rows.filter(|row| !self.is_absent(row));
        let paths: Vec<PathBuf> = rows.map(|row| row.place.path.clone()).collect();
        let Some(pictures) = &mut self.pictures else {
            return;
        };
        pictures.in_sight(paths);
        if pictures.end(window) {
            window.request_animation_frame();
        }
    }

    /// From the list to the grid, or back. Whether there is a grid.
    pub(super) fn turn(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        if !self.widths.has_grid() || !self.tabs.is_library() {
            return false;
        }
        self.widths.turn(window.viewport_size().width.into());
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
