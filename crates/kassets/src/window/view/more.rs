//! The menu at the end of a bar: what the bar has no room for, each with its word, its key and whether it
//! is on. The bar under the picture and the line over it have each their own, and say what is in it for
//! each image: see [`bar`](crate::window::bar::bar).

use std::mem;

use gpui_design_system::popover::Toggle;
use gpui_design_system::{Align, Button, Icon, ListAnchor, MenuItem, Popover};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, SharedString, Styled, Window, div, px,
};

use super::ModelView;
use crate::window::bar::{Does, Offered};

/// The button of the bar under the picture. A line of it is this and the id of the button it stands for.
const BAR: &str = "bar-more";
/// The width of the list: the longest word, its key and its mark.
const WIDTH: f32 = 210.0;

/// What the menu has in place of something that had no room.
pub struct Line {
    /// That of what it stands for. Its line is the id of the menu, `-` and this.
    pub id: &'static str,
    pub word: SharedString,
    /// What it is now, under its word.
    pub detail: Option<SharedString>,
    /// As a tooltip writes it.
    pub key: Option<SharedString>,
    /// None for what does something once.
    pub is_on: Option<bool>,
    /// Why it does nothing now.
    pub why_not: Option<SharedString>,
    pub act: Does,
}

impl From<Offered> for Line {
    fn from(offered: Offered) -> Self {
        Self {
            id: offered.id,
            word: offered.word.into(),
            detail: None,
            key: Some(offered.key),
            is_on: offered.is_on,
            why_not: offered.why_not,
            act: offered.act,
        }
    }
}

pub struct More {
    /// That of its button.
    id: &'static str,
    popover: Entity<Popover>,
    /// What the lists of its lines open under.
    anchor: ListAnchor,
    is_open: bool,
    /// What the bar had no room for in the last image, in its order.
    lines: Vec<Line>,
    list: FocusHandle,
    /// The line the keys are on.
    at: usize,
}

impl More {
    pub fn new(id: &'static str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (button, lines) = (cx.weak_entity(), cx.weak_entity());
        let popover = cx.new(|cx| {
            Popover::new(
                format!("{id}-list"),
                move |is_open, toggle, _, cx| {
                    // The bar draws it: it is there.
                    let drawn = button.update(cx, |more, _| more.button(is_open, toggle));
                    drawn.unwrap_or_else(|_| div().into_any_element())
                },
                move |_, cx| {
                    let drawn = lines.update(cx, Self::list);
                    drawn.unwrap_or_else(|_| div().into_any_element())
                },
                cx,
            )
            .align(Align::End)
            .label("More")
        });
        cx.observe_in(&popover, window, |more, _, window, cx| {
            more.turned(window, cx);
        })
        .detach();
        Self {
            id,
            popover,
            anchor: ListAnchor::new(Align::End),
            is_open: false,
            lines: Vec::new(),
            list: cx.focus_handle(),
            at: 0,
        }
    }

    /// At the end of the bar, while something is in it.
    pub fn in_bar(&self) -> AnyElement {
        self.anchor.around(self.popover.clone()).into_any_element()
    }

    /// Its button, for the lists of what it holds to open under it.
    pub fn anchor(&self) -> &ListAnchor {
        &self.anchor
    }

    /// What the bar has just had no room for.
    pub fn keep(&mut self, lines: Vec<Line>, window: &mut Window, cx: &mut Context<Self>) {
        // Its button is gone with what was in it. Once this image is made: it is being drawn.
        if lines.is_empty() && self.is_open {
            cx.defer_in(window, |more, window, cx| {
                let popover = more.popover.clone();
                popover.update(cx, |popover, cx| popover.close(window, cx));
            });
        }
        self.lines = lines;
    }

    fn button(&self, is_open: bool, toggle: Toggle) -> AnyElement {
        // The popover gives its trigger a focus that the Tab key passes by.
        let focus = toggle.focus().clone().tab_stop(true);
        Button::icon(self.id, Icon::More, "More")
            .tooltip_hidden(is_open)
            .expanded(is_open)
            .track_focus(&focus)
            .on_click(move |_, window, cx| toggle.call(window, cx))
            .into_any_element()
    }

    fn list(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let lines = self.lines.iter().enumerate().map(|(at, line)| {
            let item = MenuItem::new(format!("{}-{}", self.id, line.id), line.word.clone())
                // Each has the room of the mark: the keys are one under the other.
                .checked(line.is_on.unwrap_or(false))
                .marked(at == self.at);
            let item = match &line.key {
                Some(key) => item.note(key.clone()),
                None => item,
            };
            let item = match &line.detail {
                Some(detail) => item.detail(detail.clone()),
                None => item,
            };
            match &line.why_not {
                Some(why) => item.disabled(why.clone()),
                None => {
                    let (act, popover) = (line.act.clone(), self.popover.clone());
                    // Away from the bar, which what it does may change. Closed first: it gives the
                    // keyboard back to the button, which a list that opens under it then takes.
                    item.on_click(move |window, cx| {
                        popover.update(cx, |popover, cx| popover.close(window, cx));
                        act(window, cx);
                    })
                }
            }
        });
        let lines: Vec<MenuItem> = lines.collect();
        div()
            .w(px(WIDTH))
            .flex()
            .flex_col()
            .track_focus(&self.list)
            .on_key_down(cx.listener(Self::key))
            .children(lines)
            .into_any_element()
    }

    /// The list has just opened, or closed.
    fn turned(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_open = self.popover.read(cx).is_open();
        if mem::replace(&mut self.is_open, is_open) == is_open {
            return;
        }
        if is_open {
            self.at = 0;
            window.focus(&self.list, cx);
        }
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.lines.len();
        if !self.list.is_focused(window) || event.keystroke.modifiers.modified() || count == 0 {
            return;
        }
        let at = self.at.min(count - 1);
        match event.keystroke.key.as_str() {
            "down" => self.at = (at + 1) % count,
            "up" => self.at = (at + count - 1) % count,
            "enter" | "space" => {
                let Some(line) = self.lines.get(at).filter(|it| it.why_not.is_none()) else {
                    return;
                };
                let (act, popover) = (line.act.clone(), self.popover.clone());
                popover.update(cx, |popover, cx| popover.close(window, cx));
                // Once the bar is not being changed any more: what it does changes it.
                window.defer(cx, move |window, cx| act(window, cx));
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl ModelView {
    pub(super) fn new_bar_menu(window: &mut Window, cx: &mut Context<Self>) -> Entity<More> {
        let more = cx.new(|cx| More::new(BAR, window, cx));
        // What it shows is drawn with the view.
        cx.observe(&more, |_, _, cx| cx.notify()).detach();
        more
    }

    /// At the end of the bar, while something is in it.
    pub(super) fn more_in_bar(&self, cx: &App) -> AnyElement {
        self.bar_menu.read(cx).in_bar()
    }

    /// What the bar has just had no room for.
    pub(super) fn keep_more(
        &mut self,
        offered: Vec<Offered>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let lines = offered.into_iter().map(Line::from).collect();
        self.bar_menu
            .update(cx, |more, cx| more.keep(lines, window, cx));
    }
}
