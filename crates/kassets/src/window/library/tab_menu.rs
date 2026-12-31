//! What a tab offers by a right click, or by the Menu key and Shift F10 once the row of the tabs has the
//! keyboard: to close it, the others, or all of them.

use gpui_design_system::Menu;
use gpui_kit::{
    App, AppContext, Context, Entity, KeyDownEvent, Modifiers, MouseButton, MouseDownEvent,
    MouseUpEvent, Pixels, PlatformInput, Point, Window,
};

use super::Library;
use crate::window::tabs::{Id, LIBRARY};

#[derive(Default)]
pub struct TabMenu {
    pub(super) menu: Option<Entity<Menu>>,
    /// Where the right button was pressed, until it is known on which tab.
    asked: Option<Point<Pixels>>,
}

impl Library {
    /// The right button was pressed on the row of the tabs. The kit says on which tab only for the
    /// middle one: it is told of that one too, and [`Self::close_or_offer`] hears which tab it is.
    pub(super) fn tabs_pressed(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        let position = event.position;
        self.tab_menu.asked = Some(position);
        let library = cx.weak_entity();
        // The window is not told of a press while it is telling of another.
        window.defer(cx, move |window, cx| {
            let button = MouseButton::Middle;
            let pressed = MouseDownEvent {
                button,
                position,
                click_count: 1,
                ..MouseDownEvent::default()
            };
            let released = MouseUpEvent {
                button,
                position,
                click_count: 1,
                ..MouseUpEvent::default()
            };
            window.dispatch_event(PlatformInput::MouseDown(pressed), cx);
            window.dispatch_event(PlatformInput::MouseUp(released), cx);
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                // Nobody heard: it is the library, or beside the tabs.
                if let Some(at) = library.tab_menu.asked.take() {
                    library.open_tab_menu(LIBRARY, Some(at), window, cx);
                }
            });
        });
    }

    /// The kit asks to close a tab, or says where the right button was pressed.
    pub(super) fn close_or_offer(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        match self.tab_menu.asked.take() {
            Some(at) => self.open_tab_menu(id, Some(at), window, cx),
            None => self.close(id, window, cx),
        }
    }

    /// A key that the row of the tabs did not take.
    pub(super) fn tabs_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (key, held) = (event.keystroke.key.as_str(), event.keystroke.modifiers);
        if key == "menu" && !held.modified() || key == "f10" && held == Modifiers::shift() {
            cx.stop_propagation();
            self.open_tab_menu(self.tabs.shown(), None, window, cx);
        }
    }

    /// `at` is where it hangs from. None for under the row of the tabs.
    fn open_tab_menu(
        &mut self,
        id: Id,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let library = cx.weak_entity();
        let pick = |act: fn(&mut Self, Id, &mut Window, &mut Context<Self>)| {
            let library = library.clone();
            move |window: &mut Window, cx: &mut App| {
                // The window may be closed.
                let _ = library.update(cx, |library, cx| act(library, id, window, cx));
            }
        };
        let close = pick(Self::close);
        let others = pick(|library, id, window, cx| library.close_tabs(Some(id), window, cx));
        let all = pick(|library, _, window, cx| library.close_tabs(None, window, cx));
        let is_any = self.tabs.models().next().is_some();
        let has_others = self.tabs.models().any(|(other, _)| other != id);
        let menu = cx.new(|cx| {
            let menu = Menu::new("tab-more", "Tab", cx).context();
            let menu = menu.entry("tab-close", "Close", None, close);
            let menu = match id == LIBRARY {
                true => menu.disabled("The library stays"),
                false => menu.detail("Ctrl W"),
            };
            let menu = menu.entry("tab-close-others", "Close the others", None, others);
            let menu = match has_others {
                true => menu,
                false => menu.disabled("There is no other"),
            };
            let menu = menu.entry("tab-close-all", "Close all", None, all);
            match is_any {
                true => menu.detail("Ctrl Shift W"),
                false => menu.disabled("No model has a tab"),
            }
        });
        menu.update(cx, |menu, cx| menu.open_at(at, window, cx));
        self.tab_menu.menu = Some(menu);
        cx.notify();
    }
}
