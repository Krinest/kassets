//! The opened folder: its models in a column at the left, and the chosen one beside it. Then the
//! models that were opened from it, each alone in its tab.

mod again;
mod filing;
mod finding;
mod line;
#[cfg(test)]
mod tests;

use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::Duration;

use async_channel::Receiver;
use gpui_design_system::motion::{HOVER, Motion, PANEL};
use gpui_design_system::theme::radius;
use gpui_design_system::{
    Button, EmptyState, Icon, ListRow, PulsingLabel, Skeleton, Tabs, ToastStack, Type, fade,
    forget_overlays, icon, meta, palette, presence, pressable, tint, tipped,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, AnyWindowHandle, App, AppContext, ClickEvent, Context, Entity, FocusHandle,
    FontWeight, InteractiveElement, IntoElement, KeyBinding, ParentElement, PathPromptOptions,
    Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, actions,
    div, px,
};
use kassets_core::folder::Models;
use kassets_core::{Folder, ReadError, state};
use kassets_render::{Loaded, Loader};

use self::again::Again;
use self::filing::Filing;
use self::finding::{Find, Finding, pieces};
use super::choice::How;
use super::list::{Asked, LongList, ROW};
use super::rows::{Mark, Row, Rows};
use super::said::{self, Model, Page as Said};
use super::tabs::{Id, LIBRARY, OpenTabs};
use super::view::{Left, ModelView, Retry};
use crate::output::{message_line, shown};

actions!(
    kassets,
    [OpenFolder, NextTab, PreviousTab, CloseTab, UndoChange]
);

/// The width of the column.
const COLUMN: f32 = 300.0;

/// What is found within this time is shown at once: the list is not sorted again for each folder,
/// and a small one is there whole.
const TOGETHER: Duration = Duration::from_millis(50);

const NO_CHOOSER: &str = "No window to choose a folder opens on this desktop: start `ka <folder>`.";

pub struct Library {
    view: Entity<ModelView>,
    loader: Loader,
    again: Again,
    /// The file that keeps the last folder.
    state: Option<PathBuf>,
    page: Page,
    tabs: OpenTabs,
    /// Around the row of the tabs, which keeps the keyboard once it has it.
    strip: FocusHandle,
    rows: Rows,
    list: LongList,
    finding: Finding,
    filing: Filing,
    toasts: Entity<ToastStack>,
    /// How many models there are in the list.
    count: Entity<PulsingLabel>,
    /// The user chose or scrolled: what they look at stays in its place while the list fills.
    is_used: bool,
    unread: Vec<PathBuf>,
    is_cut: bool,
    /// Why another folder could not be chosen.
    notice: Option<&'static str>,
    /// The window of the desktop that chooses a folder is there.
    is_asking: bool,
    takes_focus: bool,
    _again: Subscription,
    _left: Subscription,
    _active: Subscription,
    /// The rows built since the start.
    #[cfg(test)]
    built: usize,
}

enum Page {
    NoFolder,
    Open(Open),
    /// It could not be opened.
    Refused(PathBuf, io::Error),
}

struct Open {
    path: PathBuf,
    /// None until the disk answers.
    folder: Option<Folder>,
    /// Every model is in the list.
    is_whole: bool,
    /// Dropped with the folder, which stops its reading.
    _reading: gpui_kit::Task<()>,
}

/// What the reading of a folder says.
enum News {
    Opened(Folder),
    Refused(io::Error),
    Found {
        rows: Vec<Row>,
        unread: Vec<PathBuf>,
        is_cut: bool,
    },
}

/// Ctrl O, Ctrl F, Ctrl Z and the keys of the tabs, wherever the keyboard is.
pub fn bind_keys(library: &Entity<Library>, window: AnyWindowHandle, cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-o", OpenFolder, None),
        KeyBinding::new("ctrl-f", Find, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-pagedown", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, None),
        KeyBinding::new("ctrl-pageup", PreviousTab, None),
        KeyBinding::new("ctrl-w", CloseTab, None),
        KeyBinding::new("ctrl-z", UndoChange, None),
    ]);
    let library = library.downgrade();
    let act = move |act: fn(&mut Library, &mut Window, &mut Context<Library>), cx: &mut App| {
        let library = library.clone();
        // The window is held while it gives a key.
        cx.defer(move |cx| {
            // It may be closed.
            let _ = window.update(cx, |_, window, cx| {
                let _ = library.update(cx, |library, cx| act(library, window, cx));
            });
        });
    };
    let [open, find, undo] = [act.clone(), act.clone(), act.clone()];
    let [next, previous] = [act.clone(), act.clone()];
    cx.on_action(move |_: &OpenFolder, cx| {
        open(|library, _, cx| library.choose_folder(cx), cx);
    });
    cx.on_action(move |_: &Find, cx| find(Library::find, cx));
    cx.on_action(move |_: &UndoChange, cx| {
        undo(
            |library, window, cx| {
                // A field that has nothing more to take back lets the keys go on.
                if !library.is_writing(window, cx) {
                    library.undo(cx);
                }
            },
            cx,
        );
    });
    cx.on_action(move |_: &NextTab, cx| {
        next(
            |library, window, cx| library.go(library.tabs.beside(1), window, cx),
            cx,
        );
    });
    cx.on_action(move |_: &PreviousTab, cx| {
        previous(
            |library, window, cx| library.go(library.tabs.beside(-1), window, cx),
            cx,
        );
    });
    cx.on_action(move |_: &CloseTab, cx| {
        act(
            |library, window, cx| library.close(library.tabs.shown(), window, cx),
            cx,
        );
    });
}

impl Library {
    /// The loader tells of each answer by [`Self::answered`].
    pub fn new(
        view: Entity<ModelView>,
        loader: Loader,
        state: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let again = cx.subscribe(&view, |this, _, _: &Retry, cx| this.ask(cx));
        let left = cx.subscribe(&view, |this, _, left: &Left, _| {
            this.tabs.keep(left.tab, &left.pose);
        });
        let active = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.came_back(cx);
            }
        });
        Self {
            view,
            loader,
            again: Again::default(),
            state,
            page: Page::NoFolder,
            tabs: OpenTabs::default(),
            strip: cx.focus_handle(),
            rows: Rows::default(),
            list: LongList::new("models", "Models", cx),
            finding: Finding::new(window, cx),
            filing: Filing::default(),
            toasts: cx.new(ToastStack::new),
            count: cx.new(|cx| PulsingLabel::new("", false, cx)),
            is_used: false,
            unread: Vec::new(),
            is_cut: false,
            notice: None,
            is_asking: false,
            takes_focus: false,
            _again: again,
            _left: left,
            _active: active,
            #[cfg(test)]
            built: 0,
        }
    }

    /// Opens a folder in place of the one that is there, whose tabs are closed.
    pub fn open(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let (say, news) = async_channel::unbounded();
        let (from, state) = (path.clone(), self.state.clone());
        let reading = async move {
            let folder = match Folder::open(&from) {
                Ok(folder) => folder,
                Err(error) => {
                    let _ = say.send(News::Refused(error)).await;
                    return;
                }
            };
            // An error means that nobody listens any more: another folder is opened.
            if say.send(News::Opened(folder.clone())).await.is_err() {
                return;
            }
            if let Some(state) = state {
                keep(&state, folder.root());
            }
            for Models { files, unread, cut } in folder.models_as_read() {
                let rows = files.into_iter().map(|file| Row::of(folder.root(), file));
                let found = News::Found {
                    rows: rows.collect(),
                    unread,
                    is_cut: cut,
                };
                if say.send(found).await.is_err() {
                    return;
                }
            }
        };
        cx.background_spawn(reading).detach();
        self.follow(path, news, cx);
    }

    /// Fills the list with what is found, until nothing more comes.
    fn follow(&mut self, path: PathBuf, news: Receiver<News>, cx: &mut Context<Self>) {
        let reading = cx.spawn(async move |this, cx| {
            while let Ok(first) = news.recv().await {
                cx.background_executor().timer(TOGETHER).await;
                let mut all = vec![first];
                while let Ok(more) = news.try_recv() {
                    all.push(more);
                }
                if this.update(cx, |this, cx| this.hear(all, cx)).is_err() {
                    return;
                }
            }
            // The window may be closed.
            let _ = this.update(cx, Self::end);
        });
        self.page = Page::Open(Open {
            path,
            folder: None,
            is_whole: false,
            _reading: reading,
        });
        self.rows = Rows::default();
        self.finding.leave();
        self.filing.leave();
        self.list.back_to_the_top();
        self.is_used = false;
        self.unread.clear();
        self.is_cut = false;
        self.notice = None;
        self.takes_focus = true;
        self.again.leave();
        self.tabs.close_all();
        let pose = self.tabs.pose(LIBRARY);
        self.view.update(cx, |view, cx| view.clear(pose, cx));
        self.say_count(cx);
        cx.notify();
    }

    /// How many models are read, then how many are in the list.
    fn say_count(&self, cx: &mut Context<Self>) {
        let is_whole = matches!(&self.page, Page::Open(open) if open.is_whole);
        let said = match self.rows.total() {
            _ if is_whole => self.rows.len().to_string(),
            0 => "Reading".to_owned(),
            total => format!("Reading {total}"),
        };
        self.count.update(cx, |count, cx| {
            count.set_text(said, cx);
            count.set_active(!is_whole, cx);
        });
    }

    fn hear(&mut self, news: Vec<News>, cx: &mut Context<Self>) {
        let Page::Open(open) = &mut self.page else {
            return;
        };
        let mut found = Vec::new();
        for news in news {
            match news {
                News::Opened(folder) => {
                    self.again.follow(&folder);
                    open.folder = Some(folder);
                }
                News::Refused(error) => {
                    // It is the last news: what follows them stops by itself.
                    self.page = Page::Refused(open.path.clone(), error);
                    self.count
                        .update(cx, |count, cx| count.set_active(false, cx));
                    return cx.notify();
                }
                News::Found {
                    rows,
                    unread,
                    is_cut,
                } => {
                    found.extend(rows);
                    self.unread.extend(unread);
                    self.is_cut |= is_cut;
                }
            }
        }
        if !found.is_empty() {
            self.add(found, cx);
        }
        cx.notify();
    }

    fn add(&mut self, mut found: Vec<Row>, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        for row in &mut found {
            row.arrived = Some(now);
        }
        let is_used = self.is_used || self.list.scrolled() > 0.0;
        let first = self.list.first();
        let in_sight = self.rows.get(first).filter(|_| is_used);
        let in_sight = in_sight.map(|row| row.place.clone());
        self.rows.add(found);
        if let Some(place) = in_sight
            && let Some(index) = self.rows.index_of(&place)
        {
            self.list.came_before(index - first);
        }
        self.say_count(cx);
        if self.rows.chosen().is_none() {
            self.show(0, How::Alone, cx);
        }
    }

    /// Every model is there.
    fn end(&mut self, cx: &mut Context<Self>) {
        let Page::Open(open) = &mut self.page else {
            return;
        };
        open.is_whole = true;
        self.say_count(cx);
        self.read_categories(cx);
        cx.notify();
    }

    /// Chooses a model in the library. The one the keys are on is shown, once it is read.
    fn show(&mut self, index: usize, how: How, cx: &mut Context<Self>) {
        if self.folder().is_none() {
            return;
        }
        if self.rows.choose(index, how) {
            self.show_chosen(cx);
        }
        cx.notify();
    }

    /// The keys are on another model of the library.
    fn show_chosen(&mut self, cx: &mut Context<Self>) {
        self.view.update(cx, |view, _| view.expect_another());
        self.ask(cx);
    }

    /// The model of the tab that is shown.
    fn wanted(&self) -> Option<&Row> {
        self.tabs.model().or_else(|| self.rows.chosen_row())
    }

    /// Asks for the model of the tab that is shown, even if it was read before.
    fn ask(&mut self, cx: &mut Context<Self>) {
        let (Some(folder), Some(row)) = (self.folder(), self.wanted()) else {
            return;
        };
        self.loader.ask(folder, &row.place.path);
        let name = row.name.clone();
        self.view.update(cx, |view, cx| view.expect(name, cx));
        self.again.choose();
    }

    fn folder(&self) -> Option<&Folder> {
        match &self.page {
            Page::Open(open) => open.folder.as_ref(),
            Page::NoFolder | Page::Refused(..) => None,
        }
    }

    /// The user chooses a model.
    fn choose(&mut self, index: usize, how: How, cx: &mut Context<Self>) {
        // The list is on its way out.
        if !self.tabs.is_library() {
            return;
        }
        self.is_used = true;
        self.show(index, how, cx);
        let now = cx.background_executor().now();
        self.list.bring(index, now, cx.reduce_motion());
    }

    /// Opens the model the keys are on in a tab, or shows the one it has already.
    fn open_chosen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.rows.chosen_row().filter(|_| self.tabs.is_library()) else {
            return;
        };
        if let Some(id) = self.tabs.of(&row.place.path) {
            return self.go(id, window, cx);
        }
        let id = self.tabs.open(row.clone());
        // It is what the library shows, or waits for: nothing is asked for, and nothing moves.
        let pose = self.view.update(cx, |view, cx| view.hand_over(id, cx));
        self.tabs.keep(LIBRARY, &pose);
        self.tabs.keep(id, &pose);
        self.give_keys(window, cx);
        cx.notify();
    }

    fn go(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        if id != self.tabs.shown() {
            self.tabs.show(id);
            self.turn_to_shown(window, cx);
        }
    }

    fn close(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        let is_shown = id == self.tabs.shown() && id != LIBRARY;
        self.tabs.close(id);
        if is_shown {
            self.turn_to_shown(window, cx);
        }
        cx.notify();
    }

    /// Another tab is shown than the one before.
    fn turn_to_shown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.tabs.shown();
        let pose = self.tabs.pose(id).clone();
        self.view.update(cx, |view, _| view.turn_to(id, pose));
        self.ask(cx);
        self.give_keys(window, cx);
        cx.notify();
    }

    /// The keyboard goes to what is shown, unless it changes the tabs.
    fn give_keys(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.strip.contains_focused(window, cx) {
            return;
        }
        let focus = match self.tabs.is_library() {
            true => self.list.focus.clone(),
            false => self.view.read(cx).focus.clone(),
        };
        window.focus(&focus, cx);
    }

    /// The loader has an answer.
    pub fn answered(&mut self, cx: &mut Context<Self>) {
        // Nothing when another one was asked for meanwhile.
        let Some(answer) = self.loader.take() else {
            return;
        };
        if !self.holds(answer.as_ref().err(), cx) {
            self.say(answer, cx);
        }
        self.look_if_due();
    }

    /// Shows the model that was asked for, or says why it cannot be.
    fn say(&mut self, answer: Result<Loaded, ReadError>, cx: &mut Context<Self>) {
        // It may be of the folder that was there before.
        let (Some(folder), Some(row)) = (self.folder(), self.wanted()) else {
            return;
        };
        let path = &row.place.path;
        let file = text(path.strip_prefix(folder.root()).unwrap_or(path));
        let (path, name) = (path.clone(), row.name.clone());
        let mark = match answer {
            Ok(loaded) => {
                self.again.read();
                let is_whole = said::missing(&loaded.facts).next().is_none();
                let model = Model::of(name, file, loaded);
                self.view.update(cx, |view, cx| view.show(model, cx));
                (!is_whole).then_some(Mark::Incomplete)
            }
            Err(error) => {
                let page = Said::unreadable(&name, file, &error);
                let is_gone = error.is_not_there();
                self.view.update(cx, |view, cx| {
                    // Its picture stays, if there is one.
                    if !(is_gone && view.say_gone(cx)) {
                        view.tell(page, cx);
                    }
                });
                self.refused(&error);
                Some(Mark::Unreadable)
            }
        };
        if self.rows.set_mark(path, mark) {
            cx.notify();
        }
    }

    pub fn choose_folder(&mut self, cx: &mut Context<Self>) {
        if self.is_asking {
            return;
        }
        self.is_asking = true;
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open".into()),
        });
        cx.spawn(async move |this, cx| {
            let answer = match answer.await {
                Ok(Ok(paths)) => Ok(paths.unwrap_or_default()),
                Ok(Err(error)) => Err(format!("{error:#}")),
                Err(_) => Err("no answer".into()),
            };
            // The window may be closed.
            let _ = this.update(cx, |this, cx| this.folder_chosen(answer, cx));
        })
        .detach();
    }

    /// The desktop answered: no path when the user changed their mind.
    fn folder_chosen(&mut self, answer: Result<Vec<PathBuf>, String>, cx: &mut Context<Self>) {
        self.is_asking = false;
        match answer {
            Ok(paths) => {
                if let Some(path) = paths.into_iter().next() {
                    self.open(path, cx);
                }
            }
            Err(error) => {
                message_line(
                    "warning",
                    None,
                    None,
                    &format!("no folder chooser: {error}"),
                );
                self.notice = Some(NO_CHOOSER);
                cx.notify();
            }
        }
    }

    /// What is missing from the list, or of what is known of it.
    fn missing(&self) -> Option<SharedString> {
        let unread = match self.unread.len() {
            0 => None,
            1 => Some("1 folder cannot be read.".to_owned()),
            many => Some(format!("{many} folders cannot be read.")),
        };
        let cut = self
            .is_cut
            .then_some("Too large or too deep: not all is listed.");
        let said = unread.as_deref().into_iter().chain(cut);
        let said: Vec<&str> = said.chain(self.filing.refused.as_deref()).collect();
        (!said.is_empty()).then(|| said.join(" ").into())
    }

    /// The page that takes the whole window when there is no list to show.
    fn blank(&self, cx: &mut Context<Self>) -> Option<EmptyState> {
        let open = |id: &'static str, label: &'static str, first: bool, cx: &mut Context<Self>| {
            let button = match first {
                true => Button::primary(id, label),
                false => Button::secondary(id, label),
            };
            let button = button.tooltip(format!("{label} (Ctrl O)"));
            button.on_click(cx.listener(|this, _, _, cx| this.choose_folder(cx)))
        };
        let notice = |page: EmptyState, or: Option<SharedString>| {
            let said = self.notice.map(SharedString::from).or(or);
            page.when_some(said, EmptyState::line)
        };
        Some(match &self.page {
            Page::NoFolder => {
                let page = EmptyState::new("no-folder", Icon::Folder, "No folder opened");
                notice(page, None).action(open("open-first", "Open folder", true, cx))
            }
            Page::Open(open_folder) if open_folder.is_whole && self.rows.total() == 0 => {
                let page = EmptyState::new("no-model", Icon::Folder, "No model in this folder");
                let expected = self.missing();
                let expected = expected.unwrap_or("Kassets opens FBX, GLB and glTF files.".into());
                notice(page.line(text(&open_folder.path)), Some(expected)).action(open(
                    "open-another",
                    "Open another folder",
                    false,
                    cx,
                ))
            }
            Page::Open(_) => return None,
            Page::Refused(path, error) => {
                let (title, why, again) = match error.kind() {
                    io::ErrorKind::NotFound => ("The folder is not there any more", None, true),
                    io::ErrorKind::NotADirectory => ("This is not a folder", None, false),
                    _ => (
                        "The folder cannot be read",
                        Some(error.to_string().into()),
                        true,
                    ),
                };
                let page = EmptyState::new("refused", Icon::Warning, title).line(text(path));
                let path = path.clone();
                notice(page, why)
                    .when(again, |page| {
                        let again = Button::secondary("open-again", "Try again");
                        page.action(again.on_click(
                            cx.listener(move |this, _, _, cx| this.open(path.clone(), cx)),
                        ))
                    })
                    .action(open("open-another", "Open another folder", false, cx))
            }
        })
    }

    fn column(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = palette(cx);
        let head = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .h(px(46.0))
            .pl(px(8.0))
            .pr(px(8.0))
            .child(self.folder_button(window, cx));
        let find = self.find_line(cx);
        let nothing = self.nothing_found(cx);
        let list = if self.rows.total() == 0 {
            let line = |id: &'static str, index: usize, width, height| {
                Skeleton::new((id, index)).w(px(width)).h(px(height))
            };
            let ghosts = (0..3).map(|index| {
                div()
                    .h(px(ROW))
                    .px(px(18.0))
                    .py(px(9.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(line("ghost-name", index, 120.0, 11.0))
                    .child(line("ghost-folder", index, 72.0, 9.0))
            });
            div().children(ghosts).into_any_element()
        } else {
            self.animate_arrivals(window, cx);
            let rows = cx.processor(|this, range: Range<usize>, window, cx| {
                let rows = range.filter_map(|index| this.row(index, window, cx));
                rows.collect::<Vec<_>>()
            });
            let library = cx.weak_entity();
            let on_ask = move |asked, window: &mut Window, cx: &mut App| {
                // It is what is drawn: it is there.
                let _ = library.update(cx, |this, cx| match asked {
                    Asked::Choose(index, how) => this.choose(index, how, cx),
                    Asked::Open => this.open_chosen(window, cx),
                });
            };
            let (count, chosen) = (self.rows.len(), self.rows.chosen_index());
            self.list
                .element(count, chosen, rows, Box::new(on_ask), window, cx)
        };
        let foot = self.notice.map(SharedString::from).or(self.missing());
        let is_said = foot.is_some();
        let foot = div()
            .id("foot")
            .flex()
            .gap(px(8.0))
            .px(px(18.0))
            .py(px(10.0))
            .ui_text()
            .text_size(px(12.0))
            .line_height(px(17.0))
            .text_color(colors.mute)
            .child(
                icon(Icon::Warning)
                    .flex_none()
                    .mt(px(2.0))
                    .size(px(13.0))
                    .text_color(colors.faint),
            )
            .child(div().flex_1().min_w_0().child(foot.unwrap_or_default()));
        div()
            .flex_none()
            .w(px(COLUMN))
            .h_full()
            .flex()
            .flex_col()
            .bg(colors.side)
            .border_r_1()
            .border_color(colors.line)
            .child(head)
            .child(find)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(list)
                    .children(nothing),
            )
            .child(presence("foot-shown", is_said, foot))
    }

    /// The row of the tabs. It is there with the library alone too: the picture does not move down
    /// when a model is opened.
    fn strip(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ids = self.tabs.ids();
        let shown = self.tabs.shown();
        let at = ids.iter().position(|id| *id == shown).unwrap_or(0);
        let mut tabs = Tabs::new("tabs", "Open models", at).tab("library", "Library");
        for (id, name) in ids[1..].iter().zip(self.tabs.names()) {
            tabs = tabs.tab(id.0.to_string(), name).closable();
        }
        let on = |act: fn(&mut Self, Id, &mut Window, &mut Context<Self>)| {
            let (library, ids) = (cx.weak_entity(), ids.clone());
            move |index: usize, window: &mut Window, cx: &mut App| {
                // It is what is drawn: it is there.
                let _ = library.update(cx, |this, cx| act(this, ids[index], window, cx));
            }
        };
        div()
            .id("tabs-around")
            .flex_none()
            .bg(palette(cx).rail)
            .track_focus(&self.strip)
            // A press, whatever the button, leaves the keyboard where it is.
            .capture_any_mouse_down(|_, window, _| window.prevent_default())
            .child(tabs.on_choose(on(Self::go)).on_close(on(Self::close)))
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

    /// Rows that have just come are fading in: one more image.
    fn animate_arrivals(&self, window: &mut Window, cx: &App) {
        let first = self.list.first();
        let height = f32::from(window.viewport_size().height);
        let mut in_sight = first..first + (height / ROW) as usize + 1;
        let arrives = |index| {
            let row: Option<&Row> = self.rows.get(index);
            row.is_some_and(|row| arrival(row, cx).1)
        };
        if in_sight.any(arrives) {
            window.request_animation_frame();
        }
    }

    fn row(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        #[cfg(test)]
        {
            self.built += 1;
        }
        let row = self.rows.get(index)?;
        let place = row.place.clone();
        let colors = palette(cx);
        let mark = self.rows.mark(&place).map(|mark| match mark {
            Mark::Unreadable => colors.fail,
            Mark::Incomplete => colors.wait,
        });
        // The letters that are found stand out from the rest of the name.
        let ink = match self.rows.query() {
            Some(_) => colors.mute,
            None => colors.text,
        };
        let ink = tint("name-ink", ink, HOVER, window, cx);
        let id = SharedString::from(format!("model-{}", place.path.to_string_lossy()));
        let element = ListRow::new(id, row.name.clone())
            // Without a mark, the name starts where the row does.
            .leading_wide(div())
            .decorate(move |element| {
                let element = element.h(px(ROW)).py(px(0.0)).pl(px(0.0));
                element.text_color(ink)
            })
            .when_some(row.folder.clone(), ListRow::line)
            .when_some(self.rows.query(), |element, query| {
                element.pieces(pieces(&row.name, &query.marks(&row.name)))
            })
            .trailing(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .children(mark.map(|color| {
                        let mark = icon(Icon::Warning);
                        mark.flex_none().size(px(14.0)).text_color(color)
                    }))
                    .child(meta(row.format, cx)),
            )
            .selected(self.rows.is_chosen(row))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                // Others may have come before it since it was drawn.
                let how = How::held(event.modifiers());
                if let Some(index) = this.rows.index_of(&place) {
                    this.choose(index, how, cx);
                }
                if event.click_count() == 2 && how == How::Alone {
                    this.open_chosen(window, cx);
                }
            }));
        let (shown, _) = arrival(row, cx);
        Some(div().opacity(shown).child(element).into_any_element())
    }
}

/// How much of a row is there, and whether it is still coming.
fn arrival(row: &Row, cx: &App) -> (f32, bool) {
    let Some(arrived) = row.arrived else {
        return (1.0, false);
    };
    let mut motion = Motion::settled(0.0);
    motion.play(0.0, 1.0, Duration::ZERO, PANEL, arrived, cx.reduce_motion());
    let now = cx.background_executor().now();
    (motion.value(now), motion.is_running(now))
}

/// The folder is opened anyway when this fails: it is only not found again at the next start.
fn keep(state: &Path, folder: &Path) {
    if let Err(error) = state::keep_last_folder(state, folder) {
        let what = format!("the last folder is not kept: {error}");
        message_line("warning", Some(&state.to_string_lossy()), None, &what);
    }
}

/// A path fit for the screen, whatever its bytes are.
fn text(path: &Path) -> SharedString {
    shown(&path.to_string_lossy()).into()
}

impl Render for Library {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = palette(cx);
        // The lists that are open say it again as they are drawn.
        forget_overlays(cx);
        if std::mem::take(&mut self.takes_focus) {
            let focus = self.list.focus.clone();
            // Once the list is there.
            window.defer(cx, move |window, cx| window.focus(&focus, cx));
        }
        let whole = div().size_full().flex().flex_col().bg(colors.bg);
        let blank = self.blank(cx);
        self.settle(blank.is_none(), window, cx);
        if let Some(blank) = blank {
            return whole.child(blank).child(self.toasts.clone());
        }
        // The list slides away when a tab takes its place, and is not there behind it.
        let is_library = self.tabs.is_library();
        let share = fade("column", is_library, PANEL, window, cx);
        let column = (is_library || share > 0.0).then(|| {
            div()
                .relative()
                .flex_none()
                .w(px(COLUMN * share))
                .h_full()
                .overflow_hidden()
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .right_0()
                        .h_full()
                        .child(self.column(window, cx)),
                )
        });
        whole
            // Those of the search and of the picture, but for what the list or the tabs have already
            // taken.
            .on_key_down(cx.listener(Self::key))
            .child(self.strip(cx))
            .child(
                div().flex_1().min_h_0().flex().children(column).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(self.line(window, cx))
                        .child(div().flex_1().min_h_0().child(self.view.clone())),
                ),
            )
            .child(self.toasts.clone())
    }
}
