//! A script that is started from the window: its name is asked for in a small popover, under the
//! button at the head of the list or on the page of a folder that has no model. `ka new` says what a
//! name may be, and writes the file. `Undo` takes it away as long as it is as it was written.

use std::path::{Path, PathBuf};

use gpui_design_system::color::mix;
use gpui_design_system::motion::HOVER;
use gpui_design_system::popover::Toggle;
use gpui_design_system::{
    Button, EmptyState, Field, Icon, Popover, Toast, Type, fade, follow_theme, palette, text_input,
    toast,
};
use gpui_kit::base::input::{Input, InputEvent, InputState};
use gpui_kit::{
    AnyElement, AnyWindowHandle, App, AppContext, Context, Entity, Focusable, InteractiveElement,
    IntoElement, ParentElement, SharedString, Styled, Subscription, TestSupportExt, Window, div,
    px,
};
use kassets_core::Folder;
use kassets_core::typed::{NotSaved, Saved};
use kassets_script::api::START;

use super::column::Entry;
use super::filing::DONE;
use super::unsaved::name_of;
use super::{Library, Page, text};
use crate::new::{self, Refused};
use crate::window::rows::Row;
use crate::window::said::sentence;
use crate::window::tabs::LIBRARY;

pub(super) const GLYPH: Icon = Icon::Lucide("file-plus");
const NEW: &str = "New script";
const TIP: &str = "New script (Ctrl N)";
const NAME: &str = "Name of the new script";
const EXPECTED: &str = "A model is a script. FBX, GLB and glTF files are shown too.";

/// The width of what the popover holds, and what the popover adds on both sides.
const WIDTH: f32 = 300.0;
const AROUND: f32 = 10.0;
/// The width of the page of a folder without a model.
const PAGE: f32 = 420.0;

/// The ending of a script.
const ENDING: &str = "kasset";

pub struct Starting {
    popover: Entity<Popover>,
    input: Entity<InputState>,
    _typed: Subscription,
    judged: Judged,
    /// Goes up with what is typed: what is said of something else is dropped.
    aim: u64,
    /// A script is being written.
    is_busy: bool,
    /// The one that was started, until it is in sight in the list.
    pub(super) fresh: Option<PathBuf>,
}

/// What a name comes to.
struct Judged {
    /// The file, or the folder it goes in when there is none.
    hint: SharedString,
    found: Result<PathBuf, Refused>,
    /// It is still being typed: what is wrong is not said yet.
    is_on_its_way: bool,
}

/// A script that was started, with what takes it away.
pub struct Started {
    path: PathBuf,
    saved: Saved,
    /// The model that was looked at.
    before: Option<PathBuf>,
    window: AnyWindowHandle,
    /// How many times something was tried before: what was done last is taken back first.
    pub after: u64,
}

impl Starting {
    pub fn new(window: &mut Window, cx: &mut Context<Library>) -> Self {
        let input = cx.new(|cx| {
            let mut input = InputState::new(window, cx);
            follow_theme(&mut input, cx);
            input
        });
        let typed = cx.subscribe_in(
            &input,
            window,
            |library: &mut Library, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => library.name_typed(cx),
                InputEvent::PressEnter { .. } => library.start(window, cx),
                InputEvent::Focus | InputEvent::Blur => {}
            },
        );
        let (button, form) = (cx.weak_entity(), cx.weak_entity());
        let popover = cx.new(|cx| {
            Popover::new(
                "new-script-popover",
                move |is_open, toggle, _, cx| {
                    // The library draws it: it is there.
                    let drawn = button.update(cx, |library, cx| {
                        library.opener_of_a_new_script(is_open, &toggle, cx)
                    });
                    drawn.unwrap_or_else(|_| div().into_any_element())
                },
                move |window, cx| {
                    let drawn = form.update(cx, |library, cx| library.name_form(window, cx));
                    drawn.unwrap_or_else(|_| div().into_any_element())
                },
                cx,
            )
            .label(NEW)
        });
        Self {
            popover,
            input,
            _typed: typed,
            judged: Judged {
                hint: SharedString::default(),
                found: Err(Refused::Outside),
                is_on_its_way: true,
            },
            aim: 0,
            is_busy: false,
            fresh: None,
        }
    }

    /// Another folder is opened.
    pub fn leave(&mut self) {
        // The next one has its own words.
        self.aim += 1;
        self.is_busy = false;
        self.fresh = None;
    }
}

/// Whether what is typed may become a name with a few letters more.
fn is_on_its_way(name: &str) -> bool {
    let last = name.rsplit('/').next().unwrap_or_default();
    let ending = last.rsplit_once('.').map(|(_, ending)| ending);
    matches!(last, "" | "." | "..")
        || ending.is_some_and(|ending| ending != ENDING && ENDING.starts_with(ending))
}

impl Judged {
    /// It looks at the disk, but for no name at all.
    fn of(folder: &Folder, into: &Path, name: &str) -> Self {
        let below = |path: &Path| text(path.strip_prefix(folder.root()).unwrap_or(path));
        let found = new::place(folder, into, name);
        let hint = match &found {
            Ok(path) | Err(Refused::Taken(path)) => below(path),
            // The root of the disk has no name.
            Err(_) if into == folder.root() => {
                let name = into.file_name().map_or(into, Path::new);
                format!("In {}", text(name)).into()
            }
            Err(_) => format!("In {}", below(into)).into(),
        };
        Self {
            hint,
            found,
            is_on_its_way: is_on_its_way(name),
        }
    }

    fn why(&self) -> Option<SharedString> {
        let why = self.found.as_ref().err().filter(|_| !self.is_on_its_way);
        why.map(|why| sentence(&why.to_string()).into())
    }
}

impl Library {
    /// The button at the head of the list, with its popover.
    pub(super) fn start_button(&self) -> Entity<Popover> {
        self.starting.popover.clone()
    }

    /// The page of a folder without a model. The popover is under its words, in the middle.
    pub(super) fn first_script(&self) -> AnyElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .child(self.starting.popover.clone())
            .into_any_element()
    }

    fn opener_of_a_new_script(
        &self,
        is_open: bool,
        toggle: &Toggle,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_bare = self.is_bare();
        let button = match is_bare {
            true => Button::primary("new-script", NEW).tooltip(TIP),
            false => Button::icon("new-script", GLYPH, TIP),
        };
        // The popover gives its trigger a focus that the Tab key passes by.
        let focus = toggle.focus().clone().tab_stop(true);
        let button = button
            .expanded(is_open)
            .tooltip_hidden(is_open)
            .track_focus(&focus)
            .on_click(cx.listener(|this, _, window, cx| this.ask_for_a_name(window, cx)));
        let Page::Open(open) = &self.page else {
            return div().into_any_element();
        };
        if !is_bare {
            return button.into_any_element();
        }
        let missing = self.notice.map(SharedString::from);
        let missing = missing.or_else(|| self.missing());
        let page = EmptyState::new("no-model", Icon::Folder, "No model in this folder")
            .line(text(&open.path))
            .line(missing.unwrap_or(EXPECTED.into()))
            .action(button)
            .action(
                Button::secondary("open-another", "Open another folder")
                    .tooltip("Open another folder (Ctrl O)")
                    .on_click(cx.listener(|this, _, _, cx| this.choose_folder(cx))),
            );
        // The popover lines up with the right side of this: it is as wide.
        div()
            .w(px(WIDTH + AROUND))
            .flex()
            .justify_center()
            .child(div().flex_none().w(px(PAGE)).child(page))
            .into_any_element()
    }

    fn name_form(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = palette(cx);
        let input = self.starting.input.clone();
        let has_keys = input.focus_handle(cx).is_focused(window);
        let lit = fade("new-script-lit", has_keys, HOVER, window, cx);
        let words = div().id("new-script-text").flex_1().min_w_0();
        let words = text_input(words, &input, NAME, window, cx)
            .child(Input::new(&input))
            .test_support();
        let control = div()
            .h(px(28.0))
            .px(px(8.0))
            .flex()
            .items_center()
            .rounded(px(7.0))
            .border_1()
            .bg(colors.field)
            .border_color(mix(colors.field_line, colors.focus_line, lit))
            .text_color(colors.text)
            .mono(12.0)
            .child(words);
        let judged = &self.starting.judged;
        let field = Field::new("new-script-name", NAME, control)
            .hint(judged.hint.clone())
            .hint_mono()
            .error(judged.why());
        let create = Button::primary("new-script-go", "Create")
            .disabled(judged.found.is_err() || self.starting.is_busy)
            .on_click(cx.listener(|this, _, window, cx| this.start(window, cx)));
        div()
            .w(px(WIDTH))
            .p(px(8.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(field)
            .child(div().flex().justify_end().child(create))
            .into_any_element()
    }

    /// Asks for the name of a new script, in the tab of the library.
    pub(super) fn ask_for_a_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.folder().cloned().filter(|_| !self.starting.is_busy) else {
            return;
        };
        self.go(LIBRARY, window, cx);
        self.leave_engine(cx);
        let into = self.folder_of_category(&folder);
        self.starting.aim += 1;
        self.starting.judged = Judged::of(&folder, &into, "");
        let input = self.starting.input.clone();
        input.update(cx, |input, cx| input.set_value("", window, cx));
        let popover = self.starting.popover.clone();
        popover.update(cx, |popover, cx| popover.open(window, cx));
        // Once the popover has it.
        window.defer(cx, move |window, cx| {
            input.update(cx, |input, cx| input.focus(window, cx));
        });
        cx.notify();
    }

    /// The folder of the category that is looked at, when all its models are in the same one. The
    /// root otherwise: none of several would be the right one.
    fn folder_of_category(&self, folder: &Folder) -> PathBuf {
        let shelf = &self.filing.shelf;
        let at = match self.column_entry() {
            Entry::Category(id) => shelf.index_of(id),
            Entry::Objects
            | Entry::All
            | Entry::Favourites
            | Entry::Corrected
            | Entry::Variants
            | Entry::Checks
            | Entry::Exports
            | Entry::Files
            | Entry::Animations
            | Entry::Engine => None,
        };
        let is_in = |number: &usize| {
            let its = shelf.of().get(*number).copied().flatten();
            // Where the files are says nothing of where the scripts go.
            let is_model = !self.rows.are_apart()
                || (self.rows.of_number(*number)).is_some_and(Row::is_script);
            at.is_some() && its == at && is_model
        };
        let models = self.rows.every().into_iter().map(|(number, _)| number);
        let models = self.rows.there(models.filter(is_in).collect());
        let mut folders = models.iter().filter_map(|number| {
            let row = self.rows.of_number(*number)?;
            row.place.path.parent()
        });
        let first = folders.next();
        let one = first.filter(|first| folders.all(|other| other == *first));
        one.unwrap_or(folder.root()).to_owned()
    }

    /// Says what the name comes to now, while it is asked for.
    pub(super) fn name_typed(&mut self, cx: &mut Context<Self>) {
        let is_asked = self.starting.popover.read(cx).is_open();
        let Some(folder) = self.folder().cloned().filter(|_| is_asked) else {
            return;
        };
        self.starting.aim += 1;
        let aim = self.starting.aim;
        let into = self.folder_of_category(&folder);
        let name = self.starting.input.read(cx).value().trim().to_owned();
        cx.spawn(async move |library, cx| {
            let judged = cx.background_spawn(async move { Judged::of(&folder, &into, &name) });
            let judged = judged.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.starting.aim == aim {
                    library.judge(judged, cx);
                }
            });
        })
        .detach();
    }

    fn judge(&mut self, judged: Judged, cx: &mut Context<Self>) {
        self.starting.judged = judged;
        self.starting.popover.update(cx, |_, cx| cx.notify());
    }

    /// `Create`: writes the script of this name, or says why not.
    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.starting.input.read(cx).value().trim().to_owned();
        let is_asked = self.starting.popover.read(cx).is_open() && !name.is_empty();
        let Some(folder) = self.folder().cloned().filter(|_| is_asked) else {
            return;
        };
        if self.starting.is_busy {
            return;
        }
        self.starting.is_busy = true;
        // What was being looked at is looked at again here.
        self.starting.aim += 1;
        let into = self.folder_of_category(&folder);
        let round = self.kept.round();
        cx.spawn_in(window, async move |library, cx| {
            let of = folder.clone();
            let written = cx.background_spawn(async move {
                let mut judged = Judged::of(&folder, &into, &name);
                judged.is_on_its_way = false;
                if let Ok(path) = &judged.found
                    && let Err(why) = new::write(path)
                {
                    judged.found = Err(why);
                }
                judged
            });
            let written = written.await;
            // The window may be closed.
            let _ = library.update_in(cx, |library, window, cx| {
                if library.kept.round() != round {
                    return;
                }
                library.starting.is_busy = false;
                match &written.found {
                    Ok(path) => library.started(&of, path, window, cx),
                    Err(_) => library.judge(written, cx),
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// A script was written: it is the one that is looked at, with its text beside.
    fn started(
        &mut self,
        folder: &Folder,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let popover = self.starting.popover.clone();
        popover.update(cx, |popover, cx| popover.close(window, cx));
        // Until the text has it.
        window.focus(&self.list.focus, cx);
        let before = self.rows.chosen().map(|place| place.path.clone());
        self.varying.started(Box::new(Started {
            path: path.to_owned(),
            saved: Saved::of_new(folder, path, START),
            before,
            window: window.window_handle(),
            after: self.varying.tries,
        }));
        self.say_last(cx);
        self.go(LIBRARY, window, cx);
        // What would hide it goes.
        self.look_for("", window, cx);
        self.is_used = true;
        self.starting.fresh = Some(path.to_owned());
        self.welcome(vec![Row::of(folder.root(), path.to_owned())], cx);
        self.rows.choose_path(path);
        self.show_chosen(cx);
        self.bring_fresh(cx);
        // The view may never have been drawn.
        let width = self.line_width(window);
        self.view.update(cx, |view, cx| {
            view.has_width(width, false, window);
            view.await_script(path.to_owned(), cx);
        });
        let below = path.strip_prefix(folder.root()).unwrap_or(path);
        let said = Toast::success(format!("{} written", name_of(path)));
        // At the root it is the name, which is said.
        let said = match below.components().count() {
            1 => said,
            _ => said.detail(text(below)),
        };
        let library = cx.weak_entity();
        let said = said.action("Undo", move |_, cx: &mut App| {
            // The window may be closed.
            let _ = library.update(cx, Self::undo);
        });
        toast(said.keyed(DONE), cx);
        cx.notify();
    }

    /// Brings the new script into sight in the list, once its category is known. The list is about
    /// every model again when it would not be there.
    pub(super) fn bring_fresh(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.starting.fresh.clone() else {
            return;
        };
        if self.rows.chosen().is_none_or(|chosen| chosen.path != path) {
            self.starting.fresh = None;
            return;
        }
        let number = self.rows.find(&path).map(|row| row.number);
        let category = number.and_then(|number| self.filing.shelf.of().get(number).copied()?);
        let is_elsewhere = match self.column_entry() {
            Entry::All => false,
            Entry::Objects => self.rows.chosen_index().is_none(),
            Entry::Category(_) => category.is_some() && self.rows.chosen_index().is_none(),
            Entry::Favourites
            | Entry::Corrected
            | Entry::Variants
            | Entry::Checks
            | Entry::Exports
            | Entry::Files
            | Entry::Animations
            | Entry::Engine => true,
        };
        if is_elsewhere {
            self.look_in(Entry::All, cx);
        }
        if self.rows.chosen_index().is_some() {
            self.starting.fresh = None;
            self.list.bring_chosen_back();
        }
    }

    /// Takes away the script that was started, unless something was written in it since.
    pub(super) fn take_script_back(&mut self, last: Box<Started>, cx: &mut Context<Self>) {
        let is_typed = self.view.update(cx, |view, cx| {
            view.take_all_typed(cx);
            view.draft_of(&last.path).is_some()
        });
        if is_typed {
            let why = format!(
                "What is typed in {} is not saved. Take it back first.",
                name_of(&last.path)
            );
            toast(Toast::notice("Nothing was undone").detail(why), cx);
            return self.varying.started(last);
        }
        toast::withdraw(DONE, cx);
        self.kept.is_saving = true;
        let round = self.kept.round();
        cx.spawn(async move |library, cx| {
            let done = cx.background_spawn(async move {
                let done = last.saved.undo();
                (last, done)
            });
            let (last, done) = done.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.kept.round() != round {
                    return;
                }
                library.kept.is_saving = false;
                match done {
                    Ok(()) => library.script_taken_back(&last, cx),
                    Err(why) => library.script_stays(last, &why, cx),
                }
            });
        })
        .detach();
    }

    fn script_stays(&mut self, last: Box<Started>, why: &NotSaved, cx: &mut Context<Self>) {
        let title = format!("{} is left as it is", name_of(&last.path));
        let detail = match why {
            NotSaved::Changed | NotSaved::Moved | NotSaved::File(_) => {
                "It was changed since it was written.".to_owned()
            }
            why => {
                // The disk may allow it later.
                self.varying.started(last);
                self.say_last(cx);
                sentence(&why.to_string())
            }
        };
        toast(Toast::notice(title).detail(detail), cx);
    }

    fn script_taken_back(&mut self, last: &Started, cx: &mut Context<Self>) {
        let path = &last.path;
        let gone = [path.clone()];
        if let Some(pictures) = &mut self.pictures {
            pictures.without(&gone);
        }
        let is_chosen = self.rows.chosen().is_some_and(|it| it.path == *path);
        if is_chosen {
            // It would stay in the list for as long as it is the chosen one.
            self.rows.choose_none();
        }
        self.take_away(&gone, cx);
        if is_chosen {
            let before = last.before.as_ref();
            if before.is_some_and(|before| self.rows.choose_path(before)) {
                self.list.bring_chosen_back();
                self.show_chosen(cx);
            } else {
                self.choose_first(true, cx);
            }
        }
        if let Some(tab) = self.tabs.of(path) {
            let (library, window) = (cx.weak_entity(), last.window);
            // The window is held while its library is.
            cx.defer(move |cx| {
                // It may be closed.
                let _ = window.update(cx, |_, window, cx| {
                    let _ = library.update(cx, |library, cx| library.close_tab(tab, window, cx));
                });
            });
        }
        toast(
            Toast::notice(format!("{} is taken away", name_of(path))),
            cx,
        );
        cx.notify();
    }
}
