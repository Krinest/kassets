//! The size that the project gives to a model, `ka size` of the window: written when the view asks for
//! it and only then, with its undo, and said over the picture with what gives it back as its file. The
//! rules are those of the core.

use std::path::{Path, PathBuf};

use gpui_design_system::color::mix;
use gpui_design_system::motion::HOVER;
use gpui_design_system::{
    Icon, ListAnchor, Menu, Toast, Tooltip, Type, changed, enter, fade, look, palette, pressable,
    toast,
};
use gpui_kit::{
    AnyElement, App, AppContext, Context, ElementId, Entity, FocusHandle, InteractiveElement,
    IntoElement, ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Window,
    div, px,
};
use kassets_core::Folder;
use kassets_core::project::{self, Done as Written, FILE, ProjectError, Resized};
use kassets_core::scripts::is_script;
use kassets_core::sizes::{Correction, Sizes};

use super::Library;
use super::filing::{DONE, file_of, of_file};
use super::scaling::{Of, size_entry};
use super::variants::Done;
use crate::output::{message_line, shown};
use crate::window::rows::Row;
use crate::window::sizes::times;
use crate::window::view::Resize;

/// The toast of what could not be written.
const REFUSED: &str = "size-not-kept";
const BUSY: &str = "Something else is being written.";

/// What gives a model back as its file, over the picture.
pub struct Sizing {
    focus: FocusHandle,
    /// The one that was opened last.
    pub(super) menu: Option<Entity<Menu>>,
    /// It was opened under the menu of the line.
    pub(super) is_under: bool,
}

impl Sizing {
    pub fn new(cx: &mut Context<Library>) -> Self {
        Self {
            focus: cx.focus_handle(),
            menu: None,
            is_under: false,
        }
    }
}

/// What was written of the size of a model, or of several at once, and can be taken back.
pub struct SizeKept {
    said: Vec<Resized>,
    /// The one it is of. None for several.
    model: Option<PathBuf>,
    /// How many times something was tried before: what was done last is taken back first.
    pub after: u64,
}

/// What came of a writing: how the lines were and are, what corrects the model it is of then, whether
/// the file changed, and how it is said.
struct Wrote {
    said: Vec<Resized>,
    now: Option<Correction>,
    /// The factor of the model that is shown. None when it is not known.
    shown: Option<f64>,
    done: Written,
    file: String,
}

type Writing = Result<(Vec<Resized>, Sizes, Written), ProjectError>;

/// For the background. `of` is the one it is about, when there is one, and `seen` the one that is shown.
fn write(
    folder: &Folder,
    (of, seen): (Option<&Path>, Option<&Path>),
    change: impl FnOnce(&Folder) -> Writing,
) -> Result<Wrote, String> {
    let (said, sizes, done) = change(folder).map_err(|error| of_file(folder, &error))?;
    // A link is said by the place where it leads.
    let real = |path: &Path| folder.locate(path).ok();
    let factor = |real: PathBuf| sizes.of(&real).map_or(1.0, |by| by.factor);
    Ok(Wrote {
        said,
        now: of.and_then(real).and_then(|real| sizes.of(&real)),
        // A script says its own.
        shown: (seen.filter(|path| !is_script(path)))
            .and_then(real)
            .map(factor),
        done,
        file: file_of(folder),
    })
}

/// How large a model is now, by what corrects it.
fn as_it_is(name: &str, now: Option<&Correction>) -> String {
    match now {
        Some(correction) if correction.factor != 1.0 => {
            let factor = times(correction.factor);
            match correction.is_own() {
                true => format!("{name} is {factor} its file"),
                false => format!(
                    "{name} is {factor} its file, as {}",
                    shown(&correction.place)
                ),
            }
        }
        _ => format!("{name} is as its file"),
    }
}

impl Library {
    /// The view asks for another size of the model it shows.
    pub(super) fn resize_asked(&mut self, asked: &Resize, cx: &mut Context<Self>) {
        let Some(row) = self.wanted().cloned() else {
            return;
        };
        // Another one was chosen since.
        if self.file_of(&row.place.path).as_ref() == Some(&asked.file) {
            self.write_size(&row, asked.factor, asked.said.clone(), cx);
        }
    }

    /// Writes it in the project: the one place where that is done.
    fn write_size(
        &mut self,
        row: &Row,
        factor: Option<f64>,
        said: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let (path, name) = (row.place.path.clone(), shown(&row.name));
        if is_script(&path) {
            // It says its own size.
            return;
        }
        let model = path.clone();
        let resize = move |folder: &Folder| {
            // A link is said by the place where it leads.
            let path = folder.locate(&path).map_err(ProjectError::Unreadable)?;
            let asked = project::Resize {
                path,
                is_folder: false,
                factor,
            };
            project::resize(folder, &[asked])
        };
        let of = Some(model.clone());
        let has_begun = self.begin_size(of, resize, cx, move |library, wrote, cx| match wrote {
            Ok(wrote) => {
                let title = match said {
                    Some(said) => format!("{name} is {said}"),
                    None => as_it_is(&name, wrote.now.as_ref()),
                };
                library.size_kept(wrote, Some(model), title, cx);
            }
            Err(why) => size_not_kept(&why, cx),
        });
        if !has_begun {
            return size_not_kept(BUSY, cx);
        }
        // It is seen at once, and goes back when it cannot be written.
        if let Some(file) = self.file_of(&row.place.path) {
            self.view
                .update(cx, |view, cx| view.expect_size(&file, factor, cx));
        }
    }

    /// Writes the size of several models at once, or of a folder, which is already seen. `said` is what
    /// is said of it.
    pub(super) fn write_sizes(
        &mut self,
        ask: impl FnOnce(&Folder) -> Result<Vec<project::Resize>, ProjectError> + Send + 'static,
        said: String,
        cx: &mut Context<Self>,
    ) {
        let resize = move |folder: &Folder| project::resize(folder, &ask(folder)?);
        let has_begun = self.begin_size(None, resize, cx, move |library, wrote, cx| match wrote {
            Ok(wrote) => library.size_kept(wrote, None, said, cx),
            Err(why) => sizes_not_kept(&why, cx),
        });
        if !has_begun {
            sizes_not_kept(BUSY, cx);
            // The model goes back to the size it had.
            if let Some(file) = self.wanted().and_then(|row| self.file_of(&row.place.path)) {
                self.view
                    .update(cx, |view, cx| view.size_is(&file, None, cx));
            }
        }
    }

    /// It is in the file: it is said, with what takes it back.
    fn size_kept(
        &mut self,
        wrote: Wrote,
        model: Option<PathBuf>,
        title: String,
        cx: &mut Context<Self>,
    ) {
        if wrote.done == Written::Unchanged {
            // Something else has just written the same.
            return;
        }
        let last = SizeKept {
            said: wrote.said,
            model,
            after: self.varying.tries,
        };
        self.varying.steps.push(Done::Sized(Box::new(last)));
        toast::withdraw(REFUSED, cx);
        let this = cx.weak_entity();
        let said = Toast::success(title).detail(format!("Written in {}", shown(&wrote.file)));
        let said = said.action("Undo", move |_, cx: &mut App| {
            // The window may be closed.
            let _ = this.update(cx, Self::undo);
        });
        toast(said.keyed(DONE), cx);
    }

    pub(super) fn take_size_back(&mut self, last: Box<SizeKept>, cx: &mut Context<Self>) {
        let (of, kept) = (last.model.clone(), last.said.clone());
        let name = of.clone().map(|path| Row::of(Path::new(""), path).name);
        let back = move |folder: &Folder| project::take_sizes_back(folder, &kept);
        let has_begun = self.begin_size(of, back, cx, move |library, wrote, cx| {
            let notice = match wrote {
                Err(why) => {
                    // It may be possible later.
                    let is_one = last.model.is_some();
                    library.varying.steps.push(Done::Sized(last));
                    return match is_one {
                        true => size_not_kept(&why, cx),
                        false => sizes_not_kept(&why, cx),
                    };
                }
                Ok(wrote) if wrote.done == Written::Unchanged => {
                    Toast::notice("Nothing was undone").detail("It was changed elsewhere since.")
                }
                Ok(wrote) => {
                    let title = match &name {
                        Some(name) => as_it_is(&shown(name), wrote.now.as_ref()),
                        None => "The sizes are as they were".to_owned(),
                    };
                    let file = shown(&wrote.file);
                    Toast::notice(title)
                        .detail(format!("Written in {file}"))
                        .keyed(DONE)
                }
            };
            toast(notice, cx);
        });
        if has_begun {
            toast::withdraw(DONE, cx);
        }
    }

    /// Whether nothing else is being written. `of` is the model it is about, None for several. `then`
    /// says what was done, once the model that is shown has its size.
    fn begin_size(
        &mut self,
        of: Option<PathBuf>,
        change: impl FnOnce(&Folder) -> Writing + Send + 'static,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Result<Wrote, String>, &mut Context<Self>) + 'static,
    ) -> bool {
        let Some(folder) = self.folder().cloned() else {
            return false;
        };
        if self.kept.is_saving || !self.varying.begin() {
            return false;
        }
        // What the row of the bar tries was counted on what the project says before.
        self.leave_sizes(cx);
        let round = self.varying.round();
        let seen = self.wanted().map(|row| row.place.path.clone());
        cx.spawn(async move |library, cx| {
            let of_whom = seen.clone();
            let wrote = cx.background_spawn(async move {
                write(&folder, (of.as_deref(), of_whom.as_deref()), change)
            });
            let wrote = wrote.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() != round {
                    return;
                }
                library.varying.end();
                let factor = wrote.as_ref().ok().and_then(|wrote| wrote.shown);
                if let Some(file) = seen.and_then(|seen| library.file_of(&seen)) {
                    library
                        .view
                        .update(cx, |view, cx| view.size_is(&file, factor, cx));
                }
                if wrote.is_ok() {
                    // The watch tells it too, but later.
                    library.look_again(cx);
                    library.look_at_guest(cx);
                    library.corrected_again(cx);
                }
                then(library, wrote, cx);
                library.say_last(cx);
            });
        })
        .detach();
        true
    }

    /// The correction of the model that is shown, and its factor as the pill says it. None when the
    /// project does not correct it.
    pub(super) fn corrected(&self, row: &Row, cx: &App) -> Option<(SharedString, Correction)> {
        let file = self.file_of(&row.place.path)?;
        let model = self.view.read(cx).shown().filter(|it| it.file == file)?;
        let correction = model.correction.clone().filter(|it| it.factor != 1.0)?;
        Some((times(correction.factor).into(), correction))
    }

    /// Over the picture: that the project corrects the model that is shown. A click gives it back as
    /// its file.
    pub(super) fn size_pill(
        &mut self,
        row: &Row,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let file = self.file_of(&row.place.path)?;
        let model = self.view.read(cx).shown().filter(|it| it.file == file)?;
        let correction = model.correction.clone();
        let Some(correction) = correction.filter(|it| it.factor != 1.0) else {
            self.sizing.menu = None;
            return None;
        };
        let factor: SharedString = times(correction.factor).into();
        let by = match correction.is_own() {
            true => String::new(),
            false => format!(", by {}", shown(&correction.place)),
        };
        let said = format!("Size corrected {factor}{by}");
        let tooltip = SharedString::from(format!("× {}{by}, in {FILE}", correction.factor));
        let focus = &self.sizing.focus;
        let has_keys = focus.is_focused(window) && window.last_input_was_keyboard();
        let lit = fade("size-lit", has_keys, HOVER, window, cx);
        let read = changed(&ElementId::from("size-said"), &factor, window, cx);
        let (colors, sizes) = (palette(cx), look().sizes);
        let row = row.clone();
        let pill = div()
            .id("size-pill")
            .role(Role::Button)
            .aria_label(said)
            .track_focus(&focus.clone().tab_stop(true))
            .tooltip(move |_, cx| Tooltip::view(tooltip.clone(), cx))
            .flex_none()
            .h(sizes.pill)
            .px(sizes.pill_padding)
            .flex()
            .items_center()
            .mono(11.5)
            .text_color(colors.text)
            .cursor_pointer()
            .on_click(cx.listener(move |library, _, window, cx| {
                library.open_size_menu(&row, &correction, None, window, cx);
            }));
        let pill = pressable(pill, move |pill, hover, pressed| {
            let on = lit.max(hover).max(pressed);
            pill.rounded(px(7.0))
                .border_1()
                .bg(colors.field)
                .border_color(mix(colors.field_line, colors.focus_line, on))
                .child(div().opacity(read).child(factor))
        });
        let menu = self.sizing.menu.clone();
        let menu = div().absolute().left_0().bottom_0().children(menu);
        let pill = div().relative().flex_none().child(pill).child(menu);
        Some(enter("size-there", 0, pill).into_any_element())
    }

    /// What can be done of a correction here. The one of a folder is of all its models: only this one
    /// is given back. It opens `under` the menu of the line when the pill has no room there.
    pub(super) fn open_size_menu(
        &mut self,
        row: &Row,
        correction: &Correction,
        under: Option<&ListAnchor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let place = shown(&correction.place);
        let factor = times(correction.factor);
        let (label, detail) = match correction.is_own() {
            true => ("As its file", format!("{FILE} has {factor} for it")),
            false => (
                "This model as its file",
                format!("{place} stays {factor} in {FILE}"),
            ),
        };
        let (library, row) = (cx.weak_entity(), row.clone());
        let opening = library.clone();
        let menu = cx.new(|cx| {
            let menu = Menu::new("size-more", "Size", cx);
            // A menu of a context opens where it is drawn, under the pill.
            let menu = match under {
                Some(_) => menu,
                None => menu.context(),
            };
            size_entry(menu, "size-of", Of::Chosen, opening)
                .entry(
                    "size-as-file",
                    label,
                    Some(Icon::Lucide("rotate-ccw")),
                    move |_, cx| {
                        // The window may be closed.
                        let _ = library.update(cx, |library, cx| {
                            library.write_size(&row, Some(1.0), None, cx);
                        });
                    },
                )
                .detail(detail)
        });
        menu.update(cx, |menu, cx| match under {
            Some(under) => {
                menu.under(Some(under), cx);
                menu.open(window, cx);
            }
            None => menu.open_at(None, window, cx),
        });
        self.sizing.menu = Some(menu);
        self.sizing.is_under = under.is_some();
        cx.notify();
    }
}

/// The model is back to the size it had.
fn size_not_kept(why: &str, cx: &mut App) {
    not_kept("The size of the model was not changed", why, cx);
}

/// The same for several.
pub(super) fn sizes_not_kept(why: &str, cx: &mut App) {
    not_kept("The sizes were not changed", why, cx);
}

fn not_kept(title: &str, why: &str, cx: &mut App) {
    message_line(
        "warning",
        None,
        None,
        &format!("{FILE} is not changed: {why}"),
    );
    let failure = Toast::failure(title.to_owned());
    toast(failure.detail(shown(why)).keyed(REFUSED), cx);
}
