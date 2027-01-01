//! The exports of the script that is looked at: the button on the line over the picture, with how many
//! are out of date, and its list. Scripts are run and files are written in the background: neither the
//! picture nor what is tried moves for it.

use std::collections::HashMap;
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use gpui_design_system::color::mix;
use gpui_design_system::motion::HOVER;
use gpui_design_system::popover::Toggle;
use gpui_design_system::{
    Button, CutText, Icon, Popover, ScrollArea, Segmented, Toast, Type, changed, enter, fade,
    follow_theme, hoverable, icon, look, palette, presence, presence_of, pressable, text_input,
    tipped, toast,
};
use gpui_kit::base::input::{Input, InputEvent, InputState};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Div, ElementId, Entity, FocusHandle, Focusable,
    FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement, PathPromptOptions, Role,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Subscription, TestSupportExt,
    Window, div, px,
};
use kassets_core::Folder;
use kassets_core::exports::{ExportError, Undo};
use kassets_core::scripts::is_script;
use kassets_core::solids::{Detail, grouped};
use kassets_core::variants::Variant;

use super::Library;
use super::filing::DONE;
use super::unsaved::{counted, name_of as name_of_script};
use crate::output::{message_line, shown};
use crate::window::exporting::{self, Exported, Known, Order, Row, State, Target, Wanted};
use crate::window::parts::pieces_said;
use crate::window::said::sentence;
use crate::window::variants::{NOT_KEPT, Of, as_was};
use crate::window::view::Draft;

/// The toast of what could not be exported.
const REFUSED: &str = "not-exported";

const NO_CHOOSER: &str =
    "No window to choose a folder opens on this desktop. The name may be a path from here.";

/// The least width of the line for the button to have its word.
const WORD: f32 = 510.0;
/// The width of the list, inside the panel that holds it.
const WIDTH: f32 = 322.0;
/// The names of what is chosen for an export.
const NAMES: f32 = 52.0;
/// What the list has beside its rows, with the lines over the picture.
const AROUND: f32 = 330.0;
/// The rows are at least two, and at most five and a half: one that is cut says that there are more.
const LEAST_ROWS: f32 = 96.0;
const MOST_ROWS: f32 = 264.0;

/// The button that makes all of them again, or stops it.
const ALL: &str = "export-all";
const FOLDER: &str = "export-folder";

/// By its record, when it had one.
type ByRecord<T> = Vec<(Option<String>, T)>;

/// Files that were exported, and what it takes to take them back.
pub struct Gone {
    /// From the root of the project.
    files: Vec<String>,
    folder: Folder,
    pub undo: Undo,
    /// How many times something was tried before: what was done last is taken back first.
    pub after: u64,
}

/// What is being exported.
pub(super) struct Work {
    pub(super) done: usize,
    pub(super) total: usize,
    /// The record of the one that is made, when it has one.
    pub(super) now: Option<String>,
    pub(super) is_stopped: Arc<AtomicBool>,
}

/// What is chosen for the next export. It is as usual again each time the list opens.
struct Form {
    detail: Detail,
    /// A hand has said it: it stays, whatever is replaced.
    is_detail_chosen: bool,
    /// None for beside the script.
    into: Option<PathBuf>,
    /// What was typed. None for the usual name.
    name: Option<String>,
    /// The usual name that was last put in the field: it is put there once, not over what is typed.
    put: Option<String>,
    /// None as long as it is looked for.
    target: Option<Target>,
    /// Goes up each time it is looked for: the one before is of no use.
    aim: u64,
    /// What the file would not hold.
    lost: Vec<String>,
    /// Another one is looked for once it is true.
    is_given_up: Arc<AtomicBool>,
    /// The desktop does not choose a folder.
    notice: Option<&'static str>,
}

impl Form {
    fn new(aim: u64) -> Self {
        Self {
            detail: Detail::Fine,
            is_detail_chosen: false,
            into: None,
            name: None,
            put: None,
            target: None,
            aim,
            lost: Vec::new(),
            is_given_up: Arc::default(),
            notice: None,
        }
    }

    /// Takes a detail that nobody has said. Whether it is another one than before.
    fn follow(&mut self, detail: Detail) -> bool {
        let is_other = !self.is_detail_chosen && self.detail != detail;
        if is_other {
            self.detail = detail;
        }
        is_other
    }
}

/// As the command line and the window call it.
fn name_of_detail(detail: Detail) -> &'static str {
    match detail {
        Detail::Fine => "Fine",
        Detail::Light => "Light",
    }
}

pub struct Exporting {
    /// Goes up with each folder that is opened.
    round: u64,
    /// The scripts of the project run: one has given its model.
    is_trusted: bool,
    popover: Entity<Popover>,
    pub(super) input: Entity<InputState>,
    _typed: Subscription,
    scroll: ScrollHandle,
    /// The keyboard on the button that exports.
    go: FocusHandle,
    /// The same on the others, by their names: those that are drawn.
    stops: HashMap<SharedString, FocusHandle>,
    /// The script all the rest is about.
    of: Option<PathBuf>,
    /// As they were last known.
    known: Known,
    /// Nothing changed since: only then is a number said.
    is_counted: bool,
    is_counting: bool,
    /// They have to be counted once more.
    is_due: bool,
    /// The last number that was said, which stays while it goes away.
    late: usize,
    form: Form,
    /// Why some could not be made, by their records, until they are.
    pub(super) failed: HashMap<String, String>,
    pub(super) work: Option<Work>,
    /// The window of the desktop that chooses a folder is there.
    is_asking: bool,
    /// The scripts that were saved for the export that is made, as they are called.
    saved: Option<String>,
}

impl Exporting {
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
                InputEvent::Change => library.file_typed(cx),
                InputEvent::PressEnter { .. } => library.export(window, cx),
                InputEvent::Blur => library.file_left(cx),
                InputEvent::Focus => {}
            },
        );
        let (pill, list) = (cx.weak_entity(), cx.weak_entity());
        let popover = cx.new(|cx| {
            Popover::new(
                "export",
                move |is_open, toggle, window, cx| {
                    // The library draws it: it is there.
                    let drawn = pill.update(cx, |library, cx| {
                        library.pill_of_exports(is_open, toggle, window, cx)
                    });
                    drawn.unwrap_or_else(|_| div().into_any_element())
                },
                move |window, cx| {
                    let drawn = list.update(cx, |library, cx| library.exports(window, cx));
                    drawn.unwrap_or_else(|_| div().into_any_element())
                },
                cx,
            )
            .label("Exports")
        });
        Self {
            round: 0,
            is_trusted: false,
            popover,
            input,
            _typed: typed,
            scroll: ScrollHandle::new(),
            go: cx.focus_handle().tab_stop(true),
            stops: HashMap::new(),
            of: None,
            known: Known::default(),
            is_counted: false,
            is_counting: false,
            is_due: false,
            late: 0,
            form: Form::new(0),
            failed: HashMap::new(),
            work: None,
            is_asking: false,
            saved: None,
        }
    }

    /// Another folder is opened.
    pub fn leave(&mut self) {
        self.round += 1;
        self.is_trusted = false;
        if let Some(work) = self.work.take() {
            work.is_stopped.store(true, Ordering::Relaxed);
        }
        self.is_counting = false;
        self.is_due = false;
        self.about(None);
    }

    fn about(&mut self, script: Option<PathBuf>) {
        self.of = script;
        self.known = Known::default();
        self.is_counted = false;
        self.failed.clear();
        self.saved = None;
        self.renew_form();
    }

    fn renew_form(&mut self) {
        self.form.is_given_up.store(true, Ordering::Relaxed);
        self.form = Form::new(self.form.aim + 1);
    }

    /// How many of those that are being exported are done.
    #[cfg(test)]
    pub(super) fn done(&self) -> Option<usize> {
        self.work.as_ref().map(|work| work.done)
    }

    /// How many a click makes again. None as long as it is not known.
    fn count(&self) -> Option<usize> {
        self.is_counted.then(|| self.known.late().count())
    }
}

/// What the button of the list does, in its words.
fn word(is_unsaved: bool, is_unkept: bool, is_there: bool) -> &'static str {
    match (is_unsaved, is_unkept, is_there) {
        // What is tried is then kept too, which is said beside.
        (true, ..) => "Save and export",
        (_, true, _) => "Keep and export",
        (_, _, true) => "Replace",
        _ => "Export",
    }
}

/// What is done before an export of a script whose texts are not saved.
fn first(drafts: &[(PathBuf, Draft)], is_unkept: bool) -> Option<String> {
    let what = match drafts {
        [] => return None,
        [(script, _)] => name_of_script(script).to_string(),
        all => counted(all.iter().map(|(script, _)| script.as_path())),
    };
    let kept = if is_unkept {
        ", and keeps what is tried"
    } else {
        ""
    };
    Some(format!("First saves {what}{kept}"))
}

/// The last part of a path from the root of the project.
fn name_of(file: &str) -> &str {
    file.rsplit('/').next().unwrap_or(file)
}

/// The button that makes an export again.
fn again_of(record: &str) -> SharedString {
    format!("export-again-{record}").into()
}

fn folder_of(file: &str) -> Option<&str> {
    file.rsplit_once('/').map(|(folder, _)| folder)
}

/// Some sentences, as the first of them.
fn briefly(all: &[String]) -> Option<String> {
    let (first, more) = all.split_first()?;
    Some(match more.len() {
        0 => sentence(first),
        more => format!("{} And {} more.", sentence(first), grouped(more as u64)),
    })
}

/// A line of what is chosen, with its name before it.
fn named(name: &'static str, id: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .ui_text()
        .text_size(px(12.5))
        .child(div().id(id).flex_none().w(px(NAMES)).child(name))
}

impl Library {
    /// The loader has answered for a script, or for a file, which has no exports.
    pub(super) fn may_export(&mut self, path: &Path, is_untrusted: bool, cx: &mut Context<Self>) {
        let exporting = &mut self.exporting;
        let was_trusted = exporting.is_trusted;
        if is_script(path) {
            exporting.is_trusted = !is_untrusted;
        }
        let is_other = exporting.is_trusted != was_trusted;
        // A setting that is dragged gives many models of one script: its exports are what they were.
        if exporting.of.as_deref() != Some(path) || is_other {
            self.count_exports(cx);
        }
        // Their exports are under the scripts as long as these run.
        if is_other {
            self.following.look_at_exports();
            self.catch_up(cx);
        }
    }

    /// Looks at the exports of the script that is chosen, on the disk. No script is run.
    pub(super) fn count_exports(&mut self, cx: &mut Context<Self>) {
        // What changed for one script may have for any: those of the project follow.
        self.count_all_exports(cx);
        let script = self.wanted().map(|row| row.place.path.clone());
        let script = script.filter(|path| self.exporting.is_trusted && is_script(path));
        if self.exporting.of != script {
            self.exporting.about(script.clone());
            cx.notify();
        }
        let (Some(script), Some(folder)) = (script, self.folder().cloned()) else {
            return;
        };
        self.exporting.is_counted = false;
        if self.exporting.is_counting {
            self.exporting.is_due = true;
            return;
        }
        self.exporting.is_counting = true;
        let round = self.exporting.round;
        cx.spawn(async move |library, cx| {
            let of = script.clone();
            let known = cx.background_spawn(async move { Known::read(&folder, &script) });
            let known = known.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                let exporting = &mut library.exporting;
                if exporting.round != round {
                    return;
                }
                exporting.is_counting = false;
                if std::mem::take(&mut exporting.is_due) || exporting.of.as_ref() != Some(&of) {
                    return library.count_exports(cx);
                }
                exporting.known = known;
                exporting.is_counted = true;
                if exporting.popover.read(cx).is_open() {
                    if library.start_detail(cx) {
                        library.look_for_lost(cx);
                    }
                    library.aim(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The variant that is worn, and whether something is tried on it that has to be kept.
    fn to_export(&self, cx: &App) -> Option<(Of, bool)> {
        let file = self.file_of(self.exporting.of.as_deref()?)?;
        let trials = &self.view.read(cx).trials;
        let worn = trials.variants.worn(&file);
        // What is tried on single pieces is never kept, and never exported: it is said.
        let is_unkept = trials.has_to_keep(&worn);
        Some((worn, is_unkept))
    }

    /// The pieces that something is tried on: the file is made without that.
    fn pieces_left_out(&self, cx: &App) -> Option<SharedString> {
        let script = self.exporting.of.as_deref()?;
        let trials = &self.view.read(cx).trials;
        let worn = trials.variants.worn(&self.file_of(script)?);
        let (names, are_many) = pieces_said(trials.of(&worn)?)?;
        let (are, them) = if are_many {
            ("are", "them")
        } else {
            ("is", "it")
        };
        let script = name_of_script(script);
        let said =
            format!("{names} {are} exported as {script} makes {them}, without what is tried.");
        Some(said.into())
    }

    /// What the list is set to make, of a script and one of its variants.
    fn wanted_of(&self, script: PathBuf, variant: Option<String>) -> Option<Wanted> {
        let form = &self.exporting.form;
        let name = form.name.as_deref().map(str::trim);
        Some(Wanted {
            folder: self.folder()?.clone(),
            script,
            variant,
            detail: form.detail,
            into: form.into.clone(),
            name: name.filter(|name| !name.is_empty()).map(str::to_owned),
        })
    }

    fn wanted_export(&self, cx: &App) -> Option<Wanted> {
        let (worn, _) = self.to_export(cx)?;
        let variant = worn.variant.map(|file| file.to_string());
        self.wanted_of(self.exporting.of.clone()?, variant)
    }

    /// Whether what is tried has no name yet, which the file would have.
    fn is_nameless(&self, cx: &App) -> bool {
        self.to_export(cx)
            .is_some_and(|(worn, is_unkept)| is_unkept && worn.variant.is_none())
    }

    /// The list, from the menu of the model: as a click on `Export` opens it.
    pub(super) fn show_exports(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let popover = self.exporting.popover.clone();
        if popover.read(cx).is_open() {
            return;
        }
        self.open_exports(window, cx);
        popover.update(cx, |popover, cx| popover.open(window, cx));
    }

    /// The list opens.
    fn open_exports(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.exporting.renew_form();
        self.start_detail(cx);
        self.aim(cx);
        self.look_for_lost(cx);
        // What changed where nothing is watched is seen too.
        self.count_exports(cx);
        let go = self.exporting.go.clone();
        // Once it is there.
        window.defer(cx, move |window, cx| window.focus(&go, cx));
        cx.notify();
    }

    /// As long as nobody has said it, the detail is that of what is replaced, or the one that is looked
    /// at. Whether it is another one now.
    fn start_detail(&mut self, cx: &App) -> bool {
        let Some((worn, _)) = self.to_export(cx) else {
            return false;
        };
        let variant = worn.variant.map(|file| file.to_string());
        let looked_at = self.view.read(cx).detail();
        let detail = self.exporting.known.detail(variant.as_deref(), looked_at);
        self.exporting.form.follow(detail)
    }

    /// Finds where the export would go, and whether it can.
    fn aim(&mut self, cx: &mut Context<Self>) {
        self.exporting.form.aim += 1;
        if self.is_nameless(cx) {
            self.exporting.form.target = None;
            return cx.notify();
        }
        let Some(wanted) = self.wanted_export(cx) else {
            return;
        };
        let aim = self.exporting.form.aim;
        cx.spawn(async move |library, cx| {
            let target = cx.background_spawn(async move { wanted.target() }).await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                let form = &mut library.exporting.form;
                if form.aim != aim {
                    return;
                }
                // The usual name of the other detail would be another file.
                let was = target.was.filter(|_| form.name.is_some());
                form.target = Some(target);
                if was.is_some_and(|was| form.follow(was)) {
                    library.aim(cx);
                    library.look_for_lost(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Finds what the file would not hold: the script is run for it, once nobody else needs one.
    fn look_for_lost(&mut self, cx: &mut Context<Self>) {
        let Some((worn, _)) = self.to_export(cx) else {
            return;
        };
        let (Some(script), Some(folder)) = (self.exporting.of.clone(), self.folder().cloned())
        else {
            return;
        };
        let view = self.view.read(cx);
        let changes = view.trials.of(&worn).cloned().unwrap_or_default();
        let has_labels = view.parts.tree().has_labels();
        let is_dressed = view.trials.as_opened().is_some_and(|it| it.is_dressed());
        let form = &mut self.exporting.form;
        form.is_given_up.store(true, Ordering::Relaxed);
        form.is_given_up = Arc::default();
        // As it is written, a model has nothing that a file does not hold but its labels, and the
        // layers of the variants that are placed.
        if changes.is_empty() && !has_labels && !is_dressed {
            form.lost.clear();
            return;
        }
        let (detail, is_given_up) = (form.detail, form.is_given_up.clone());
        let scripts = self.loader.scripts().clone();
        let given_up = is_given_up.clone();
        cx.spawn(async move |library, cx| {
            let lost = cx.background_spawn(async move {
                let go_on = || !given_up.load(Ordering::Relaxed);
                exporting::lost(&scripts, &folder, &script, (&changes, detail), &go_on)
            });
            let lost = lost.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if !is_given_up.load(Ordering::Relaxed) {
                    library.exporting.form.lost = lost.unwrap_or_default();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn file_typed(&mut self, cx: &mut Context<Self>) {
        let typed = self.exporting.input.read(cx).value().to_string();
        let form = &mut self.exporting.form;
        // The usual name is written there by the window.
        let is_usual = (form.target.as_ref()).is_some_and(|target| name_of(&target.file) == typed);
        if form.name.is_none() && is_usual || form.name.as_ref() == Some(&typed) {
            return;
        }
        form.name = Some(typed);
        // Another file may be replaced, of another detail.
        if self.start_detail(cx) {
            self.look_for_lost(cx);
        }
        self.aim(cx);
    }

    /// An empty field is filled again once nobody types in it.
    fn file_left(&mut self, cx: &mut Context<Self>) {
        let form = &mut self.exporting.form;
        if form
            .name
            .as_ref()
            .is_some_and(|name| name.trim().is_empty())
        {
            (form.name, form.put) = (None, None);
            self.aim(cx);
        }
    }

    fn choose_detail(&mut self, detail: Detail, cx: &mut Context<Self>) {
        let form = &mut self.exporting.form;
        (form.detail, form.is_detail_chosen) = (detail, true);
        (form.name, form.put) = (None, None);
        self.aim(cx);
        self.look_for_lost(cx);
        cx.notify();
    }

    fn choose_export_folder(&mut self, cx: &mut Context<Self>) {
        if self.exporting.is_asking {
            return;
        }
        self.exporting.is_asking = true;
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Export here".into()),
        });
        cx.spawn(async move |library, cx| {
            let answer = match answer.await {
                Ok(Ok(paths)) => Ok(paths.unwrap_or_default().into_iter().next()),
                Ok(Err(error)) => Err(format!("{error:#}")),
                Err(_) => Err("no answer".to_owned()),
            };
            // The window may be closed.
            let _ = library.update(cx, |library, cx| library.export_folder_chosen(answer, cx));
        })
        .detach();
    }

    /// The desktop answered: no path when they changed their mind.
    pub(super) fn export_folder_chosen(
        &mut self,
        answer: Result<Option<PathBuf>, String>,
        cx: &mut Context<Self>,
    ) {
        self.exporting.is_asking = false;
        let form = &mut self.exporting.form;
        match answer {
            Ok(None) => return,
            Ok(into) => {
                form.into = into;
                form.notice = None;
            }
            Err(error) => {
                let what = format!("no folder chooser: {error}");
                message_line("warning", None, None, &what);
                form.notice = Some(NO_CHOOSER);
            }
        }
        self.aim(cx);
        cx.notify();
    }

    /// The texts that the script to export runs with, and that are not saved.
    fn unsaved_of_export(&self, cx: &App) -> Vec<(PathBuf, Draft)> {
        let of = self.exporting.of.as_deref();
        of.map(|of| self.view.read(cx).drafts_used(of))
            .unwrap_or_default()
    }

    /// Exports what is saved and kept. What is typed is saved first, as `Save` does: when it cannot
    /// be, nothing is exported.
    fn export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The hand may not have rested.
        self.view.update(cx, |view, cx| view.take_all_typed(cx));
        self.exporting.saved = None;
        let target = self.exporting.form.target.as_ref();
        if self.exporting.work.is_some() || target.is_some_and(|it| it.refused.is_some()) {
            return;
        }
        let drafts = self.unsaved_of_export(cx);
        if drafts.is_empty() {
            return self.export_saved(window, cx);
        }
        let popover = self.exporting.popover.clone();
        popover.update(cx, |popover, cx| popover.close(window, cx));
        let saved = match &drafts[..] {
            [(script, _)] => name_of_script(script).to_string(),
            all => counted(all.iter().map(|(script, _)| script.as_path())),
        };
        let (script, handle) = (self.exporting.of.clone(), window.window_handle());
        let then = move |_: &mut Self, is_done: bool, cx: &mut Context<Self>| {
            if !is_done {
                return;
            }
            let library = cx.weak_entity();
            // The window is held while its library is.
            cx.defer(move |cx| {
                // It may be closed, and another script may be looked at.
                let _ = handle.update(cx, |_, window, cx| {
                    let _ = library.update(cx, |library, cx| {
                        if library.exporting.of == script {
                            library.exporting.saved = Some(saved);
                            library.export_saved(window, cx);
                        }
                    });
                });
            });
        };
        self.save_scripts(drafts, then, cx);
    }

    /// The same once the texts are saved. What is only tried is kept first, as `Keep` does, and its
    /// name is asked when it has none.
    fn export_saved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((worn, is_unkept)) = self.to_export(cx) else {
            return;
        };
        let target = self.exporting.form.target.as_ref();
        if self.exporting.work.is_some() || target.is_some_and(|it| it.refused.is_some()) {
            return;
        }
        let popover = self.exporting.popover.clone();
        popover.update(cx, |popover, cx| popover.close(window, cx));
        if is_unkept {
            if worn.variant.is_none() {
                // It is named after what is kept.
                self.exporting.form.name = None;
            }
            return self.view.update(cx, |view, cx| {
                // Another model may be in the picture meanwhile.
                if view.trials.worn().as_ref() == Some(&worn) {
                    view.keep_to_export(window, cx);
                }
            });
        }
        if let Some(wanted) = self.wanted_export(cx) {
            self.work(vec![Order::New(wanted)], None, cx);
        }
    }

    /// What was kept to be exported is there. Another script may be looked at since.
    pub(super) fn export_kept(&mut self, script: PathBuf, kept: &Variant, cx: &mut Context<Self>) {
        if let Some(wanted) = self.wanted_of(script, Some(kept.file.clone())) {
            self.work(vec![Order::New(wanted)], Some(shown(&kept.name)), cx);
        }
    }

    /// Makes again those that are chosen, each as its record says.
    pub(super) fn export_again(&mut self, is_it: impl Fn(&Row) -> bool, cx: &mut Context<Self>) {
        let (Some(folder), Some(script)) = (self.folder(), &self.exporting.of) else {
            return;
        };
        let chosen = self.exporting.known.late().filter(|row| is_it(row));
        let orders = chosen.map(|row| Order::Again {
            folder: folder.clone(),
            script: script.clone(),
            row: Box::new(row.clone()),
        });
        let orders: Vec<Order> = orders.collect();
        self.work(orders, None, cx);
    }

    pub(super) fn stop_exports(&mut self, cx: &mut Context<Self>) {
        if let Some(work) = &self.exporting.work {
            work.is_stopped.store(true, Ordering::Relaxed);
            cx.notify();
        }
    }

    /// Makes them one at a time. `kept` is what was kept for it.
    pub(super) fn work(
        &mut self,
        orders: Vec<Order>,
        kept: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let total = orders.len();
        if total == 0 {
            return;
        }
        if self.exporting.work.is_some() {
            let said = Toast::notice("Nothing more was exported");
            let why = "Others are being exported: ask again once they are.";
            return toast(said.detail(why).keyed(REFUSED), cx);
        }
        let is_stopped = Arc::new(AtomicBool::new(false));
        self.exporting.work = Some(Work {
            done: 0,
            total,
            now: None,
            is_stopped: is_stopped.clone(),
        });
        cx.notify();
        let (scripts, round) = (self.loader.scripts().clone(), self.exporting.round);
        cx.spawn(async move |library, cx| {
            let (mut done, mut failed) = (Vec::new(), Vec::new());
            for (at, order) in orders.into_iter().enumerate() {
                let record = order.record().map(str::to_owned);
                let now = record.clone();
                let goes_on = library.update(cx, |library, cx| {
                    let exporting = &mut library.exporting;
                    let work = exporting.work.as_mut();
                    let Some(work) = work.filter(|_| exporting.round == round) else {
                        return false;
                    };
                    work.done = at;
                    work.now = now;
                    cx.notify();
                    true
                });
                // The window may be closed.
                if !goes_on.unwrap_or(false) {
                    return;
                }
                let (scripts, is_stopped) = (scripts.clone(), is_stopped.clone());
                let written = cx.background_spawn(async move {
                    let go_on = || !is_stopped.load(Ordering::Relaxed);
                    exporting::write(&scripts, &order, &go_on)
                });
                match written.await {
                    // It was stopped.
                    None => break,
                    Some(Ok(exported)) => {
                        // The window may be closed.
                        let _ = library.update(cx, |library, cx| {
                            let is_here = library.exporting.round == round;
                            if let Some(record) = record.as_deref().filter(|_| is_here) {
                                library.all_exports.known.written(record);
                                cx.notify();
                            }
                        });
                        done.push((record, exported));
                    }
                    Some(Err(why)) => failed.push((record, why)),
                }
            }
            // The same.
            let _ = library.update(cx, |library, cx| {
                if library.exporting.round == round {
                    library.exporting.work = None;
                    library.exported(total, (done, failed), kept, cx);
                }
            });
        })
        .detach();
    }

    /// All that was asked for is done, or was stopped.
    fn exported(
        &mut self,
        total: usize,
        (done, failed): (ByRecord<Exported>, ByRecord<String>),
        kept: Option<String>,
        cx: &mut Context<Self>,
    ) {
        for record in done.iter().filter_map(|(record, _)| record.as_ref()) {
            self.exporting.failed.remove(record);
        }
        let why = failed.first().map(|(record, why)| {
            let all = &self.all_exports.known.rows;
            let mut rows = self.exporting.known.rows.iter().chain(all);
            let row = rows.find(|row| Some(&row.export.record) == record.as_ref());
            match row.filter(|_| total > 1) {
                Some(row) => format!("{}: {why}", shown(name_of(&row.file))),
                None => why.clone(),
            }
        });
        let saved = self.exporting.saved.take();
        let (count, made) = (failed.len(), done.len());
        let failed = failed.into_iter();
        let failed = failed.filter_map(|(record, why)| Some((record?, why)));
        self.exporting.failed.extend(failed);

        // Several files may lose the same.
        let mut lost: Vec<String> = Vec::new();
        for what in done.iter().flat_map(|(_, it)| &it.lost) {
            if !lost.contains(what) {
                lost.push(what.clone());
            }
        }
        let first = done.first().map(|(_, it)| {
            let folder = folder_of(&it.file).unwrap_or(&it.project);
            (shown(name_of(&it.file)), shown(folder))
        });
        let mut undo = Undo::default();
        let mut files = Vec::new();
        for (_, exported) in done {
            if !exported.undo.is_empty() {
                files.push(exported.file);
                undo.then(exported.undo);
            }
        }
        let written = files.len();
        let said = match (&first, why) {
            (_, Some(why)) => {
                let title = match total {
                    1 => "It was not exported".to_owned(),
                    _ => format!(
                        "{} of {} files were not exported",
                        grouped(count as u64),
                        grouped(total as u64)
                    ),
                };
                Toast::failure(title).detail(why).keyed(REFUSED)
            }
            (Some((name, folder)), None) if total == 1 => {
                let title = match written {
                    0 => format!("{name} was up to date already"),
                    _ => format!("{name} exported"),
                };
                let kept = kept.map(|kept| format!("{kept} kept. "));
                let saved = saved.map(|saved| format!("{saved} saved. "));
                let before = [saved, kept].into_iter().flatten().collect::<String>();
                let mut detail = format!("{before}In {folder}");
                if let Some(lost) = briefly(&lost) {
                    detail.push_str(&format!(". {lost}"));
                }
                Toast::success(title).detail(detail).keyed(DONE)
            }
            _ if made < total => {
                let title = match made {
                    0 => "Nothing was exported".to_owned(),
                    _ => format!(
                        "{} of {} files exported",
                        grouped(made as u64),
                        grouped(total as u64)
                    ),
                };
                Toast::notice(title).detail("It was stopped.").keyed(DONE)
            }
            _ => {
                let said =
                    Toast::success(format!("{} files exported", grouped(total as u64))).keyed(DONE);
                match briefly(&lost) {
                    Some(lost) => said.detail(lost),
                    None => said,
                }
            }
        };
        let said = match undo.is_empty() {
            true => said,
            false => {
                let library = cx.weak_entity();
                said.action("Undo", move |_, cx: &mut App| {
                    // The window may be closed.
                    let _ = library.update(cx, Self::undo);
                })
            }
        };
        if count == 0 {
            toast::withdraw(REFUSED, cx);
        }
        toast(said, cx);
        if let Some(folder) = self.folder().filter(|_| !undo.is_empty()).cloned() {
            self.varying.exported(Gone {
                files,
                folder,
                undo,
                after: self.varying.tries,
            });
            self.say_last(cx);
        }
        self.count_exports(cx);
        cx.notify();
    }

    /// Puts the files back as they were before they were exported, or leaves all of them.
    pub(super) fn take_exports_back(&mut self, last: Box<Gone>, cx: &mut Context<Self>) {
        if !self.varying.begin() {
            return self.varying.not_taken_back(last);
        }
        toast::withdraw(DONE, cx);
        let round = self.exporting.round;
        cx.spawn(async move |library, cx| {
            let done = cx.background_spawn(async move {
                let done = exporting::take_back(&last.folder, &last.undo);
                (last, done)
            });
            let (last, done) = done.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.exporting.round != round {
                    return;
                }
                library.varying.end();
                match done {
                    Ok(()) => {
                        let title = match &last.files[..] {
                            [file] => format!("{} is taken back", shown(name_of(file))),
                            files => {
                                format!("{} exports are taken back", grouped(files.len() as u64))
                            }
                        };
                        toast(Toast::notice(title).keyed(DONE), cx);
                    }
                    Err(why) => library.say_not_taken_back(last, &why, cx),
                }
                library.say_last(cx);
                library.count_exports(cx);
            });
        })
        .detach();
    }

    /// Takes the record of an export away, never its file. `Undo` puts it back.
    pub(super) fn take_record_away(&mut self, row: &Row, cx: &mut Context<Self>) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        if !self.varying.begin() {
            return;
        }
        let (export, round) = (row.export.clone(), self.exporting.round);
        let name = shown(name_of(&row.file));
        cx.spawn(async move |library, cx| {
            let done = cx.background_spawn(async move {
                let done = exporting::forget(&folder, &export);
                (folder, export, done)
            });
            let (folder, export, done) = done.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                library.varying.end();
                if library.exporting.round != round {
                    return;
                }
                let said = match done {
                    Ok(undo) => {
                        library.varying.exported(Gone {
                            files: vec![export.record_path()],
                            folder,
                            undo,
                            after: library.varying.tries,
                        });
                        library.say_last(cx);
                        let weak = cx.weak_entity();
                        Toast::success(format!("The record of {name} is taken away"))
                            .detail(format!("{name} stays where it is."))
                            .keyed(DONE)
                            .action("Undo", move |_, cx: &mut App| {
                                // The window may be closed.
                                let _ = weak.update(cx, Self::undo);
                            })
                    }
                    Err(why) => Toast::failure("The record is not taken away")
                        .detail(sentence(&why.to_string()))
                        .keyed(REFUSED),
                };
                toast(said, cx);
                library.count_exports(cx);
            });
        })
        .detach();
    }

    fn say_not_taken_back(&mut self, last: Box<Gone>, why: &ExportError, cx: &mut Context<Self>) {
        let detail = match why {
            ExportError::Stopped(it) if it.error.is_none() && it.left.is_empty() => {
                let name = it.path.file_name().unwrap_or_default().to_string_lossy();
                format!("{} was changed elsewhere since.", shown(&name))
            }
            why => {
                // The disk may allow it later.
                self.varying.not_taken_back(last);
                sentence(&why.to_string())
            }
        };
        toast(Toast::notice("Nothing was undone").detail(detail), cx);
    }

    /// Whether this model has `Export`: a script of a project whose scripts run.
    pub(super) fn can_export(&self, path: &Path) -> bool {
        self.exporting.is_trusted && is_script(path)
    }

    /// The button on the line, for a script that runs. None for a file, which is exported already.
    pub(super) fn export_pill(&self, path: &Path) -> Option<AnyElement> {
        self.can_export(path).then(|| {
            let popover = div().flex_none().child(self.exporting.popover.clone());
            enter("export-there", 0, popover).into_any_element()
        })
    }

    fn pill_of_exports(
        &mut self,
        is_open: bool,
        toggle: Toggle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Another script may be chosen, and not there yet.
        let wanted = self.wanted().map(|row| row.place.path.as_path());
        let is_about = wanted == self.exporting.of.as_deref();
        let late = self.exporting.count().filter(|late| is_about && *late > 0);
        if let Some(late) = late {
            self.exporting.late = late;
        }
        let word: SharedString = match self.exporting.work {
            Some(_) => "Exporting".into(),
            None => "Export".into(),
        };
        let said = match late {
            Some(late) => format!("{word}, {} out of date", grouped(late as u64)),
            None => word.to_string(),
        };
        let has_word = self.line_width(window) >= WORD;
        let there = fade("export-late", late.is_some(), HOVER, window, cx);
        let read = changed(&ElementId::from("export-word"), &word, window, cx);
        let has_keys = toggle.focus().is_focused(window) && window.last_input_was_keyboard();
        let lit = fade("export-lit", is_open || has_keys, HOVER, window, cx);
        let (colors, sizes) = (palette(cx), look().sizes);
        let number = (there > 0.0).then(|| {
            div()
                .mono(11.5)
                .text_color(colors.wait)
                .opacity(there)
                .child(self.exporting.late.to_string())
        });
        let library = cx.weak_entity();
        // The popover gives its trigger a focus that the Tab key passes by.
        let focus = toggle.focus().clone().tab_stop(true);
        let pill = div()
            .id("export-pill-look")
            .flex_none()
            .h(sizes.pill)
            .px(sizes.pill_padding)
            .flex()
            .items_center()
            .gap(px(6.0))
            .ui_text()
            .text_size(px(11.5))
            .text_color(colors.text)
            .cursor_pointer();
        let pill = pressable(pill, move |pill, hover, pressed| {
            let on = lit.max(hover).max(pressed);
            let glyph = icon(Icon::Lucide("upload")).size(px(12.0));
            pill.rounded(px(7.0))
                .border_1()
                .bg(colors.field)
                .border_color(mix(colors.field_line, colors.focus_line, on))
                .child(glyph.text_color(colors.mute))
                .children(has_word.then(|| div().opacity(read).child(word)))
                .children(number)
        });
        // The focus is given around what is drawn, after `test_support`: the kit wraps what it draws
        // in its own, which would tell a test nothing of a focus given before.
        div()
            .id("export-pill")
            .role(Role::Button)
            .aria_label(said)
            .aria_expanded(is_open)
            .flex_none()
            .flex()
            .on_click(move |_, window, cx| {
                if !is_open {
                    // It is what is drawn: it is there.
                    let _ = library.update(cx, |library, cx| library.open_exports(window, cx));
                }
                toggle.call(window, cx);
            })
            .child(pill)
            .test_support()
            .track_focus(&focus)
            .into_any_element()
    }

    /// What the button opens: the exports that are there, then what makes another one.
    fn exports(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = palette(cx);
        self.renew_stops(window, cx);
        let rows = self.rows_of_exports(cx);
        let has_rows = !rows.is_empty();
        let room = f32::from(window.viewport_size().height) - AROUND;
        let rows = ScrollArea::new(
            "exports",
            &self.exporting.scroll,
            px(room.clamp(LEAST_ROWS, MOST_ROWS)),
        )
        .fading(colors.card)
        .role(Role::List)
        .children(rows);
        let trouble = self.exporting.known.trouble.clone();
        let is_said = has_rows || trouble.is_some();
        let trouble = presence_of(
            "export-trouble-there",
            trouble.map(Into::into),
            move |why| {
                let line = div()
                    .id("export-trouble")
                    .role(Role::Label)
                    .aria_label(why.clone())
                    .px(px(8.0))
                    .py(px(6.0))
                    .text_size(px(11.5))
                    .line_height(px(15.0))
                    .text_color(colors.wait)
                    .child(why);
                line.test_support().into_any_element()
            },
        );
        let line = div().h(px(1.0)).mx(px(4.0)).my(px(6.0)).bg(colors.line2);
        div()
            .w(px(WIDTH))
            .p(px(2.0))
            .flex()
            .flex_col()
            .ui_text()
            .text_color(colors.text)
            .child(rows)
            .child(trouble)
            .child(self.work_line(cx))
            .children(is_said.then_some(line))
            .child(self.form(window, cx))
            .into_any_element()
    }

    /// The buttons that are there are stops of the Tab key. The keyboard never stays on one that went away
    /// with what it did: Escape would close nothing.
    fn renew_stops(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let exporting = &mut self.exporting;
        let late = exporting.known.late();
        let mut there: Vec<SharedString> = late.map(|row| again_of(&row.export.record)).collect();
        if exporting.work.is_some() || exporting.count().is_some_and(|late| late > 1) {
            there.push(ALL.into());
        }
        there.push(FOLDER.into());
        let mut before = mem::take(&mut exporting.stops);
        let there = there.into_iter().map(|id| {
            let known = before.remove(&id);
            let focus = known.unwrap_or_else(|| cx.focus_handle().tab_stop(true));
            (id, focus)
        });
        exporting.stops = there.collect();
        if before.values().any(|focus| focus.is_focused(window)) {
            let go = exporting.go.clone();
            window.defer(cx, move |window, cx| window.focus(&go, cx));
        }
    }

    fn rows_of_exports(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let colors = palette(cx);
        let now = SystemTime::now();
        let file = self.exporting.of.as_deref().and_then(|of| self.file_of(of));
        let variants = file.map(|file| self.view.read(cx).trials.variants.list(&file).to_vec());
        let variants = variants.unwrap_or_default();
        let work = self.exporting.work.as_ref();
        let rows = self.exporting.known.rows.iter().map(|row| {
            let record = row.export.record.clone();
            let is_now = work.is_some_and(|work| work.now.as_ref() == Some(&record));
            let failed = self.exporting.failed.get(&record);
            let (glyph, said, ink) = match (&row.state, failed) {
                _ if is_now => ("refresh-cw", "Exporting".to_owned(), colors.mute),
                (State::Late, Some(why)) => {
                    let said = format!("Not exported: {why}");
                    ("triangle-alert", said, colors.fail)
                }
                (State::Late, None) => ("refresh-cw", "Out of date".to_owned(), colors.wait),
                (State::Untold(why), _) => ("triangle-alert", why.clone(), colors.mute),
                (State::Current, _) => {
                    let variant = row.export.variant.as_ref();
                    let variant = variant.map(|file| {
                        let mut all = variants.iter();
                        all.find(|it| it.file == *file)
                            .map_or(file, |variant| &variant.name)
                    });
                    let detail = name_of_detail(row.export.detail);
                    let mut said =
                        shown(variant.map_or(as_was(&row.export.script), String::as_str));
                    said.push_str(&format!(" · {detail}"));
                    if let Some(when) = row.when {
                        said.push_str(&format!(" · {}", exporting::ago(when, now)));
                    }
                    ("check", said, colors.faint)
                }
            };
            let again = (row.state == State::Late).then(|| {
                let id = again_of(&record);
                let record = record.clone();
                Button::secondary(id.clone(), "Export")
                    .track_focus(&self.exporting.stops[&id])
                    .disabled(work.is_some())
                    .on_click(cx.listener(move |library, _, _, cx| {
                        library.export_again(|row| row.export.record == record, cx);
                    }))
            });
            let id = |part: &str| SharedString::from(format!("export-{part}-{record}"));
            let name = CutText::new(id("name"), shown(&row.file)).keep(shown(name_of(&row.file)));
            let words = div()
                .flex_1()
                .min_w_0()
                .py(px(7.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .line_height(px(18.0))
                        .font_weight(FontWeight::MEDIUM)
                        .child(name),
                )
                .child(
                    div()
                        .id(id("said"))
                        .role(Role::Label)
                        .aria_label(said.clone())
                        .text_size(px(11.5))
                        .line_height(px(15.0))
                        .text_color(ink)
                        .child(said)
                        .test_support(),
                );
            let line = div()
                .id(id("row"))
                .role(Role::ListItem)
                .flex()
                .items_center()
                .gap(px(10.0))
                .min_h(px(48.0))
                .pl(px(8.0))
                .pr(px(6.0))
                .rounded(px(7.0));
            let glyph = icon(Icon::Lucide(glyph)).flex_none().size(px(14.0));
            hoverable(line, move |line, hover| {
                line.bg(colors.hover.opacity(hover))
                    .child(glyph.text_color(colors.faint))
                    .child(words)
                    .children(again)
            })
            .into_any_element()
        });
        rows.collect()
    }

    /// How far the work is and what stops it, or the button for all of those that are out of date.
    fn work_line(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = palette(cx);
        let late = self.exporting.count().filter(|late| *late > 1);
        let work = self.exporting.work.as_ref();
        let line = div()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(8.0))
            .px(px(6.0))
            .py(px(6.0));
        let line = match work {
            Some(work) => {
                let is_stopped = work.is_stopped.load(Ordering::Relaxed);
                let said: SharedString = match work.total {
                    _ if is_stopped => "Stopping".into(),
                    1 => "Exporting".into(),
                    total => format!(
                        "Exporting {} of {}",
                        grouped(work.done as u64 + 1),
                        grouped(total as u64)
                    )
                    .into(),
                };
                let said = div()
                    .id("export-progress")
                    .role(Role::Status)
                    .aria_label(said.clone())
                    .flex_1()
                    .text_size(px(12.5))
                    .text_color(colors.mute)
                    .child(said)
                    .test_support();
                let stop = Button::secondary("export-stop", "Stop")
                    .track_focus(&self.exporting.stops[ALL])
                    .disabled(is_stopped)
                    .on_click(cx.listener(|library, _, _, cx| library.stop_exports(cx)));
                line.child(said).child(stop)
            }
            None => line.children(late.map(|late| {
                Button::secondary(ALL, format!("Export the {}", grouped(late as u64)))
                    .track_focus(&self.exporting.stops[ALL])
                    .on_click(cx.listener(|library, _, _, cx| library.export_again(|_| true, cx)))
            })),
        };
        presence("export-work-there", work.is_some() || late.is_some(), line)
    }

    /// What is chosen for another export, and its button.
    fn form(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some((worn, is_unkept)) = self.to_export(cx) else {
            return div().into_any_element();
        };
        let colors = palette(cx);
        let trials = &self.view.read(cx).trials;
        let what: SharedString = match trials.variants.get(&worn) {
            Some(variant) => shown(&variant.name).into(),
            None if is_unkept => NOT_KEPT.into(),
            None => as_was(&worn.file).into(),
        };
        let is_nameless = is_unkept && worn.variant.is_none();
        let left_out = self.pieces_left_out(cx);
        let is_working = self.exporting.work.is_some();
        let form = &self.exporting.form;
        let target = form.target.clone().filter(|_| !is_nameless);

        let format = Segmented::new(
            "export-format",
            "Format",
            [("glb", "GLB"), ("fbx", "FBX")],
            0,
        )
        .unavailable(1);
        let height = f32::from(look().sizes.segmented);
        let format = div().id("export-format-there").child(format);
        let format = tipped(
            format,
            "Not in this menu yet: give the file a name that ends with .fbx",
            height,
            window,
            cx,
        )
        .into_any_element();
        let at = match form.detail {
            Detail::Fine => 0,
            Detail::Light => 1,
        };
        let library = cx.weak_entity();
        let detail = Segmented::new(
            "export-detail",
            "Detail",
            [("fine", "Fine"), ("light", "Light")],
            at,
        )
        .on_choose(move |at, _, cx| {
            let detail = match at {
                0 => Detail::Fine,
                _ => Detail::Light,
            };
            // It is what is drawn: it is there.
            let _ = library.update(cx, |library, cx| library.choose_detail(detail, cx));
        });

        let folder = Button::icon(
            FOLDER,
            Icon::Folder,
            "Export in another folder of the project",
        )
        .ghost()
        .track_focus(&self.exporting.stops[FOLDER])
        .on_click(cx.listener(|library, _, _, cx| library.choose_export_folder(cx)));
        let file = match is_nameless {
            true => div()
                .id("export-file-later")
                .flex_1()
                .min_w_0()
                .text_color(colors.mute)
                .child("Named after what is kept")
                .test_support()
                .into_any_element(),
            false => self.file_field(target.as_ref(), window, cx),
        };

        let form = &self.exporting.form;
        let refused = target.as_ref().and_then(|target| target.refused.clone());
        let place = target.as_ref().map(|target| {
            let folder = folder_of(&target.file).unwrap_or(&target.project);
            match target.is_beside {
                true => "Beside its script".to_owned(),
                false => format!("In {}", shown(folder)),
            }
        });
        let into = form.into.as_ref().filter(|_| is_nameless);
        let into = into.map(|into| format!("In {}", shown(&into.to_string_lossy())));
        let (place, is_refused) = match refused {
            Some(why) => (Some(why), true),
            None => (place.or(into), false),
        };
        let ink = if is_refused {
            colors.fail
        } else {
            colors.faint
        };
        let small = move |id: &'static str, ink: Hsla| {
            move |words: SharedString| {
                div()
                    .id(id)
                    .role(Role::Label)
                    .aria_label(words.clone())
                    .pl(px(NAMES + 8.0))
                    .text_size(px(11.5))
                    .line_height(px(15.0))
                    .text_color(ink)
                    .child(words)
                    .test_support()
                    .into_any_element()
            }
        };
        let place = presence_of(
            "export-place-there",
            place.map(Into::into),
            small("export-place", ink),
        );
        let notice = presence_of(
            "export-notice-there",
            form.notice.map(Into::into).or(left_out),
            small("export-notice", colors.wait),
        );
        let lost = briefly(&form.lost).unwrap_or_default();
        let all = form.lost.join(" ");
        let is_there = target.as_ref().is_some_and(|target| target.is_there);
        let other = target.as_ref().and_then(|target| {
            let was = target.was.filter(|was| *was != form.detail)?;
            let file = shown(name_of(&target.file));
            Some(format!("{file} is {} today", name_of_detail(was)).into())
        });
        let other = presence_of(
            "export-other-there",
            other,
            small("export-other", colors.wait),
        );
        let drafts = self.unsaved_of_export(cx);
        let first = presence_of(
            "export-first-there",
            first(&drafts, is_unkept).map(Into::into),
            small("export-first", colors.mute),
        );
        let go = Button::primary("export-do", word(!drafts.is_empty(), is_unkept, is_there))
            .track_focus(&self.exporting.go)
            .disabled(is_working || is_refused)
            .on_click(cx.listener(|library, _, window, cx| library.export(window, cx)));
        let mute = |line: Div| line.text_color(colors.mute);
        div()
            .flex()
            .flex_col()
            .gap(px(9.0))
            .px(px(6.0))
            .pt(px(7.0))
            .pb(px(4.0))
            .child(
                mute(named("Model", "export-model")).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(colors.text)
                        .child(CutText::new("export-what", what)),
                ),
            )
            .child(
                mute(named("Format", "export-format-name"))
                    .child(format)
                    .child(detail),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        mute(named("File", "export-file-name"))
                            .child(file)
                            .child(folder),
                    )
                    .child(place)
                    .child(other)
                    .child(first)
                    .child(notice),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id("export-lost")
                            .role(Role::Label)
                            .aria_label(all)
                            .flex_1()
                            .min_w_0()
                            .text_size(px(11.5))
                            .line_height(px(15.0))
                            .text_color(colors.mute)
                            .child(presence_of(
                                "export-lost-there",
                                (!lost.is_empty()).then(|| lost.into()),
                                |lost| div().child(lost).into_any_element(),
                            ))
                            .test_support(),
                    )
                    .child(go),
            )
            .into_any_element()
    }

    /// The name of the file, which may be typed.
    fn file_field(
        &mut self,
        target: Option<&Target>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let input = self.exporting.input.clone();
        let form = &mut self.exporting.form;
        let usual = target.map(|target| name_of(&target.file));
        let usual =
            usual.filter(|usual| form.name.is_none() && form.put.as_deref() != Some(*usual));
        if let Some(usual) = usual.map(str::to_owned) {
            form.put = Some(usual.clone());
            input.update(cx, |input, cx| input.set_value(usual, window, cx));
        }
        let colors = palette(cx);
        let has_keys = input.focus_handle(cx).is_focused(window);
        let lit = fade("export-file-lit", has_keys, HOVER, window, cx);
        let text = div().id("export-file").flex_1().min_w_0();
        let text = text_input(text, &input, "File", window, cx)
            .child(Input::new(&input))
            .test_support();
        div()
            .flex_1()
            .min_w_0()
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
            .child(text)
            .into_any_element()
    }
}
