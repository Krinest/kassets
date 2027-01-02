//! The opened folder: its models in a column at the left, and the chosen one beside it. Then the
//! models that were opened from it, each alone in its tab.

mod acting;
mod again;
mod all_exports;
pub mod back;
mod behind;
mod checking;
mod closing;
mod column;
mod engine;
mod exports;
mod filing;
mod finding;
mod following;
mod giving;
mod guests;
mod inscribing;
mod kept;
mod limiting;
mod line;
mod listing;
mod looks;
mod newer;
mod pixels;
mod placing;
mod putting;
mod recent;
mod references;
mod retrying;
mod scaling;
mod scripts;
mod setting;
mod shelf;
mod shots;
mod sizing;
mod starting;
mod tab_menu;
#[cfg(test)]
mod tests;
mod unsaved;
mod variants;
mod views;
mod waiting;
mod written;

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_channel::Receiver;
use gpui_design_system::motion::PANEL;
use gpui_design_system::{
    Button, EmptyState, Icon, Menu, PulsingLabel, Skeleton, Split, Tabs, Toast, ToastStack, Type,
    fade, icon, keys_held, look, palette, presence, presence_of, toast,
};
use gpui_kit::base::input::{Redo, Undo};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, AnyWindowHandle, App, AppContext, Context, Entity, FocusHandle, InteractiveElement,
    IntoElement, KeyBinding, ParentElement, PathPromptOptions, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, TestSupportExt, Window, actions, div, px,
};
use kassets_core::Folder;
use kassets_core::exports::Filed;
use kassets_core::folder::Models;
use kassets_core::pixels::Filter;
use kassets_core::solids::grouped;
use kassets_core::state::FolderState;
use kassets_core::trials::Listed;
use kassets_core::unsaved::Listed as Typed;
use kassets_render::{Loaded, Loader, Unread};

use self::again::Again;
use self::all_exports::AllExports;
use self::back::{Back, Keeper};
use self::behind::Behind;
use self::checking::Checks;
use self::closing::Closing;
use self::column::{Column, Entry, HEAD};
use self::engine::ForEngine;
use self::exports::Exporting;
use self::filing::Filing;
use self::finding::{Find, Finding};
use self::following::Following;
use self::giving::Moving;
use self::guests::Guests;
use self::kept::Kept;
use self::limiting::Limiting;
use self::line::Lined;
use self::listing::List;
use self::looks::Styling;
use self::newer::Newer;
use self::putting::Putting;
use self::recent::Recent;
use self::references::Referring;
use self::retrying::Retrying;
use self::scaling::Scaling;
use self::scripts::Placing;
use self::setting::Making;
use self::sizing::Sizing;
use self::starting::Starting;
use self::variants::{Listing, Varying};
use self::views::Viewing;
use self::waiting::Waiting;
use super::choice::How;
use super::item::ROW;
use super::number_in_place;
use super::pictures::Pictures;
use super::rows::{Mark, Row, Rows};
use super::said::{self, Model, Page as Said, Wrong};
use super::tabs::{Id, LIBRARY, OpenTabs};
use super::trials::Way;
use super::view::{
    AboutLook, Ask, BreakUp, FindMoves, Give, Keep, KeepPixels, Left, ModelView, NeedsRoom,
    NoteMotions, OnLimits, OnReference, OnSizes, OnView, OpenPlaced, OpenSource, PutDown, Resize,
    Retry, RunScripts, Save, StopRun, TakeBack, ThrowAll, Trouble, WantMotions, WriteSettings,
    size_keys,
};
use super::widths::{self, Widths};
use crate::output::{message_line, shown};

actions!(
    kassets,
    [
        OpenFolder,
        NextTab,
        PreviousTab,
        CloseTab,
        CloseTabs,
        TurnSide,
        UndoChange,
        RedoChange,
        KeepChanges,
        KeepAsNew,
        NewScript
    ]
);

/// How the engine calls what has the keyboard when it is a field, or a text.
const FIELD: &str = "Input";

/// What is found within this time is shown at once: the list is not sorted again for each folder,
/// and a small one is there whole.
const TOGETHER: Duration = Duration::from_millis(50);

const NO_CHOOSER: &str = "No window to choose a folder opens on this desktop: start `ka <folder>`.";

pub struct Library {
    view: Entity<ModelView>,
    loader: Loader,
    again: Again,
    back: Back,
    /// Whether Kassets was updated under the window.
    behind: Behind,
    /// The version of Kassets, and a newer one of its channel.
    newer: Newer,
    following: Following,
    page: Page,
    tabs: OpenTabs,
    /// Around the row of the tabs, which keeps the keyboard once it has it.
    strip: FocusHandle,
    /// What the tab that was pressed last offers.
    tab_menu: Option<Entity<Menu>>,
    rows: Rows,
    list: List,
    /// None when they cannot be made: there is then only the list, without any.
    pictures: Option<Pictures>,
    /// How wide the list is.
    widths: Widths,
    /// Goes up when a folder comes back: what moves from a tab to another then does not.
    openings: u64,
    finding: Finding,
    filing: Filing,
    /// What is tried on the models, for the disk and for the tabs.
    kept: Kept,
    /// What the disk refused.
    retrying: Retrying,
    /// The question of a tab that is closed.
    closing: Closing,
    /// How the model of a script is made.
    making: Making,
    /// The variants of the models, and what can be taken back.
    varying: Varying,
    /// The models that are gone and have variants, and where they may be.
    moving: Moving,
    /// The looks of the parts.
    styling: Styling,
    /// The views of the project.
    viewing: Viewing,
    /// The limits of the project, and what is known of the models to judge.
    limiting: Limiting,
    /// The references of the project, and the pictures that are read.
    referring: Referring,
    /// How the project says its textures look.
    pixels: pixels::Reading,
    /// What gives a model back as its file.
    sizing: Sizing,
    /// The menu of the line over the picture.
    lined: Lined,
    /// The sizes of several models at once, and what corrects them.
    scaling: Scaling,
    /// What the model is compared with.
    guests: Guests,
    putting: Putting,
    /// The files made from the script that is looked at.
    exporting: Exporting,
    /// What the project gives an engine.
    engine: ForEngine,
    /// The script that is about to be started.
    starting: Starting,
    /// The texts whose script is gone.
    waiting: Waiting,
    /// A script that is opened as an occurrence was placed, until its model is there.
    placing: Option<Placing>,
    recent: Recent,
    /// The categories, at the left of the list.
    column: Column,
    /// What is wrong with the models of the folder.
    checks: Checks,
    /// The exports of the whole project.
    all_exports: AllExports,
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
    _trouble: Subscription,
    _left: Subscription,
    _keep: Subscription,
    _give: Subscription,
    _looks: Subscription,
    _views: Subscription,
    _limits: Subscription,
    _references: Subscription,
    _pixels: Subscription,
    _sizes: Subscription,
    _several: Subscription,
    _save: Subscription,
    _write: Subscription,
    _take_back: Subscription,
    _throw: Subscription,
    _run: Subscription,
    _stop: Subscription,
    _note: Subscription,
    _find_moves: Subscription,
    _want: Subscription,
    _breaks: Subscription,
    _room: Subscription,
    _source: Subscription,
    _placed: Subscription,
    _guests: Subscription,
    _putting: Subscription,
    _active: Subscription,
    _changed: Subscription,
    _sized: Subscription,
    _closed: Subscription,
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
    /// The folder, and how it was left.
    Opened(Folder, Option<Box<FolderState>>),
    /// How its project says that textures look, or why that is not known.
    Pixels(Result<Filter, String>),
    Refused(io::Error),
    /// The texts that are not saved, and the scripts of them that are gone.
    Typed(Typed, BTreeSet<PathBuf>),
    /// The models something is tried on.
    Tried(Listed),
    /// Their variants.
    Varied(Listing),
    /// The files that are exports, as far as a glance says.
    Filed(Filed),
    /// Whether the folder has a script that gives a model: its files are apart from the start then.
    Scripted(bool),
    Found {
        rows: Vec<Row>,
        unread: Vec<PathBuf>,
        is_cut: bool,
    },
}

/// Ctrl O, Ctrl N, Ctrl F, Ctrl E, Ctrl S, Ctrl Z, what does again and the keys of the tabs, wherever
/// the keyboard is.
pub fn bind_keys(library: &Entity<Library>, window: AnyWindowHandle, cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-o", OpenFolder, None),
        KeyBinding::new("ctrl-n", NewScript, None),
        KeyBinding::new("ctrl-f", Find, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-pagedown", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, None),
        KeyBinding::new("ctrl-pageup", PreviousTab, None),
        KeyBinding::new("ctrl-w", CloseTab, None),
        KeyBinding::new("ctrl-shift-w", CloseTabs, None),
        KeyBinding::new("ctrl-e", TurnSide, None),
        KeyBinding::new("ctrl-z", UndoChange, None),
        KeyBinding::new("ctrl-shift-z", RedoChange, None),
        KeyBinding::new("ctrl-y", RedoChange, None),
        // Said after those of the window, or they would come first: a field has its own history.
        KeyBinding::new("ctrl-z", Undo, Some(FIELD)),
        KeyBinding::new("ctrl-shift-z", Redo, Some(FIELD)),
        KeyBinding::new("ctrl-y", Redo, Some(FIELD)),
        KeyBinding::new("ctrl-s", KeepChanges, None),
        KeyBinding::new("ctrl-shift-s", KeepAsNew, None),
    ]);
    cx.bind_keys(number_in_place::keys());
    cx.bind_keys(size_keys());
    let library = library.downgrade();
    let act = move |act: fn(&mut Library, &mut Window, &mut Context<Library>), cx: &mut App| {
        let library = library.clone();
        // The window is held while it gives a key.
        cx.defer(move |cx| {
            // It may be closed.
            let _ = window.update(cx, |_, window, cx| {
                let _ = library.update(cx, |library, cx| {
                    // What is asked comes first.
                    if !library.closing.is_asked() && !library.waiting.is_open() {
                        act(library, window, cx);
                    }
                });
            });
        });
    };
    let [open, find, undo] = [act.clone(), act.clone(), act.clone()];
    let [redo, turn, close_all] = [act.clone(), act.clone(), act.clone()];
    let [next, previous] = [act.clone(), act.clone()];
    let [keep, keep_as_new, start] = [act.clone(), act.clone(), act.clone()];
    cx.on_action(move |_: &OpenFolder, cx| {
        open(|library, _, cx| library.choose_folder(cx), cx);
    });
    cx.on_action(move |_: &NewScript, cx| {
        start(
            |library, window, cx| {
                if !library.is_writing(window, cx) {
                    library.ask_for_a_name(window, cx);
                }
            },
            cx,
        );
    });
    cx.on_action(move |_: &Find, cx| find(Library::find, cx));
    cx.on_action(move |_: &TurnSide, cx| turn(Library::turn_side, cx));
    cx.on_action(move |_: &UndoChange, cx| {
        undo(
            |library, window, cx| {
                // A field that has nothing more to take back lets the keys go on.
                // A change of a model that is in reach comes before the rest.
                // Unless a variant, what was given, a view, a look, a reference or a category was
                // changed since.
                let is_choosing = library.view.read(cx).is_choosing_a_zone();
                let is_last = library.varying.is_last() && !is_choosing;
                if !library.is_writing(window, cx) && (is_last || !library.travel(Way::Undo, cx)) {
                    library.undo(cx);
                }
            },
            cx,
        );
    });
    cx.on_action(move |_: &RedoChange, cx| {
        redo(
            |library, window, cx| {
                if !library.is_writing(window, cx) {
                    library.travel(Way::Redo, cx);
                }
            },
            cx,
        );
    });
    cx.on_action(move |_: &KeepChanges, cx| {
        keep(
            |library, window, cx| library.ask_to_keep(false, window, cx),
            cx,
        );
    });
    cx.on_action(move |_: &KeepAsNew, cx| {
        keep_as_new(
            |library, window, cx| library.ask_to_keep(true, window, cx),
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
    cx.on_action(move |_: &CloseTabs, cx| {
        close_all(
            |library, window, cx| library.close_tabs(None, window, cx),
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
    /// Takes a step of what was tried on the model, if that is what the keys are for.
    fn travel(&mut self, way: Way, cx: &mut Context<Self>) -> bool {
        // The model is not seen there.
        !self.is_for_engine() && self.view.update(cx, |view, cx| view.travel(way, cx))
    }

    fn ask_to_keep(&mut self, is_new: bool, window: &mut Window, cx: &mut Context<Self>) {
        // A name that is being typed is not for this.
        if !keys_held(cx) && !self.is_for_engine() {
            self.view
                .update(cx, |view, cx| view.ask_to_keep(is_new, window, cx));
        }
    }

    /// The loader tells of each answer by [`Self::answered`].
    pub fn new(
        view: Entity<ModelView>,
        loader: Loader,
        pictures: Option<Pictures>,
        keeper: Option<Arc<Keeper>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let again = cx.subscribe(&view, |this, _, _: &Retry, cx| this.ask(cx));
        let trouble = cx.subscribe(&view, |this, _, trouble: &Trouble, cx| {
            let toast = Toast::failure(trouble.title.clone()).detail(trouble.why.clone());
            this.toasts.update(cx, |toasts, cx| toasts.push(toast, cx));
        });
        let left = cx.subscribe(&view, |this, _, left: &Left, _| {
            this.tabs.keep(left.tab, &left.pose);
        });
        let keep = cx.subscribe(&view, |this, _, asked: &Keep, cx| this.keep(asked, cx));
        let give = cx.subscribe(&view, |this, _, asked: &Give, cx| {
            this.give_asked(asked, cx)
        });
        let looks = cx.subscribe(&view, |this, _, asked: &AboutLook, cx| {
            this.look_asked(asked, cx);
        });
        let views = cx.subscribe(&view, |this, _, asked: &OnView, cx| {
            this.view_asked(asked, cx);
        });
        let limits = cx.subscribe_in(&view, window, |this, _, asked: &OnLimits, window, cx| {
            this.limits_asked(asked, window, cx);
        });
        let references = cx.subscribe(&view, |this, _, asked: &OnReference, cx| {
            this.reference_asked(asked, cx);
        });
        let pixels = cx.subscribe(&view, |this, _, asked: &KeepPixels, cx| {
            this.keep_pixels(*asked, cx);
        });
        let sizes = cx.subscribe(&view, |this, _, asked: &Resize, cx| {
            this.resize_asked(asked, cx);
        });
        let several = cx.subscribe_in(&view, window, |this, _, asked: &OnSizes, window, cx| {
            this.sizes_asked(asked, window, cx);
        });
        let save = cx.subscribe(&view, |this, _, asked: &Save, cx| {
            this.save_script(asked, cx);
        });
        let write = cx.subscribe_in(&view, window, |this, _, _: &WriteSettings, window, cx| {
            this.write_settings(window, cx);
        });
        let take_back = cx.subscribe(&view, |this, _, _: &TakeBack, cx| this.undo(cx));
        let throw = cx.subscribe_in(&view, window, |this, _, _: &ThrowAll, window, cx| {
            this.throw_all_tried(window, cx);
        });
        let run = cx.subscribe(&view, |this, _, asked: &RunScripts, cx| {
            this.trust(&asked.0, cx);
        });
        let stop = cx.subscribe(&view, |this, _, asked: &StopRun, cx| {
            this.stop_run(asked, cx);
        });
        let note = cx.subscribe(&view, |this, _, _: &NoteMotions, cx| this.note_motions(cx));
        let find_moves = cx.subscribe(&view, |this, _, _: &FindMoves, cx| this.find_moves(cx));
        let want = cx.subscribe(&view, |this, _, _: &WantMotions, cx| this.want_motions(cx));
        let breaks = cx.subscribe(&view, |this, _, asked: &BreakUp, cx| {
            this.break_up(asked, cx)
        });
        // Less is left to the view beside the list than in a tab of its own.
        let room = cx.subscribe_in(&view, window, |this, _, _: &NeedsRoom, window, cx| {
            this.open_chosen(window, cx);
        });
        let source = cx.subscribe_in(&view, window, |this, _, asked: &OpenSource, window, cx| {
            this.open_source(&asked.0, window, cx);
        });
        let placed = cx.subscribe_in(&view, window, |this, _, asked: &OpenPlaced, window, cx| {
            this.open_placed(asked, window, cx);
        });
        let guests = cx.subscribe(&view, |this, _, asked: &Ask, cx| {
            this.guest_asked(asked, cx);
        });
        let putting = cx.subscribe(&view, |this, _, asked: &PutDown, cx| {
            this.put_asked(asked, cx);
        });
        let active = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.came_back(cx);
                this.look_at_program(cx);
            }
        });
        let changed = cx.observe(&view, |this, _, cx| {
            this.stir(cx);
            this.keep_trials(cx);
            this.follow_worn(cx);
            this.place(cx);
            this.keep_texts(cx);
            this.keep_references(cx);
            this.follow_settings(cx);
            this.follow_limited(cx);
            this.tell_users(cx);
        });
        let sized = cx.observe_window_bounds(window, |this, window, cx| this.resized(window, cx));
        let closed = cx.on_release(|this, cx| {
            this.end_versions();
            this.give_trials(cx);
            this.give_texts(cx);
            this.set_down(cx);
        });
        loader.lay_out_with(Arc::new(said::lay_out));
        Self {
            view,
            loader,
            again: Again::default(),
            back: Back::new(keeper, window),
            behind: Behind::default(),
            newer: Newer::new(cx),
            following: Following::default(),
            page: Page::NoFolder,
            tabs: OpenTabs::default(),
            strip: cx.focus_handle(),
            tab_menu: None,
            rows: Rows::default(),
            list: List::new(cx),
            widths: Widths::new(pictures.is_some()),
            pictures,
            openings: 0,
            finding: Finding::new(window, cx),
            filing: Filing::default(),
            kept: Kept::default(),
            retrying: Retrying::default(),
            closing: Closing::default(),
            making: Making::default(),
            varying: Varying::default(),
            moving: Moving::default(),
            styling: Styling::default(),
            viewing: Viewing::default(),
            limiting: Limiting::default(),
            referring: Referring::default(),
            pixels: pixels::Reading::default(),
            sizing: Sizing::new(cx),
            lined: Lined::new(window, cx),
            scaling: Scaling::default(),
            guests: Guests::default(),
            putting: Putting::default(),
            exporting: Exporting::new(window, cx),
            engine: ForEngine::default(),
            starting: Starting::new(window, cx),
            waiting: Waiting::new(cx),
            placing: None,
            recent: Recent::new(cx),
            column: Column::new(cx),
            checks: Checks::new(cx),
            all_exports: AllExports::new(cx),
            toasts: cx.new(ToastStack::new),
            count: cx.new(|cx| PulsingLabel::new("", false, cx)),
            is_used: false,
            unread: Vec::new(),
            is_cut: false,
            notice: None,
            is_asking: false,
            takes_focus: false,
            _again: again,
            _trouble: trouble,
            _left: left,
            _keep: keep,
            _give: give,
            _looks: looks,
            _views: views,
            _limits: limits,
            _references: references,
            _pixels: pixels,
            _sizes: sizes,
            _several: several,
            _save: save,
            _write: write,
            _take_back: take_back,
            _throw: throw,
            _run: run,
            _stop: stop,
            _note: note,
            _find_moves: find_moves,
            _want: want,
            _breaks: breaks,
            _room: room,
            _source: source,
            _placed: placed,
            _guests: guests,
            _putting: putting,
            _active: active,
            _changed: changed,
            _sized: sized,
            _closed: closed,
            #[cfg(test)]
            built: 0,
        }
    }

    /// Opens a folder in place of the one that is there, whose tabs are closed.
    pub fn open(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let (say, news) = async_channel::unbounded();
        self.give_trials(cx);
        self.give_texts(cx);
        self.set_down(cx);
        self.loader.stop();
        let (from, back) = (path.clone(), self.back.reader());
        let (disk, texts) = (self.back.disk(), self.back.texts());
        let scripts = self.loader.scripts().clone();
        let reading = async move {
            back.left();
            if let Some(disk) = &disk {
                disk.leave();
            }
            if let Some(texts) = &texts {
                texts.leave();
            }
            let folder = match Folder::open(&from) {
                Ok(folder) => folder,
                Err(error) => {
                    let _ = say.send(News::Refused(error)).await;
                    return;
                }
            };
            // An error means that nobody listens any more: another folder is opened.
            let opened = News::Opened(folder.clone(), back.folder(folder.root()));
            if say.send(opened).await.is_err() {
                return;
            }
            // Before the first picture is made.
            if say.send(News::Pixels(pixels::read(&folder))).await.is_err() {
                return;
            }
            // Before any script runs: it runs with them.
            if let Some(texts) = &texts {
                let (listed, gone) = texts.list(&folder);
                if say.send(News::Typed(listed, gone)).await.is_err() {
                    return;
                }
            }
            if let Some(disk) = &disk
                && say.send(News::Tried(disk.list(&folder))).await.is_err()
            {
                return;
            }
            if let Some(listing) = Listing::read(&folder)
                && say.send(News::Varied(listing)).await.is_err()
            {
                return;
            }
            // Before the first model: none is there to go away at once.
            let filed = following::filed_by_size(&folder, &scripts);
            if say.send(News::Filed(filed)).await.is_err() {
                return;
            }
            back.opened(folder.root());
            if say.send(News::Scripted(folder.has_script())).await.is_err() {
                return;
            }
            for Models { files, unread, cut } in folder.models_and_scripts_as_read() {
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
        if let Some(pictures) = &mut self.pictures {
            pictures.leave();
        }
        self.finding.leave();
        self.filing.leave();
        self.kept.leave();
        self.making.leave();
        for picture in self.closing.leave() {
            self.varying.gone(Some(picture));
        }
        self.varying.leave();
        self.moving = Moving::default();
        self.styling = Styling::default();
        self.viewing = Viewing::default();
        self.limiting = Limiting::default();
        self.referring = Referring::default();
        self.pixels = pixels::Reading::default();
        self.scaling.leave();
        self.guests.leave();
        self.putting.leave();
        self.exporting.leave();
        self.engine.leave();
        self.starting.leave();
        self.leave_waiting(cx);
        self.column.leave();
        self.checks.leave();
        self.all_exports.leave();
        self.back.leave();
        self.list.back_to_the_top();
        self.is_used = false;
        self.unread.clear();
        self.is_cut = false;
        self.notice = None;
        self.takes_focus = true;
        self.again.leave();
        self.following = Following::default();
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
            _ if is_whole => grouped(self.rows.tops().len() as u64),
            0 => "Reading".to_owned(),
            total => format!("Reading {}", grouped(total as u64)),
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
        let mut before = None;
        let mut tried = Listed::default();
        let mut typed = (Typed::default(), BTreeSet::new());
        let mut varied = None;
        let mut pixels = None;
        let mut is_opened = false;
        for news in news {
            match news {
                News::Opened(folder, kept) => {
                    before = kept;
                    if let Some(pictures) = &mut self.pictures {
                        pictures.open(&folder);
                    }
                    self.view.update(cx, |view, _| view.open_folder(&folder));
                    self.again.follow(&folder);
                    open.folder = Some(folder);
                    is_opened = true;
                }
                News::Pixels(read) => pixels = Some(read),
                News::Typed(listed, gone) => typed = (listed, gone),
                News::Tried(listed) => tried = listed,
                News::Varied(listing) => varied = Some(listing),
                News::Filed(filed) => {
                    self.rows.set_exports(filed);
                }
                News::Scripted(are_there) => self.rows.expect_scripts(are_there),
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
        if let Some(read) = pixels {
            self.pixels_read(read, cx);
        }
        if is_opened {
            self.looks_again(cx);
            self.views_again(cx);
            self.limits_again(cx);
            self.references_again(cx);
        }
        self.texts_listed(typed, cx);
        self.trials_listed(tried);
        if let Some(listing) = varied {
            self.variants_listed(listing, cx);
        }
        if let Some(before) = before {
            self.restore(*before, cx);
        }
        // Whether there are scripts is known before the first model.
        self.follow_files(cx);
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
        self.rows.add(found);
        self.follow_files(cx);
        if !is_used {
            self.list.back_to_the_top();
        }
        self.say_count(cx);
        self.choose_first(false, cx);
    }

    /// Every model is there.
    fn end(&mut self, cx: &mut Context<Self>) {
        let Page::Open(open) = &mut self.page else {
            return;
        };
        open.is_whole = true;
        self.rows.end();
        self.follow_files(cx);
        self.following.look_at_exports();
        if let Some(pictures) = &mut self.pictures {
            let paths = self.rows.every().into_iter().map(|(_, path)| path);
            pictures.in_folder(&paths.collect::<Vec<_>>());
        }
        self.choose_first(true, cx);
        self.say_count(cx);
        self.sort_shapes(cx);
        self.follow_placed(cx);
        self.read_categories(cx);
        self.corrected_again(cx);
        self.catch_up(cx);
        // The folder may be another one than when it was typed.
        self.name_typed(cx);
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
        // Behind the tab of a model, it is asked for once the library is shown.
        if !self.tabs.is_library() {
            return;
        }
        if self.wear_chosen(cx) {
            // Its model is there already.
            return cx.notify();
        }
        self.view.update(cx, |view, _| view.expect_another());
        self.let_go(cx);
        self.ask(cx);
    }

    /// The model of the tab that is shown.
    fn wanted(&self) -> Option<&Row> {
        self.tabs.model().or_else(|| self.rows.chosen_row())
    }

    /// Asks for the model of the tab that is shown, even if it was read before.
    fn ask(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.wanted().filter(|_| self.folder().is_some()) else {
            return;
        };
        let row = row.clone();
        // A variant of the list is one of its model.
        let model = self.rows.find(&row.place.path).cloned();
        self.guests.look_at(model.as_ref().unwrap_or(&row));
        let (path, name) = (row.place.path.clone(), row.name.clone());
        if let Some(pictures) = &mut self.pictures {
            pictures.wait();
        }
        (self.view).update(cx, |view, cx| view.expect(name, cx));
        self.tell_run(&path, cx);
        self.again.choose();
        self.ask_trial(cx);
        self.ask_loader(cx);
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
        if self.rows.chosen_index() == Some(index) {
            self.list.bring_chosen();
        } else {
            // It is taken out, and the keys go to another one: the list stays under the mouse.
            self.list.leave_chosen();
        }
    }

    /// Opens the model the keys are on in a tab, or shows the one it has already.
    fn open_chosen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.rows.chosen_row().filter(|_| self.tabs.is_library()) else {
            return;
        };
        let row = row.clone();
        if let Some(id) = self.tabs.of(&row.place.path) {
            return self.go(id, window, cx);
        }
        self.leave_sizes(cx);
        let id = self.tabs.open(row);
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

    fn close_tab(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        let is_shown = id == self.tabs.shown() && id != LIBRARY;
        self.tabs.close(id);
        self.guest_tab_closed(id, cx);
        if is_shown {
            self.turn_to_shown(window, cx);
        }
        cx.notify();
    }

    /// Another tab is shown than the one before.
    fn turn_to_shown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_sizes(cx);
        let id = self.tabs.shown();
        let pose = self.tabs.pose(id).clone();
        self.view.update(cx, |view, _| view.turn_to(id, pose));
        if self.tabs.is_library() {
            self.list.come_back();
            self.follow_worn(cx);
            if self.rows.chosen() != self.varying.on.as_ref() {
                self.wear_chosen(cx);
            }
        }
        self.varying.naming = None;
        self.ask(cx);
        self.give_keys(window, cx);
        cx.notify();
    }

    /// The keyboard goes to what is shown, unless it changes the tabs.
    fn give_keys(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.strip.contains_focused(window, cx) {
            return;
        }
        window.focus(&self.focus(cx), cx);
    }

    /// Where the keyboard is of use in the tab that is shown.
    fn focus(&self, cx: &App) -> FocusHandle {
        if let (Page::NoFolder, Some(recent)) = (&self.page, self.recent.focus()) {
            return recent.clone();
        }
        match self.tabs.is_library() {
            true => self.list.focus.clone(),
            false => self.view.read(cx).focus.clone(),
        }
    }

    /// The loader has an answer.
    pub fn answered(&mut self, cx: &mut Context<Self>) {
        // It comes whole: not as it was opened, then as it was tried.
        if self.awaits_trial() {
            self.kept.is_answered = true;
            return;
        }
        // Nothing when another one was asked for meanwhile.
        let Some(answer) = self.loader.take() else {
            return;
        };
        // Also one that says again what it said: what it asks may be newer than this program.
        if matches!(answer, Err(Unread::Script(_))) {
            self.look_at_program(cx);
        }
        // A hand goes on: what it says now is being made already.
        let goes_on = self.loader.is_awaited();
        self.view.update(cx, |view, cx| view.run_ends(cx));
        if !self.holds(answer.as_ref().err(), cx) {
            self.say(answer, cx);
        }
        if goes_on {
            self.goes_on(cx);
        }
        if !self.is_awaiting() {
            self.view.update(cx, |view, _| view.returned());
            self.pictures_go_on(cx);
        }
        self.look_if_due(cx);
    }

    /// Shows the model that was asked for, or says why it cannot be.
    fn say(&mut self, answer: Result<Loaded, Unread>, cx: &mut Context<Self>) {
        // It may be of the folder that was there before.
        let (Some(folder), Some(row)) = (self.folder(), self.wanted()) else {
            return;
        };
        let path = &row.place.path;
        let file = text(path.strip_prefix(folder.root()).unwrap_or(path));
        let (path, name) = (path.clone(), row.name.clone());
        let is_untrusted = matches!(answer, Err(Unread::Untrusted(_)));
        self.tell_script(&path, &answer, cx);
        // A value that is played is only looked at: what is known of the model, its checks and its
        // mark in the list are of the setting where it is.
        let is_played = self.view.read(cx).played().is_some();
        let mark = match answer {
            Ok(loaded) => {
                self.again.read();
                let is_whole = said::missing(&loaded.facts).next().is_none();
                if !is_played {
                    self.knows_model(&path, name.clone(), &loaded);
                    self.count_over(cx);
                }
                let model = Model::of(name, file, loaded);
                // It is as written, for what was tried on it gives nothing.
                let refused = self.making.take_refused();
                if let Some(error) = &refused {
                    // The text beside it has the line of what is said over the picture.
                    self.tell_script(&path, &Err(error.clone()), cx);
                }
                let wrong = refused.and_then(|error| match error {
                    Unread::Script(error) => Some((model.file.clone(), Wrong::of(&path, &error))),
                    Unread::File(_) | Unread::Untrusted(_) => None,
                });
                self.view.update(cx, |view, cx| {
                    view.say_wrong(wrong, cx);
                    view.show(model, cx);
                });
                (!is_whole).then_some(Mark::Incomplete)
            }
            Err(error) => {
                if !is_played {
                    // The model that was left for this one may not be judged.
                    self.count_over(cx);
                }
                if self.refuse_played(&error, cx) {
                    return;
                }
                let is_stale = self.say_stale(&path, (&name, &file), &error, cx);
                if !is_stale && self.ask_as_written(&error, cx) {
                    return;
                }
                // Of the two, the one of what was tried is the first to put right.
                self.making.take_refused();
                if !is_stale {
                    let page = Said::of_error(&name, &path, file, &error);
                    let is_gone = error.is_not_there();
                    self.view.update(cx, |view, cx| {
                        // Its picture stays, if there is one.
                        if !(is_gone && view.say_gone(cx)) {
                            view.tell(page, cx);
                        }
                    });
                }
                self.refused(&error);
                // One that waits for a yes has nothing wrong.
                (!matches!(error, Unread::Untrusted(_))).then_some(Mark::Unreadable)
            }
        };
        if self.view.read(cx).played().is_some() {
            return;
        }
        self.may_export(&path, is_untrusted, cx);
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
            many => Some(format!("{} folders cannot be read.", grouped(many as u64))),
        };
        let cut = self
            .is_cut
            .then_some("Too large or too deep: not all is listed.");
        let said = unread.as_deref().into_iter().chain(cut);
        let said: Vec<&str> = said.chain(self.filing.refused.as_deref()).collect();
        (!said.is_empty()).then(|| said.join(" ").into())
    }

    /// The page that takes the whole window when there is no list to show.
    fn blank(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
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
        let page = match &self.page {
            Page::NoFolder => {
                let page = EmptyState::new("no-folder", Icon::Folder, "No folder opened");
                let page = notice(page, None);
                page.action(open("open-first", "Open folder", true, cx))
            }
            Page::Open(_) if self.is_bare() => return Some(self.first_script()),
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
        };
        Some(page.into_any_element())
    }

    /// Whether every model of the folder is known, and there is none.
    fn is_bare(&self) -> bool {
        matches!(&self.page, Page::Open(open) if open.is_whole) && self.rows.total() == 0
    }

    /// The models, under the search. `width` is its own from the start, also while it comes or its
    /// line moves.
    fn models_pane(&mut self, width: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = palette(cx);
        let head = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.0))
            .h(px(HEAD))
            .px(px(8.0))
            .child(div().flex_1().min_w_0().child(self.find_line()))
            .child(self.start_button())
            .children(self.turn_button(cx));
        let nothing = self.nothing_found(cx);
        // The files are not shown as models while the first script is on its way.
        let is_awaited = matches!(&self.page, Page::Open(open) if !open.is_whole)
            && self.rows.len() == 0
            && self.rows.query().is_none();
        let list = if self.rows.total() == 0 || is_awaited {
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
            self.models(width, cx)
        };
        let foot = self.foot();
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
            .w(px(width))
            .h_full()
            .flex()
            .flex_col()
            .bg(colors.side)
            .child(head)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(list)
                    .children(nothing),
            )
            .child(self.awaited_line(cx))
            .child(presence("foot-shown", is_said, foot))
            .child(div().absolute().children(self.varying.menu.clone()))
    }

    /// How many models are among the objects as long as nobody knows what they are.
    fn awaited_line(&self, cx: &App) -> impl IntoElement + use<> {
        let colors = palette(cx);
        let said: Option<SharedString> = match self.rows.awaited() {
            _ if self.pictures.is_none() => None,
            0 => None,
            1 => Some("1 model not read yet: in the list until it is".into()),
            many => Some(
                format!(
                    "{} models not read yet: in the list until they are",
                    grouped(many as u64)
                )
                .into(),
            ),
        };
        presence_of("awaited-there", said, move |words: SharedString| {
            let line = div().id("awaited").role(Role::Label);
            line.aria_label(words.clone())
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(18.0))
                .py(px(8.0))
                .border_t_1()
                .border_color(colors.line)
                .ui_text()
                .text_size(px(12.0))
                .line_height(px(17.0))
                .text_color(colors.wait)
                .child(
                    icon(Icon::Lucide("hourglass"))
                        .flex_none()
                        .size(px(12.0))
                        .text_color(colors.wait),
                )
                .child(div().flex_1().min_w_0().child(words))
                .test_support()
                .into_any_element()
        })
    }

    /// The categories, the list and the picture, and the line between these two that is dragged.
    fn panes(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = palette(cx);
        // The list slides away when a tab takes its place, and is not there behind it.
        let is_library = self.tabs.is_library();
        let share = fade(("column", self.openings), is_library, PANEL, window, cx);
        let whole = f32::from(window.viewport_size().width);
        let categories = widths::column(whole);
        let room = whole - categories;
        // Its page takes the place of the list and of the picture.
        let is_engine = self.column_entry() == Entry::Engine;
        let width = match is_engine {
            true => 0.0,
            false => self.widths.in_window(room),
        };
        let left = if is_library { room - width } else { whole };
        self.view
            .update(cx, |view, _| view.has_width(left, !is_library, window));
        self.offer_guests(cx);
        self.offer_to_put(window, cx);
        self.tell_adrift(cx);
        let is_there = is_library || share > 0.0;
        let column = (is_there && !is_engine).then(|| {
            if self.is_checking() {
                self.checks_pane(width, window, cx)
            } else if self.is_exporting_all() {
                self.all_exports_pane(width, window, cx)
            } else {
                self.models_pane(width, cx).into_any_element()
            }
        });
        if column.is_none() {
            let paths = self.with_put_first(Vec::new());
            if let Some(pictures) = &mut self.pictures {
                pictures.in_sight(paths);
                if pictures.end(window) {
                    window.request_animation_frame();
                }
            }
        }
        let beside = is_there.then(|| self.categories(categories, window, cx));
        let around = div().size_full().flex().overflow_hidden().child(
            div()
                .id("categories")
                .relative()
                .flex_none()
                .w(px(categories * share))
                .h_full()
                .overflow_hidden()
                .children(beside.map(|beside| {
                    let place = div().absolute().top_0().right_0().h_full();
                    place.child(beside)
                })),
        );
        if is_engine && is_library {
            let page = self.engine_page(room, window, cx);
            return around.child(page).into_any_element();
        }
        // As it is drawn in this image, while the list slides away or comes back too.
        let border = f32::from(look().border);
        let line = whole - (categories + width + border) * share;
        let rest = div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.line(line, window, cx))
            .child(div().flex_1().min_h_0().child(self.view.clone()));
        if is_library && share >= 1.0 {
            let library = cx.weak_entity();
            let pane = div().size_full().overflow_hidden().bg(colors.side);
            let split = Split::new("library", "Width of the list", px(self.widths.given()))
                .min(px(widths::LEAST))
                .max(px(self.widths.most(room)))
                .usual(px(self.widths.usual(room)))
                .pane(pane.children(column))
                .rest(rest)
                .on_resize(move |change, _, cx| {
                    // It is what is drawn: it is there.
                    let _ = library.update(cx, |this, cx| this.resize(change, cx));
                });
            let split = div().flex_1().min_w_0().h_full().child(split);
            return around.child(split).into_any_element();
        }
        // The names are those of the kit's: what is in them stays what it was.
        let sliding = div()
            .id("library")
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .overflow_hidden()
            .child(
                div()
                    .id("library-pane")
                    .relative()
                    .flex_none()
                    .w(px(width * share))
                    .h_full()
                    .overflow_hidden()
                    .children(column.map(|column| {
                        let place = div().absolute().top_0().right_0().h_full();
                        place.child(column)
                    })),
            )
            .child(
                div()
                    .flex_none()
                    .w(look().border * share)
                    .h_full()
                    .bg(colors.line),
            )
            .child(
                div()
                    .id("library-rest")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_hidden()
                    .child(rest),
            );
        around.child(sliding).into_any_element()
    }

    /// The row of the tabs. It is there with the library alone too: the picture does not move down
    /// when a model is opened.
    fn strip(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ids = self.tabs.ids();
        let shown = self.tabs.shown();
        let at = ids.iter().position(|id| *id == shown).unwrap_or(0);
        let mut tabs = Tabs::new("tabs", "Open models", at).tab("library", "Library");
        for ((id, row), name) in self.tabs.models().zip(self.tabs.names()) {
            let unkept = self.kept.unkept(&row.place.path);
            let unkept = unkept.map(SharedString::from);
            tabs = tabs.tab(id.0.to_string(), name).closable().unkept(unkept);
        }
        let on = |act: fn(&mut Self, Id, &mut Window, &mut Context<Self>)| {
            let (library, ids) = (cx.weak_entity(), ids.clone());
            move |index: usize, window: &mut Window, cx: &mut App| {
                // It is what is drawn: it is there.
                let _ = library.update(cx, |this, cx| act(this, ids[index], window, cx));
            }
        };
        let (library, all) = (cx.weak_entity(), ids.clone());
        let offer = move |index: usize, at, window: &mut Window, cx: &mut App| {
            // It is what is drawn: it is there.
            let _ = library.update(cx, |this, cx| {
                this.open_tab_menu(all[index], at, window, cx);
            });
        };
        div()
            .id("tabs-around")
            .flex_none()
            .bg(palette(cx).rail)
            .track_focus(&self.strip)
            // A press, whatever the button, leaves the keyboard where it is.
            .capture_any_mouse_down(|_, window, _| window.prevent_default())
            // What was just done on a tab is often done again on the next one, while it is said.
            .child(toast::uncovered("tabs-uncovered"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(
                        div().flex_1().min_w_0().child(
                            tabs.on_choose(on(Self::go))
                                .on_close(on(Self::close))
                                .on_menu(offer),
                        ),
                    )
                    // In every tab, and over nothing.
                    .children(self.version_at_the_end()),
            )
    }
}

/// A path fit for the screen, whatever its bytes are.
fn text(path: &Path) -> SharedString {
    shown(&path.to_string_lossy()).into()
}

impl Render for Library {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = palette(cx);
        self.stir(cx);
        // What was just kept is changed again while it is said.
        toast::keep_off(self.view.read(cx).foot(window), px(0.0), cx);
        if let Some(pictures) = &mut self.pictures {
            pictures.begin();
        }
        if std::mem::take(&mut self.takes_focus) {
            let focus = self.focus(cx);
            // Once it is there.
            window.defer(cx, move |window, cx| window.focus(&focus, cx));
        }
        let whole = div().size_full().flex().flex_col().bg(colors.bg);
        let recent = self.recent_page(window, cx);
        let blank = recent.or_else(|| self.blank(cx));
        self.settle(blank.is_none(), window, cx);
        if let Some(blank) = blank {
            return whole
                .child(blank)
                .child(self.toasts.clone())
                .child(self.waiting_texts(window, cx))
                .into_any_element();
        }
        let whole = whole
            // Those of the search and of the picture, but for what the list or the tabs have already
            // taken.
            .on_key_down(cx.listener(Self::key))
            // The key that shows the model as it was opened may have been pressed from the list.
            .on_key_up(cx.listener(|this, event, window, cx| {
                this.show_held_export(cx);
                this.view
                    .update(cx, |view, cx| view.key_up(event, window, cx));
            }))
            .child(self.strip(cx))
            // Not in the row of the tabs, which would keep the keyboard for what is closed there.
            .child(
                div()
                    .relative()
                    .child(div().absolute().children(self.tab_menu.clone())),
            )
            .child(div().flex_1().min_h_0().child(self.panes(window, cx)))
            .child(self.toasts.clone());
        // Beside the rest: its keys are not for the list nor for the picture.
        let all = div().size_full().child(whole).child(self.leaving(cx));
        let all = all.child(self.leaving_together(cx));
        let all = all.child(self.waiting_texts(window, cx));
        all.into_any_element()
    }
}
