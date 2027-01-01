//! The menu at the end of the bar: what the bar has no room for, each with its word, its key and whether it
//! is on. The bar says what is in it, for each image: see [`bar`](crate::window::bar::bar).

use std::mem;

use gpui_design_system::popover::Toggle;
use gpui_design_system::{Align, Button, Icon, MenuItem, Popover};
use gpui_kit::{
    AnyElement, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Styled, Window, div, px,
};

use super::ModelView;
use crate::window::bar::Offered;

/// Its button. A line of it is this and the id of the button it stands for.
const MORE: &str = "bar-more";
/// The width of the list: the longest word, its key and its mark.
const WIDTH: f32 = 210.0;

pub struct BarMenu {
    popover: Entity<Popover>,
    is_open: bool,
    /// What the bar had no room for in the last image, in its order.
    offered: Vec<Offered>,
    list: FocusHandle,
    /// The line the keys are on.
    at: usize,
}

impl BarMenu {
    pub fn new(window: &mut Window, cx: &mut Context<ModelView>) -> Self {
        let (button, lines) = (cx.weak_entity(), cx.weak_entity());
        let popover = cx.new(|cx| {
            Popover::new(
                format!("{MORE}-list"),
                move |is_open, toggle, _, cx| {
                    // The view draws it: it is there.
                    let drawn = button.update(cx, |view, _| view.more_button(is_open, toggle));
                    drawn.unwrap_or_else(|_| div().into_any_element())
                },
                move |_, cx| {
                    let drawn = lines.update(cx, ModelView::more_list);
                    drawn.unwrap_or_else(|_| div().into_any_element())
                },
                cx,
            )
            .align(Align::End)
            .label("More")
        });
        cx.observe_in(&popover, window, |view, _, window, cx| {
            view.more_turned(window, cx);
        })
        .detach();
        Self {
            popover,
            is_open: false,
            offered: Vec::new(),
            list: cx.focus_handle(),
            at: 0,
        }
    }
}

impl ModelView {
    /// At the end of the bar, while something is in it.
    pub(super) fn more_in_bar(&self) -> AnyElement {
        let popover = self.bar_menu.popover.clone();
        div().flex_none().child(popover).into_any_element()
    }

    /// What the bar has just had no room for.
    pub(super) fn keep_more(
        &mut self,
        offered: Vec<Offered>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Its button is gone with what was in it. Once this image is made: it is being drawn.
        if offered.is_empty() && self.bar_menu.is_open {
            cx.defer_in(window, |view, window, cx| {
                let popover = view.bar_menu.popover.clone();
                popover.update(cx, |popover, cx| popover.close(window, cx));
            });
        }
        self.bar_menu.offered = offered;
    }

    fn more_button(&self, is_open: bool, toggle: Toggle) -> AnyElement {
        // The popover gives its trigger a focus that the Tab key passes by.
        let focus = toggle.focus().clone().tab_stop(true);
        Button::icon(MORE, Icon::More, "More")
            .tooltip_hidden(is_open)
            .expanded(is_open)
            .track_focus(&focus)
            .on_click(move |_, window, cx| toggle.call(window, cx))
            .into_any_element()
    }

    fn more_list(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let menu = &self.bar_menu;
        let lines = menu.offered.iter().enumerate().map(|(at, offered)| {
            let line = MenuItem::new(format!("{MORE}-{}", offered.id), offered.word)
                .note(offered.key.clone())
                // Each has the room of the mark: the keys are one under the other.
                .checked(offered.is_on.unwrap_or(false))
                .marked(at == menu.at);
            match &offered.why_not {
                Some(why) => line.disabled(why.clone()),
                None => {
                    let (act, popover) = (offered.act.clone(), menu.popover.clone());
                    // Away from the view, which what it does may change.
                    line.on_click(move |window, cx| {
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
            .track_focus(&menu.list)
            .on_key_down(cx.listener(Self::more_key))
            .children(lines)
            .into_any_element()
    }

    /// The list has just opened, or closed.
    fn more_turned(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let menu = &mut self.bar_menu;
        let is_open = menu.popover.read(cx).is_open();
        if mem::replace(&mut menu.is_open, is_open) == is_open {
            return;
        }
        if is_open {
            menu.at = 0;
            window.focus(&menu.list, cx);
        }
        cx.notify();
    }

    fn more_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let menu = &mut self.bar_menu;
        let count = menu.offered.len();
        if !menu.list.is_focused(window) || event.keystroke.modifiers.modified() || count == 0 {
            return;
        }
        let at = menu.at.min(count - 1);
        match event.keystroke.key.as_str() {
            "down" => menu.at = (at + 1) % count,
            "up" => menu.at = (at + count - 1) % count,
            "enter" | "space" => {
                let Some(offered) = menu.offered.get(at).filter(|it| it.why_not.is_none()) else {
                    return;
                };
                let (act, popover) = (offered.act.clone(), menu.popover.clone());
                popover.update(cx, |popover, cx| popover.close(window, cx));
                // Once the view is not being changed any more: what it does changes it.
                window.defer(cx, move |window, cx| act(window, cx));
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}
