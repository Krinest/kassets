//! The texts that are typed and not saved, and whose script is not there any more: no model of the
//! list leads to them. So are the places that a hand gave to a model that is not there any more. They are
//! said once, when the folder is opened, and seen in one place, where each becomes a file again, over
//! nothing, or is given up. Both are taken back by `Undo`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_design_system::{
    Button, CodeEditor, CutText, Icon, KeyList, ListRow, Listing, Modal, Placement, Toast, Type,
    changed, icon, palette, toast,
};
use gpui_kit::{
    App, AppContext, Context, ElementId, Entity, FocusHandle, IntoElement, ParentElement,
    ScrollHandle, SharedString, Styled, Window, div, px,
};
use kassets_core::by_hand::is_by_hand;
use kassets_core::scripts::is_script;
use kassets_core::solids::grouped;
use kassets_core::typed::{NotSaved, is_gone};
use kassets_core::{Folder, project};

use super::filing::DONE;
use super::unsaved::{Stopped, has_no_model, name_of, write_again};
use super::{Library, text};
use crate::window::rows::Row;
use crate::window::view::{Draft, script_to_read};

/// The toast that says they wait.
const WAITS: &str = "texts-without-script";

/// The width of the list, when there are several.
const LIST: f32 = 240.0;

pub struct Waiting {
    scripts: BTreeSet<PathBuf>,
    is_open: bool,
    /// There were several when they were opened: the last one keeps its row.
    is_list: bool,
    chosen: Option<PathBuf>,
    read: Option<Shown>,
    /// What is said over them. It stays while they fade away.
    title: SharedString,
    sentence: &'static str,
    lines: Listing<PathBuf>,
    scroll: ScrollHandle,
    focus: FocusHandle,
}

/// The text that is shown.
struct Shown {
    script: PathBuf,
    text: Arc<str>,
    editor: Entity<CodeEditor>,
}

/// A text that was given up, with what brings it back.
pub struct GivenUp {
    script: PathBuf,
    draft: Draft,
    /// How many times something was tried before: what was done last is taken back first.
    pub after: u64,
}

impl Waiting {
    pub fn new(cx: &mut Context<Library>) -> Self {
        Self {
            scripts: BTreeSet::new(),
            is_open: false,
            is_list: false,
            chosen: None,
            read: None,
            title: SharedString::default(),
            sentence: "",
            lines: Listing::default(),
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
        }
    }

    /// They are over the window, whose own keys do nothing.
    pub fn is_open(&self) -> bool {
        self.is_open
    }

    pub fn has(&self, script: &Path) -> bool {
        self.scripts.contains(script)
    }

    #[cfg(test)]
    pub fn shown_text(&self, cx: &App) -> Option<String> {
        let editor = &self.read.as_ref().filter(|_| self.is_open)?.editor;
        Some(editor.read(cx).text(cx).to_string())
    }

    /// Whether one of them is of places, and no script.
    fn has_places(&self) -> bool {
        self.scripts.iter().any(|script| is_by_hand(script))
    }

    fn count(&mut self) {
        let Some(first) = self.scripts.first() else {
            return;
        };
        let has_places = self.has_places();
        (self.title, self.sentence) = match self.scripts.len() {
            1 if has_places => (
                format!("The model of {} is not there any more", name_of(first)).into(),
                "What was placed by hand is not saved in it. Save makes the file again, at its place.",
            ),
            many if has_places => (
                format!("{} texts are without their script", grouped(many as u64)).into(),
                "What they say is not saved. Save makes a file again, at its place.",
            ),
            1 => (
                format!("{} is not there any more", name_of(first)).into(),
                "What was typed in it is not saved. Save makes the file again, at its place.",
            ),
            many => (
                format!("{} scripts are not there any more", grouped(many as u64)).into(),
                "What was typed in them is not saved. Save makes a file again, at its place.",
            ),
        };
    }
}

impl Library {
    /// The texts of the folder that was opened whose script is gone.
    pub(super) fn wait_without_script(
        &mut self,
        scripts: BTreeSet<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        self.waiting.scripts = scripts;
        self.say_waiting(cx);
    }

    /// Another folder is opened.
    pub(super) fn leave_waiting(&mut self, cx: &mut Context<Self>) {
        self.waiting = Waiting::new(cx);
        toast::withdraw(WAITS, cx);
    }

    /// One message, however many they are.
    fn say_waiting(&mut self, cx: &mut Context<Self>) {
        self.waiting.count();
        let has_places = self.waiting.has_places();
        let (detail, see) = match self.waiting.scripts.len() {
            0 => return toast::withdraw(WAITS, cx),
            1 if has_places => ("What was placed by hand and not saved is kept.", "See it"),
            _ if has_places => ("What they say and is not saved is kept.", "See them"),
            1 => ("What was typed in it and not saved is kept.", "See it"),
            _ => ("What was typed in them and not saved is kept.", "See them"),
        };
        if self.waiting.is_open {
            return;
        }
        let library = cx.weak_entity();
        // It stays until it is answered: nothing else leads there.
        let said = Toast::failure(self.waiting.title.clone())
            .detail(detail)
            .action(see, move |window, cx: &mut App| {
                // The window may be closed.
                let _ = library.update(cx, |library, cx| library.see_waiting(window, cx));
            });
        toast(said.keyed(WAITS), cx);
    }

    fn see_waiting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let waiting = &mut self.waiting;
        if waiting.scripts.is_empty() {
            return;
        }
        waiting.is_open = true;
        waiting.is_list = waiting.scripts.len() > 1;
        waiting.lines = Listing::default().at_rest();
        waiting.chosen = waiting.scripts.first().cloned();
        if waiting.is_list {
            // Once the dialog has kept what had the keyboard.
            let focus = waiting.focus.clone();
            window.defer(cx, move |window, cx| {
                window.defer(cx, move |window, cx| window.focus(&focus, cx));
            });
        }
        cx.notify();
    }

    fn shut_waiting(&mut self, cx: &mut Context<Self>) {
        self.waiting.is_open = false;
        cx.notify();
    }

    /// A text waits, as its script is gone again, or as it is not given up any more.
    pub(super) fn waits(&mut self, script: PathBuf, cx: &mut Context<Self>) {
        let waiting = &mut self.waiting;
        waiting.scripts.insert(script);
        waiting.is_list |= waiting.scripts.len() > 1;
        self.say_waiting(cx);
        cx.notify();
    }

    /// A text is saved, or given up: the next one is shown.
    pub(super) fn waits_no_more(&mut self, script: &Path, cx: &mut Context<Self>) {
        let waiting = &mut self.waiting;
        if !waiting.scripts.remove(script) {
            return;
        }
        if waiting.chosen.as_deref() == Some(script) {
            let after = waiting.scripts.range(script.to_owned()..).next();
            let next = after.or(waiting.scripts.last()).cloned();
            waiting.is_open &= next.is_some();
            waiting.chosen = next;
        }
        waiting.count();
        if waiting.scripts.is_empty() || toast::shown(WAITS, cx) {
            self.say_waiting(cx);
        }
        cx.notify();
    }

    /// The text that is shown, by its script.
    fn waiting_text(&self, cx: &App) -> Option<(PathBuf, Draft)> {
        let script = self.waiting.chosen.as_ref();
        let script = script.filter(|_| self.waiting.is_open)?;
        let draft = self.view.read(cx).draft_of(script)?.clone();
        Some((script.clone(), draft))
    }

    /// `Save`: the script is there again, unless something has its place.
    fn save_waiting(&mut self, cx: &mut Context<Self>) {
        let (Some(folder), Some((script, draft))) = (self.folder().cloned(), self.waiting_text(cx))
        else {
            return;
        };
        if self.kept.is_saving {
            return;
        }
        self.kept.is_saving = true;
        let round = self.kept.round();
        cx.spawn(async move |library, cx| {
            let written = cx.background_spawn(async move {
                let model = draft.model.clone();
                // Places are saved beside their model, which is to ask for them.
                let written = match is_by_hand(&script) && !has_no_model(&folder, &model) {
                    true => Err(NotSaved::Taken),
                    false => write_again(&folder, &script, draft),
                };
                // What is in the list from now on, or what was there again by itself.
                let is_model = match &written {
                    Ok(_) => is_script(&script),
                    Err(_) => is_back(&folder, &script, &model),
                };
                let row = is_model.then(|| match &written {
                    Ok(_) => Row::of(folder.root(), script.clone()),
                    Err(_) => Row::of(folder.root(), model),
                });
                let written = written.map_err(|why| Stopped {
                    script: script.clone(),
                    why,
                    has_others: false,
                });
                (written, script, row)
            });
            let (written, script, row) = written.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.kept.round() != round {
                    return;
                }
                library.kept.is_saving = false;
                match (written, row) {
                    (Err(_), Some(row)) => library.is_there_again(&script, row, cx),
                    (written, row) => {
                        if library.scripts_saved(written, cx) {
                            library.waits_no_more(&script, cx);
                        }
                        // The watch may tell of it later, or not at all.
                        if let Some(row) = row {
                            library.welcome(vec![row], cx);
                        }
                    }
                }
            });
        })
        .detach();
    }

    /// The script came back by itself: its text waits beside it, as any other.
    fn is_there_again(&mut self, script: &Path, model: Row, cx: &mut Context<Self>) {
        let back = name_of(&model.place.path);
        if self.tabs.of(&model.place.path).is_none() {
            let pose = self.view.read(cx).pose.clone();
            self.tabs.open_behind(model, &pose);
        }
        self.waits_no_more(script, cx);
        // Which text stays is asked there.
        self.view.update(cx, |view, cx| view.scripts_changed(cx));
        let (back, what) = match is_by_hand(script) {
            true => (back, "What was placed by hand waits in its tab, not saved."),
            false => {
                let what = "It is left as it is. What was typed waits beside it, in its tab.";
                (name_of(script), what)
            }
        };
        toast(
            Toast::failure(format!("{back} is there again")).detail(what),
            cx,
        );
    }

    /// `Do not save`.
    fn give_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((script, draft)) = self.waiting_text(cx) else {
            return;
        };
        if self.kept.is_saving {
            return;
        }
        self.view
            .update(cx, |view, cx| view.throw_draft(&script, window, cx));
        self.waits_no_more(&script, cx);
        let library = cx.weak_entity();
        let title = format!("The text of {} is given up", name_of(&script));
        let said = Toast::success(title).action("Undo", move |_, cx: &mut App| {
            // The window may be closed.
            let _ = library.update(cx, Self::undo);
        });
        let after = self.varying.tries;
        let last = GivenUp {
            script,
            draft,
            after,
        };
        self.gave_up(last, cx);
        toast(said.keyed(DONE), cx);
    }

    /// A text that was given up waits again.
    pub(super) fn bring_back(&mut self, last: GivenUp, cx: &mut Context<Self>) {
        let GivenUp { script, draft, .. } = &last;
        if self.view.read(cx).draft_of(script).is_some() {
            let why = format!("Something else is typed in {} since.", name_of(script));
            toast(Toast::notice("Nothing was undone").detail(why), cx);
            return self.gave_up(last, cx);
        }
        toast::withdraw(DONE, cx);
        self.view
            .update(cx, |view, cx| view.waits_again(script, draft, cx));
        self.waits(last.script, cx);
    }

    /// They are over the window. It is drawn all the time, to come and go.
    pub(super) fn waiting_texts(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        self.read_waiting(window, cx);
        let library = cx.weak_entity();
        let modal = Modal::new("waiting", self.waiting.title.clone())
            .large()
            .open(self.waiting.is_open)
            .sentence(self.waiting.sentence)
            .action(
                Button::danger("waiting-give-up", "Do not save")
                    .on_click(cx.listener(|library, _, window, cx| library.give_up(window, cx))),
            )
            .action(
                Button::primary("waiting-save", "Save")
                    .on_click(cx.listener(|library, _, _, cx| library.save_waiting(cx))),
            )
            .on_close(move |_, cx| {
                // It is what is drawn: it is there.
                let _ = library.update(cx, Self::shut_waiting);
            });
        let Some(read) = &self.waiting.read else {
            return modal;
        };
        let place = read.script.clone();
        let place = self.file_of(&place).unwrap_or_else(|| text(&place));
        let editor = read.editor.clone();
        let shown = changed(&ElementId::from("waiting-shown"), &place, window, cx);
        let faint = palette(cx).faint;
        let whole = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .opacity(shown)
            .child(
                div()
                    .flex_none()
                    .mono(12.0)
                    .text_color(faint)
                    .child(CutText::new("waiting-place", place)),
            )
            .child(div().flex_1().min_h_0().child(editor));
        let list = self.waiting.is_list.then(|| self.waiting_list(cx));
        modal.child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .gap(px(16.0))
                .children(list)
                .child(whole),
        )
    }

    fn waiting_list(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let now = cx.background_executor().now();
        let scripts: Vec<PathBuf> = self.waiting.scripts.iter().cloned().collect();
        let chosen = self.waiting.chosen.clone();
        let at = scripts.iter().position(|it| Some(it) == chosen.as_ref());
        let lines = scripts.iter().map(|it| (row_id(it), it.clone()));
        self.waiting.lines.sync(lines, now, cx.reduce_motion());
        let rows = self.waiting.lines.rows();
        let rows: Vec<(PathBuf, Placement)> =
            rows.map(|row| (row.value.clone(), row.placement)).collect();
        let library = cx.weak_entity();
        let faint = palette(cx).faint;
        let list = KeyList::new(
            "waiting-list",
            "Texts without their script",
            &self.waiting.scroll,
            None,
        )
        .track_focus(&self.waiting.focus)
        .chosen(at)
        .on_choose(move |to, _, cx| {
            // It is what is drawn: it is there.
            let _ = library.update(cx, |library, cx| {
                library.waiting.chosen = scripts.get(to).cloned();
                cx.notify();
            });
        });
        let list = rows.into_iter().fold(list, |list, (script, placement)| {
            let id = row_id(&script);
            let is_chosen = chosen.as_ref() == Some(&script);
            let asked = script.clone();
            let row = ListRow::new(id.clone(), name_of(&script))
                .leading(icon(Icon::Lucide("code")).text_color(faint))
                .line(self.folder_of(&script))
                .mono_line()
                .selected(is_chosen)
                .on_click(cx.listener(move |library, _, _, cx| {
                    // One that fades away is not there any more.
                    if library.waiting.has(&asked) {
                        library.waiting.chosen = Some(asked.clone());
                        cx.notify();
                    }
                }));
            list.item(format!("{id}-item"), placement, row)
        });
        div().flex_none().w(px(LIST)).h_full().child(list)
    }

    /// The folder a script was in, from the opened one, which has its name.
    fn folder_of(&self, script: &Path) -> SharedString {
        let parent = script.parent().unwrap_or(script);
        match self.folder().map(Folder::root) {
            Some(root) if root == parent => text(root.file_name().map_or(root, Path::new)),
            _ => self.file_of(parent).unwrap_or_else(|| text(parent)),
        }
    }

    /// The text of the script that is chosen has its editor, where it is only read.
    fn read_waiting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((script, draft)) = self.waiting_text(cx) else {
            return;
        };
        let read = self.waiting.read.as_ref();
        if read.is_some_and(|read| read.script == script && read.text == draft.text) {
            return;
        }
        let editor = script_to_read(&script, &draft.text, window, cx);
        self.waiting.read = Some(Shown {
            script,
            text: draft.text,
            editor,
        });
    }
}

fn row_id(script: &Path) -> String {
    format!("waiting-{}", script.display())
}

/// Whether a script came back, with a model that leads to it. For places, their model is enough.
fn is_back(folder: &Folder, script: &Path, model: &Path) -> bool {
    if is_by_hand(script) {
        return !has_no_model(folder, model);
    }
    let project = Folder::open(project::root_of(folder));
    project.is_ok_and(|project| !is_gone(&project, script) && !is_gone(folder, model))
}
