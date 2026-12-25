//! The size that the project gives to a model, `ka size` of the window: written when the view asks for
//! it and only then, with its undo, and said over the picture with what gives it back as its file. The
//! rules are those of the core.

use std::path::{Path, PathBuf};

use gpui_design_system::color::mix;
use gpui_design_system::motion::HOVER;
use gpui_design_system::{
    Icon, Menu, Toast, Tooltip, Type, changed, enter, fade, look, palette, pressable, toast,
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
use super::variants::Done;
use crate::output::{message_line, shown};
use crate::window::rows::Row;
use crate::window::sizes::times;
use crate::window::view::Resize;

/// The toast of what could not be written.
const REFUSED: &str = "size-not-kept";

/// What gives a model back as its file, over the picture.
pub struct Sizing {
    focus: FocusHandle,
    /// The one that was opened last.
    menu: Option<Entity<Menu>>,
}

impl Sizing {
    pub fn new(cx: &mut Context<Library>) -> Self {
        Self {
            focus: cx.focus_handle(),
            menu: None,
        }
    }
}

/// What was written of the size of a model, and can be taken back.
pub struct SizeKept {
    said: Resized,
    model: PathBuf,
    /// How many times something was tried before: what was done last is taken back first.
    pub after: u64,
}

/// What came of a writing: how the line was and is, what corrects the model then, whether the file
/// changed, and how it is said.
struct Wrote {
    said: Resized,
    now: Option<Correction>,
    done: Written,
    file: String,
}

/// For the background.
fn write(
    folder: &Folder,
    model: &Path,
    change: impl FnOnce(&Folder, &Path) -> Result<(Resized, Sizes, Written), ProjectError>,
) -> Result<Wrote, String> {
    // A link is said by the place where it leads.
    let real = folder.locate(model).map_err(ProjectError::Unreadable);
    let wrote = real.and_then(|real| {
        let (said, sizes, done) = change(folder, &real)?;
        Ok((said, sizes.of(&real), done))
    });
    let (said, now, done) = wrote.map_err(|error| of_file(folder, &error))?;
    Ok(Wrote {
        said,
        now,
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
        let resize = move |folder: &Folder, real: &Path| project::resize(folder, real, factor);
        let has_begun = self.begin_size(&path, resize, cx, move |library, model, wrote, cx| {
            let wrote = match wrote {
                Ok(wrote) => wrote,
                Err(why) => return size_not_kept(&why, cx),
            };
            if wrote.done == Written::Unchanged {
                // Something else has just written the same.
                return;
            }
            let last = SizeKept {
                said: wrote.said,
                model,
                after: library.varying.tries,
            };
            library.varying.steps.push(Done::Sized(Box::new(last)));
            toast::withdraw(REFUSED, cx);
            let this = cx.weak_entity();
            let title = match said {
                Some(said) => format!("{name} is {said}"),
                None => as_it_is(&name, wrote.now.as_ref()),
            };
            let said = Toast::success(title).detail(format!("Written in {}", shown(&wrote.file)));
            let said = said.action("Undo", move |_, cx: &mut App| {
                // The window may be closed.
                let _ = this.update(cx, Self::undo);
            });
            toast(said.keyed(DONE), cx);
        });
        if !has_begun {
            return size_not_kept("Something else is being written.", cx);
        }
        // It is seen at once, and goes back when it cannot be written.
        if let Some(file) = self.file_of(&row.place.path) {
            self.view
                .update(cx, |view, cx| view.expect_size(&file, factor, cx));
        }
    }

    pub(super) fn take_size_back(&mut self, last: Box<SizeKept>, cx: &mut Context<Self>) {
        let (path, kept) = (last.model.clone(), last.said.clone());
        let name = Row::of(Path::new(""), path.clone()).name;
        let back = move |folder: &Folder, _: &Path| project::take_size_back(folder, &kept);
        let has_begun = self.begin_size(&path, back, cx, move |library, _, wrote, cx| {
            let notice = match wrote {
                Err(why) => {
                    // It may be possible later.
                    library.varying.steps.push(Done::Sized(last));
                    return size_not_kept(&why, cx);
                }
                Ok(wrote) if wrote.done == Written::Unchanged => {
                    Toast::notice("Nothing was undone").detail("It was changed elsewhere since.")
                }
                Ok(wrote) => {
                    let title = as_it_is(&shown(&name), wrote.now.as_ref());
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

    /// Whether nothing else is being written. `then` says what was done, once the model has its size.
    fn begin_size(
        &mut self,
        model: &Path,
        change: impl FnOnce(&Folder, &Path) -> Result<(Resized, Sizes, Written), ProjectError>
        + Send
        + 'static,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, PathBuf, Result<Wrote, String>, &mut Context<Self>) + 'static,
    ) -> bool {
        let Some(folder) = self.folder().cloned() else {
            return false;
        };
        if self.kept.is_saving || !self.varying.begin() {
            return false;
        }
        let (round, model) = (self.varying.round(), model.to_owned());
        cx.spawn(async move |library, cx| {
            let of = model.clone();
            let wrote = cx.background_spawn(async move { write(&folder, &of, change) });
            let wrote = wrote.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() != round {
                    return;
                }
                library.varying.end();
                let factor = wrote.as_ref().ok().map(|wrote| {
                    let now = wrote.now.as_ref();
                    now.map_or(1.0, |correction| correction.factor)
                });
                if let Some(file) = library.file_of(&model) {
                    library
                        .view
                        .update(cx, |view, cx| view.size_is(&file, factor, cx));
                }
                if factor.is_some() {
                    // The watch tells it too, but later.
                    library.look_again(cx);
                    library.look_at_guest(cx);
                }
                then(library, model, wrote, cx);
                library.say_last(cx);
            });
        })
        .detach();
        true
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
                library.open_size_menu(&row, &correction, window, cx);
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
    /// is given back.
    fn open_size_menu(
        &mut self,
        row: &Row,
        correction: &Correction,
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
        let menu = cx.new(|cx| {
            Menu::new("size-more", "Size", cx)
                .context()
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
        menu.update(cx, |menu, cx| menu.open_at(None, window, cx));
        self.sizing.menu = Some(menu);
        cx.notify();
    }
}

/// The model is back to the size it had.
fn size_not_kept(why: &str, cx: &mut App) {
    message_line(
        "warning",
        None,
        None,
        &format!("{FILE} is not changed: {why}"),
    );
    let failure = Toast::failure("The size of the model was not changed");
    toast(failure.detail(shown(why)).keyed(REFUSED), cx);
}
