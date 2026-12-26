//! The folders that were opened, when the window starts without one: it does not choose for its user, and reads
//! nothing until they do. The last one is the first, and the keys are on it.

use std::path::{Path, PathBuf};

use gpui_design_system::{
    Button, Icon, KeyList, ListRow, Listing, Placement, Type, enter, icon, palette,
};
use gpui_kit::{
    AnyElement, AppContext, Context, FocusHandle, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, ScrollHandle, Styled, TestSupportExt, Window, div, px,
};

use super::{Library, Page, text};

const WIDTH: f32 = 520.0;
/// What is around the list, from the top of the window to its foot: a small window scrolls it.
const AROUND: f32 = 160.0;
const LEAST: f32 = 60.0;

pub struct Recent {
    /// The disk has not answered yet.
    is_awaited: bool,
    folders: Vec<PathBuf>,
    chosen: usize,
    lines: Listing<PathBuf>,
    scroll: ScrollHandle,
    focus: FocusHandle,
}

impl Recent {
    pub fn new(cx: &mut Context<Library>) -> Self {
        Self {
            is_awaited: false,
            folders: Vec::new(),
            chosen: 0,
            lines: Listing::default(),
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
        }
    }

    /// Where the keyboard is when they are listed.
    pub(super) fn focus(&self) -> Option<&FocusHandle> {
        (!self.folders.is_empty()).then_some(&self.focus)
    }
}

impl Library {
    /// The window starts without a folder.
    pub fn list_recent(&mut self, cx: &mut Context<Self>) {
        self.recent.is_awaited = true;
        let reader = self.back.reader();
        cx.spawn(async move |library, cx| {
            let folders = cx.background_spawn(async move { reader.recent() }).await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                library.recent.is_awaited = false;
                library.recent.folders = folders;
                // One may have been chosen meanwhile.
                library.takes_focus |= matches!(library.page, Page::NoFolder);
                cx.notify();
            });
        })
        .detach();
    }

    /// None when there is nothing to list: the page says then that no folder is opened.
    pub(super) fn recent_page(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !matches!(self.page, Page::NoFolder) {
            return None;
        }
        if self.recent.is_awaited {
            return Some(div().flex_1().into_any_element());
        }
        if self.recent.folders.is_empty() {
            return None;
        }
        let colors = palette(cx);
        let title = div()
            .id("recent-title")
            .ui_text()
            .text_size(px(15.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.text)
            .child("Recent folders")
            .test_support();
        let button = Button::secondary("open-first", "Open folder")
            .tooltip("Open folder (Ctrl O)")
            .on_click(cx.listener(|library, _, _, cx| library.choose_folder(cx)));
        let head = div()
            .flex_none()
            .px(px(10.0))
            .flex()
            .items_center()
            .justify_between()
            .child(title)
            .child(button);
        let notice = self.notice.map(|notice| {
            div()
                .id("recent-notice")
                .px(px(10.0))
                .ui_text()
                .text_size(px(13.0))
                .text_color(colors.mute)
                .child(notice)
                .test_support()
        });
        let room = f32::from(window.viewport_size().height) - AROUND;
        let list = self.recent_list(room.max(LEAST), cx);
        let column = div()
            .w(px(WIDTH))
            .max_w_full()
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(head)
            .children(notice)
            .child(list);
        let page = div()
            .flex_1()
            .min_h_0()
            .flex()
            .items_center()
            .justify_center()
            .child(enter("recent-there", 0, column));
        Some(page.into_any_element())
    }

    fn recent_list(&mut self, height: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let now = cx.background_executor().now();
        let lines = self.recent.folders.iter();
        let lines = lines.map(|folder| (row_id(folder), folder.clone()));
        self.recent.lines.sync(lines, now, cx.reduce_motion());
        let rows = self.recent.lines.rows();
        let rows: Vec<(PathBuf, Placement)> =
            rows.map(|row| (row.value.clone(), row.placement)).collect();
        let faint = palette(cx).faint;
        let library = cx.weak_entity();
        let list = KeyList::new("recent", "Recent folders", &self.recent.scroll, px(height))
            .track_focus(&self.recent.focus)
            .chosen(Some(self.recent.chosen))
            .on_choose(move |to, _, cx| {
                let _ = library.update(cx, |library, cx| {
                    library.recent.chosen = to;
                    cx.notify();
                });
            });
        let chosen = self.recent.chosen;
        let rows = rows.into_iter().enumerate();
        let list = rows.fold(list, |list, (at, (folder, placement))| {
            let id = row_id(&folder);
            let name = text(folder.file_name().map_or(&*folder, Path::new));
            let row = ListRow::new(id.clone(), name)
                .leading(icon(Icon::Folder).text_color(faint))
                .line(text(&folder))
                .mono_line()
                .selected(at == chosen)
                .on_click(cx.listener(move |library, _, _, cx| library.open(folder.clone(), cx)));
            list.item(format!("{id}-item"), placement, row)
        });
        div()
            .on_key_down(cx.listener(|library, event: &KeyDownEvent, _, cx| {
                let key = &event.keystroke;
                if key.key != "enter" || key.modifiers.modified() {
                    return;
                }
                let recent = &library.recent;
                if let Some(folder) = recent.folders.get(recent.chosen).cloned() {
                    cx.stop_propagation();
                    library.open(folder, cx);
                }
            }))
            .child(list)
    }
}

pub(super) fn row_id(folder: &Path) -> String {
    format!("recent-{}", folder.display())
}
