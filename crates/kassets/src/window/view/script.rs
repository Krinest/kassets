//! The side of the script in the panel: the text the model comes from, with a tab for each script it
//! uses. It is read from the disk away from the window, only while it is seen, and nothing is run for
//! that. Each script keeps its editor, with where it was read and what is in it apart from what is on
//! the disk.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use gpui_design_system::{
    Button, CodeEditor, CodeEvent, EmptyState, Icon, LineMark, Tabs, Tone, palette,
};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Div, Entity, EventEmitter, Focusable, InteractiveElement,
    IntoElement, ParentElement, SharedString, Styled, Subscription, Task, Window, div, px,
};
use kassets_core::scripts::{Text, texts};
use kassets_core::{Folder, project};

use super::history::FOOT;
use super::panel::WIDTH;
use super::{ModelView, Trouble, luau};
use crate::output::shown;
use crate::window::said::sentence;
use crate::window::tabs::end;

/// What the script takes of the window, and the least and the most of it. Less holds no line of code.
const SHARE: f32 = 0.42;
const LEAST: f32 = 400.0;
const MOST: f32 = 600.0;

/// The least it leaves to the model beside: the library, which leaves less, opens it in its tab. The
/// parts do not come by themselves where they would leave less.
const LEAST_MODEL: f32 = 400.0;

/// How long the lines that another tool changed are lit.
const LIT: Duration = Duration::from_secs(2);

/// More lines than that say nothing: the text is another one.
const MOST_LIT: usize = 60;

/// The scripts whose place is kept, of all the models that were looked at.
const MOST_SHEETS: usize = 60;

/// How long the desktop has to say that nothing opens a file.
const OPENS: Duration = Duration::from_secs(3);

/// Opens a file with the program of the user, or says why not. It may wait: it is for the background.
pub type Opener = Arc<dyn Fn(&Path) -> Result<(), String> + Send + Sync>;

/// The script is asked for where there is no room for it beside the model.
pub struct NeedsRoom;

impl EventEmitter<NeedsRoom> for ModelView {}

/// What the last run of a script says of its text.
pub struct Answer {
    /// The script itself, as the list gives it.
    pub path: PathBuf,
    /// The other ones it read, when it gave its model.
    pub used: Option<Vec<PathBuf>>,
    /// The script that is wrong, from the root of the project, and its line.
    pub wrong: Option<(PathBuf, u32)>,
}

pub struct Scripting {
    /// The side of the script was asked for. It stays from a model to the next.
    pub is_on: bool,
    /// It has its place beside the model, where that is shown.
    has_room: bool,
    /// The script of the model that is looked at. None for a file.
    of: Option<Answer>,
    /// It gave no model: those it names are read too.
    is_named: bool,
    /// The line that is wrong was not shown yet.
    is_wrong_new: bool,
    /// What is on the disk may not be what is known of it.
    is_due: bool,
    is_reading: bool,
    _reading: Option<Task<()>>,
    /// What was read, until the window takes it.
    arrived: Option<(PathBuf, Vec<Text>)>,
    /// The script the tabs are of.
    tabs_of: PathBuf,
    tabs: Vec<PathBuf>,
    /// The tab that each script was left on.
    left: HashMap<PathBuf, PathBuf>,
    sheets: HashMap<PathBuf, Sheet>,
    /// How many editors were made: each has its name.
    made: usize,
    /// The keyboard goes to the text once it is there.
    pub wants_keys: bool,
    pub opener: Opener,
}

/// A script, by its real path.
struct Sheet {
    /// What is on the disk, or why it is not shown.
    disk: Result<Arc<str>, SharedString>,
    /// None until it is looked at.
    editor: Option<Entity<CodeEditor>>,
    /// The lines that just changed.
    lit: Vec<usize>,
    _lighting: Option<Task<()>>,
    _told: Option<Subscription>,
}

impl Default for Scripting {
    fn default() -> Self {
        Self {
            is_on: false,
            has_room: true,
            of: None,
            is_named: false,
            is_wrong_new: false,
            is_due: false,
            is_reading: false,
            _reading: None,
            arrived: None,
            tabs_of: PathBuf::new(),
            tabs: Vec::new(),
            left: HashMap::new(),
            sheets: HashMap::new(),
            made: 0,
            wants_keys: false,
            opener: Arc::new(open_outside),
        }
    }
}

impl Scripting {
    /// Another folder is opened: nothing of the one before is left, but the side that is shown.
    pub fn leave(&mut self) {
        *self = Self {
            is_on: self.is_on,
            has_room: self.has_room,
            made: self.made,
            opener: self.opener.clone(),
            ..Self::default()
        };
    }

    /// The model that is looked at comes from a script.
    pub fn has_script(&self) -> bool {
        self.of.is_some()
    }

    fn is_shown(&self) -> bool {
        self.is_on && self.has_room && self.has_script()
    }

    /// Whether the keyboard is on the text.
    pub fn has_keys(&self, window: &Window, cx: &App) -> bool {
        let editors = self.sheets.values().filter_map(|it| it.editor.as_ref());
        let mut focuses = editors.map(|editor| editor.focus_handle(cx));
        focuses.any(|focus| focus.contains_focused(window, cx))
    }

    /// The tab that is shown.
    fn at(&self) -> usize {
        let left = self.left.get(&self.tabs_of);
        let at = left.and_then(|left| self.tabs.iter().position(|tab| tab == left));
        at.unwrap_or(0)
    }

    fn path(&self) -> Option<&PathBuf> {
        self.tabs.get(self.at())
    }

    fn editor(&self) -> Option<&Entity<CodeEditor>> {
        self.sheets.get(self.path()?)?.editor.as_ref()
    }

    /// The tab of the script that is wrong, and its line.
    fn wrong(&self) -> Option<(&PathBuf, usize)> {
        let (file, line) = self.of.as_ref()?.wrong.as_ref()?;
        // What is under a folder may end as what is at the root.
        let tabs = self.tabs.iter().filter(|tab| tab.ends_with(file));
        let tab = tabs.min_by_key(|tab| tab.components().count())?;
        Some((tab, (*line).max(1) as usize))
    }

    /// Leaves those that no tab shows once there are many, but for what is not saved.
    fn forget_some(&mut self, cx: &App) {
        if self.sheets.len() <= MOST_SHEETS {
            return;
        }
        let tabs = &self.tabs;
        self.sheets.retain(|path, sheet| {
            let is_unsaved = (sheet.editor.as_ref()).is_some_and(|it| it.read(cx).differs());
            is_unsaved || tabs.contains(path)
        });
    }
}

impl ModelView {
    /// Whether the panel, when it is there, shows the script.
    pub fn is_script_side(&self) -> bool {
        self.scripting.is_shown()
    }

    /// The width of the panel with the script, in this window.
    pub(super) fn script_width(window: &Window) -> f32 {
        let whole = f32::from(window.viewport_size().width);
        (whole * SHARE).clamp(LEAST, MOST).min(whole)
    }

    /// Says how much of the window is for the view. `is_alone` when nothing else could give it more.
    pub fn has_width(&mut self, width: f32, is_alone: bool, window: &Window) {
        let has_room = is_alone || width - Self::script_width(window) >= LEAST_MODEL;
        self.scripting.has_room = has_room;
        self.panel.has_room = width - WIDTH >= LEAST_MODEL;
    }

    /// The script of the model that is looked at was run, or could not be. None for a file.
    pub fn script_answers(&mut self, answer: Option<Answer>, cx: &mut Context<Self>) {
        let scripting = &mut self.scripting;
        let before = scripting.of.take();
        let Some(mut answer) = answer else {
            scripting.is_wrong_new = false;
            if before.is_some() {
                cx.notify();
            }
            return;
        };
        let before = before.filter(|before| before.path == answer.path);
        let was_wrong = before.as_ref().and_then(|before| before.wrong.clone());
        scripting.is_wrong_new = answer.wrong.is_some() && answer.wrong != was_wrong;
        if answer.used.is_none() {
            // Those of the last good run, with what is named now.
            scripting.of = Some(Answer {
                used: before.and_then(|before| before.used),
                ..answer
            });
            scripting.is_named = true;
        } else {
            answer.wrong = None;
            scripting.of = Some(answer);
            scripting.is_named = false;
        }
        scripting.is_due = true;
        cx.notify();
    }

    /// Scripts changed on the disk.
    pub fn scripts_changed(&mut self, cx: &mut Context<Self>) {
        self.scripting.is_due = true;
        cx.notify();
    }

    /// Brings the side of the script up to date, before it is drawn.
    pub(super) fn settle_script(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !(self.has_panel() && self.is_script_side()) {
            // It went away with the model.
            if self.scripting.has_keys(window, cx) {
                window.focus(&self.focus, cx);
            }
            return;
        }
        if std::mem::take(&mut self.scripting.is_due) {
            self.read_script(cx);
        }
        if let Some((of, texts)) = self.scripting.arrived.take() {
            self.take_texts(of, texts, window, cx);
        }
        self.make_editor(window, cx);
        let is_over = !self.scripting.is_reading;
        if is_over && std::mem::take(&mut self.scripting.wants_keys)
            // One that cannot be shown has no use for them.
            && let Some(editor) = self.scripting.editor()
        {
            window.focus(&editor.focus_handle(cx), cx);
        }
    }

    fn read_script(&mut self, cx: &mut Context<Self>) {
        let (Some(folder), Some(of)) = (self.folder.clone(), &self.scripting.of) else {
            return;
        };
        let path = of.path.clone();
        let used = of.used.clone().unwrap_or_default();
        let is_named = self.scripting.is_named;
        let reading = cx.background_spawn(async move {
            // The project may be above the folder that is opened, as for a run.
            let texts = match Folder::open(project::root_of(&folder)) {
                Ok(project) => texts(&project, &path, &used, is_named),
                Err(error) => vec![Text {
                    path: path.clone(),
                    text: Err(error.to_string()),
                }],
            };
            (path, texts)
        });
        self.scripting.is_reading = true;
        self.scripting._reading = Some(cx.spawn(async move |view, cx| {
            let read = reading.await;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                view.scripting.is_reading = false;
                view.scripting.arrived = Some(read);
                cx.notify();
            });
        }));
    }

    fn take_texts(
        &mut self,
        of: PathBuf,
        texts: Vec<Text>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let had_keys = self.scripting.has_keys(window, cx);
        let before = self.scripting.path().cloned();
        self.scripting.tabs = texts.iter().map(|text| text.path.clone()).collect();
        self.scripting.tabs_of = of;
        for Text { path, text } in texts {
            let disk = text.map_err(|why| SharedString::from(sentence(&why)));
            self.take_text(path, disk, window, cx);
        }
        self.scripting.forget_some(cx);
        if had_keys && self.scripting.path() != before.as_ref() {
            window.focus(&self.focus, cx);
            self.scripting.wants_keys = true;
        }
        for path in self.scripting.tabs.clone() {
            self.mark_lines(&path, cx);
        }
    }

    /// A text that is as saved follows the disk, and what changed in it is lit a moment.
    fn take_text(
        &mut self,
        path: PathBuf,
        disk: Result<Arc<str>, SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(sheet) = self.scripting.sheets.get_mut(&path) else {
            let sheet = Sheet {
                disk,
                editor: None,
                lit: Vec::new(),
                _lighting: None,
                _told: None,
            };
            self.scripting.sheets.insert(path, sheet);
            return;
        };
        if sheet.disk == disk {
            return;
        }
        sheet.disk = disk;
        let (Ok(text), Some(editor)) = (&sheet.disk, &sheet.editor) else {
            return;
        };
        if editor.read(cx).differs() {
            return;
        }
        let lit = changed(&editor.read(cx).text(cx), text);
        let text = SharedString::from(text.clone());
        editor.update(cx, |editor, cx| {
            editor.set_text(text.clone(), window, cx);
            editor.set_saved(text, cx);
        });
        sheet.lit = lit;
        sheet._lighting = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(LIT).await;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                if let Some(sheet) = view.scripting.sheets.get_mut(&path) {
                    sheet.lit.clear();
                    view.mark_lines(&path, cx);
                }
            });
        }));
    }

    /// The editor of the tab that is shown is made the first time.
    fn make_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.scripting.path().cloned() else {
            return;
        };
        let Some(sheet) = self.scripting.sheets.get_mut(&path) else {
            return;
        };
        if sheet.editor.is_none()
            && let Ok(text) = &sheet.disk
        {
            let id = SharedString::from(format!("script-{}", self.scripting.made));
            self.scripting.made += 1;
            let label = format!("The text of {}", name_of(&path));
            let text = SharedString::from(text.clone());
            let editor = cx.new(|cx| {
                let mut editor = CodeEditor::new(id, label, text, window, cx);
                editor.set_colouring(luau::colour, cx);
                editor.set_read_only(true, cx);
                editor
            });
            let told =
                cx.subscribe_in(&editor, window, |view, _, event: &CodeEvent, window, cx| {
                    if *event == CodeEvent::Left {
                        window.focus(&view.focus, cx);
                    }
                });
            sheet.editor = Some(editor);
            sheet._told = Some(told);
            self.mark_lines(&path, cx);
        }
        let wrong = self.scripting.wrong();
        let wrong = wrong.filter(|(tab, _)| **tab == path).map(|(_, line)| line);
        // A text that is still to be read may be another one.
        if !self.scripting.is_reading
            && std::mem::take(&mut self.scripting.is_wrong_new)
            && let (Some(line), Some(editor)) = (wrong, self.scripting.editor())
        {
            editor
                .clone()
                .update(cx, |editor, cx| editor.go_to_line(line, cx));
        }
    }

    fn mark_lines(&self, path: &Path, cx: &mut Context<Self>) {
        let Some(sheet) = self.scripting.sheets.get(path) else {
            return;
        };
        let Some(editor) = &sheet.editor else { return };
        let wrong = self
            .scripting
            .wrong()
            .filter(|(tab, _)| tab.as_path() == path);
        let wrong = wrong.map(|(_, line)| LineMark::new(line, Tone::Fail, Icon::Warning));
        let lit = sheet.lit.iter();
        let lit = lit.map(|line| LineMark::new(*line, Tone::Ok, Icon::Edit));
        let marks: Vec<LineMark> = lit.chain(wrong).collect();
        editor.update(cx, |editor, cx| editor.set_marks(marks, cx));
    }

    fn choose_script(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.scripting.tabs.get(at).cloned() else {
            return;
        };
        if self.scripting.has_keys(window, cx) {
            window.focus(&self.focus, cx);
            self.scripting.wants_keys = true;
        }
        let of = self.scripting.tabs_of.clone();
        self.scripting.left.insert(of, path);
        cx.notify();
    }

    /// Opens the script that is shown with the program of the user. What goes wrong is said.
    fn open_script(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.scripting.path().cloned() else {
            return;
        };
        let opener = self.scripting.opener.clone();
        let title = format!("{} does not open", name_of(&path));
        let opening = cx.background_spawn(async move { opener(&path) });
        cx.spawn(async move |view, cx| {
            if let Err(why) = opening.await {
                // The view may be closed.
                let _ = view.update(cx, |_, cx| {
                    cx.emit(Trouble {
                        title: title.into(),
                        why: sentence(&why).into(),
                    });
                });
            }
        })
        .detach();
    }

    /// The tabs, the text and the foot, as wide as the panel with the script.
    pub(super) fn script_side(&self, cx: &mut Context<Self>) -> Div {
        let colors = palette(cx);
        let scripting = &self.scripting;
        let tabs = (scripting.tabs.len() > 1).then(|| {
            let mut tabs = Tabs::new("script-tabs", "Scripts of the model", scripting.at());
            for name in names(&scripting.tabs) {
                tabs = tabs.tab(name.clone(), name);
            }
            let view = cx.weak_entity();
            let tabs = tabs.on_choose(move |at, window, cx| {
                // It is what is drawn: it is there.
                let _ = view.update(cx, |view, cx| view.choose_script(at, window, cx));
            });
            div()
                .id("script-tabs-around")
                .flex_none()
                .bg(colors.rail)
                // A press leaves the keyboard where it is.
                .capture_any_mouse_down(|_, window, _| window.prevent_default())
                .child(tabs)
        });
        let sheet = scripting.path().and_then(|path| {
            let sheet = scripting.sheets.get(path)?;
            Some(match (&sheet.disk, &sheet.editor) {
                (Err(why), _) => {
                    let title = format!("{} cannot be shown", name_of(path));
                    let said = EmptyState::new("script-unread", Icon::Warning, title);
                    said.line(why.clone()).selectable().into_any_element()
                }
                (Ok(_), Some(editor)) => editor.clone().into_any_element(),
                (Ok(_), None) => return None,
            })
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .children(tabs)
            .child(div().flex_1().min_h_0().p(px(6.0)).children(sheet))
            .child(self.script_foot(cx))
    }

    /// Where what saves the text goes too, once it can be written.
    fn script_foot(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = palette(cx);
        let out = Button::secondary("script-out", "Open in your editor")
            .leading(Icon::OpenInEditor)
            .disabled(self.scripting.path().is_none())
            .on_click(cx.listener(|view, _, _, cx| view.open_script(cx)));
        div()
            .flex_none()
            .flex()
            .items_center()
            .justify_end()
            .h(px(FOOT))
            .px(px(9.0))
            .bg(colors.rail)
            .border_t_1()
            .border_color(colors.line)
            .child(out)
            .into_any_element()
    }

    /// The names of the tabs, and which one is shown.
    #[cfg(test)]
    pub fn script_tabs(&self) -> (Vec<String>, usize) {
        let names = names(&self.scripting.tabs).into_iter();
        (names.map(String::from).collect(), self.scripting.at())
    }

    #[cfg(test)]
    pub fn script_editor(&self) -> Option<&Entity<CodeEditor>> {
        self.scripting.editor()
    }

    /// Why the script that is shown has no text.
    #[cfg(test)]
    pub fn script_unread(&self) -> Option<String> {
        let sheet = self.scripting.sheets.get(self.scripting.path()?)?;
        sheet.disk.as_ref().err().map(ToString::to_string)
    }

    #[cfg(test)]
    pub fn open_scripts_with(&mut self, opener: Opener) {
        self.scripting.opener = opener;
    }
}

fn name_of(path: &Path) -> String {
    shown(&path.file_name().unwrap_or_default().to_string_lossy())
}

/// The names of scripts, each after the shortest folder that tells it from those of the same name.
fn names(paths: &[PathBuf]) -> Vec<SharedString> {
    let name = |path: &PathBuf| {
        let others = paths.iter().filter(|other| *other != path);
        let others = others.filter(|other| other.file_name() == path.file_name());
        let others: Vec<&PathBuf> = others.collect();
        if others.is_empty() {
            return name_of(path).into();
        }
        let deepest = path.components().count();
        let is_enough = |length: &usize| {
            let folder = end(path, *length);
            others.iter().all(|other| end(other, *length) != folder)
        };
        let length = (1..deepest).find(is_enough).unwrap_or(deepest);
        let folder = shown(&end(path, length).to_string_lossy());
        format!("{folder}/{}", name_of(path)).into()
    };
    paths.iter().map(name).collect()
}

/// The lines of a text that the one before had not, as they are numbered. None when nothing is left
/// of it to compare with.
fn changed(before: &str, after: &str) -> Vec<usize> {
    let (before, after): (Vec<&str>, Vec<&str>) =
        (before.lines().collect(), after.lines().collect());
    let same = before.iter().zip(&after).take_while(|(a, b)| a == b);
    let first = same.count();
    let same = before[first..]
        .iter()
        .rev()
        .zip(after[first..].iter().rev());
    let last = after.len() - same.take_while(|(a, b)| a == b).count();
    if last - first > MOST_LIT {
        return Vec::new();
    }
    (first + 1..=last).collect()
}

/// Asks the desktop to open a file with the program the user chose for its kind.
fn open_outside(path: &Path) -> Result<(), String> {
    let quiet = || Stdio::null();
    let started = Command::new("xdg-open")
        .arg(path)
        .stdin(quiet())
        .stdout(quiet())
        .stderr(quiet())
        .spawn();
    let mut opening = started.map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => "xdg-open is not installed, and nothing else opens it".into(),
        _ => format!("xdg-open does not start: {error}"),
    })?;
    let pause = Duration::from_millis(50);
    for _ in 0..OPENS.as_millis() / pause.as_millis() {
        match opening.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) => return Err("no program of this desktop opens it".into()),
            Ok(None) => thread::sleep(pause),
            Err(error) => return Err(error.to_string()),
        }
    }
    // On some desktops it lasts as long as the program it started.
    thread::spawn(move || opening.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_of_the_same_name_say_their_folder() {
        let names = |paths: &[&str]| {
            let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
            let names = names(&paths).into_iter();
            names.map(String::from).collect::<Vec<_>>()
        };
        assert_eq!(names(&["/a/x.luau", "/a/y.luau"]), ["x.luau", "y.luau"]);
        assert_eq!(
            names(&["/a/b/x.luau", "/a/c/x.luau", "/a/y.luau"]),
            ["b/x.luau", "c/x.luau", "y.luau"]
        );
        assert_eq!(
            names(&["/a/b/d/x.luau", "/a/c/d/x.luau", "/a/e/x.luau"]),
            ["b/d/x.luau", "c/d/x.luau", "e/x.luau"]
        );
        // One is over the other.
        assert_eq!(
            names(&["/a/x.luau", "/a/a/x.luau"]),
            ["/a/x.luau", "a/a/x.luau"]
        );
    }

    #[test]
    fn the_lines_that_changed_are_found() {
        assert_eq!(changed("a\nb\nc", "a\nx\nc"), [2]);
        assert_eq!(changed("a\nb", "a\nb\nc\nd"), [3, 4]);
        assert_eq!(changed("a\na", "a\na\na"), [3]);
        // One that is gone leaves nothing to light.
        assert!(changed("a\nb\nc", "a\nc").is_empty());
        assert!(changed("a", "a").is_empty() && changed("a", "").is_empty());
        assert!(changed("", &"a\n".repeat(61)).is_empty());
    }

    #[test]
    fn what_the_desktop_does_not_open_is_said() {
        // Where nothing is installed, or on a desktop without a program for it.
        let said = open_outside(Path::new("/absent/of/kassets.luau"));
        assert!(said.is_err());
    }
}
