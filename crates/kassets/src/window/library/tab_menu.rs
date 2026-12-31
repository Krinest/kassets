//! What a tab offers by a right click, or by the Menu key and Shift F10 on the one that is shown: to close
//! it, the others, or all of them.

use gpui_design_system::Menu;
use gpui_kit::{App, AppContext, Context, Pixels, Point, Window};

use super::Library;
use crate::window::tabs::{Id, LIBRARY};

impl Library {
    /// `at` is where it hangs from.
    pub(super) fn open_tab_menu(
        &mut self,
        id: Id,
        at: Point<Pixels>,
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
        menu.update(cx, |menu, cx| menu.open_at(Some(at), window, cx));
        self.tab_menu = Some(menu);
        cx.notify();
    }
}
