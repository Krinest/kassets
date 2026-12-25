//! How the project says its textures look from close: read when a folder is opened and again when
//! something else writes `kassets.toml`, written when the view asks for it and only then, with its
//! undo. The small pictures of the models follow it.

use gpui_design_system::{Toast, toast};
use gpui_kit::{App, AppContext, Context};
use kassets_core::Folder;
use kassets_core::pixels::Filter;
use kassets_core::project::{self, Done as Written, FILE, Said};

use super::Library;
use super::filing::{DONE, file_of, of_file};
use super::variants::Done;
use crate::output::{message_line, shown};
use crate::window::view::KeepPixels;

/// The toast of what could not be written.
const REFUSED: &str = "pixels-not-kept";

/// What the window knows of the reading of it.
#[derive(Default)]
pub struct Reading {
    /// Goes up with each reading and each writing: only the last one is listened to.
    turn: u64,
    /// Why it was not read, once that was said.
    told: Option<String>,
}

/// What was kept, and can be taken back.
pub struct PixelsKept {
    said: Said,
    /// How many times something was tried before: what was done last is taken back first.
    pub after: u64,
}

/// What the project says, or why that is not known. For the background.
pub(super) fn read(folder: &Folder) -> Result<Filter, String> {
    let said = project::textures(folder).map_err(|error| of_file(folder, &error))?;
    Ok(said.unwrap_or_default())
}

impl Library {
    /// It is read again, in the background.
    pub(super) fn pixels_again(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        self.pixels.turn += 1;
        let (round, turn) = (self.varying.round(), self.pixels.turn);
        cx.spawn(async move |library, cx| {
            let read = cx.background_spawn(async move { read(&folder) }).await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() == round && library.pixels.turn == turn {
                    library.pixels_read(read, cx);
                }
            });
        })
        .detach();
    }

    /// What is not understood changes nothing in what is seen.
    pub(super) fn pixels_read(&mut self, read: Result<Filter, String>, cx: &mut Context<Self>) {
        match read {
            Ok(filter) => {
                self.pixels.told = None;
                self.view
                    .update(cx, |view, cx| view.pixels_follow(filter, cx));
                self.pictures_follow(filter, cx);
            }
            Err(why) if self.pixels.told.as_ref() != Some(&why) => {
                message_line("warning", None, None, &why);
                let failure = Toast::failure("How textures look cannot be read");
                toast(failure.detail(shown(&why)), cx);
                self.pixels.told = Some(why);
            }
            Err(_) => {}
        }
    }

    /// The small pictures, those of the models and those of the variants, are made that way.
    fn pictures_follow(&mut self, filter: Filter, cx: &mut Context<Self>) {
        if let Some(pictures) = &mut self.pictures {
            pictures.draw_textures(filter);
        }
        if self.varying.draw_textures(filter) {
            let file = self.view.read(cx).in_picture().map(|(file, _)| file);
            if let Some(file) = file {
                self.draw_again(&file, cx);
            }
            self.shots_go_on(cx);
        }
        cx.notify();
    }

    /// Writes it in the project: the one place where that is done.
    pub(super) fn keep_pixels(&mut self, asked: KeepPixels, cx: &mut Context<Self>) {
        let KeepPixels(filter) = asked;
        let write = move |folder: &Folder| project::keep_textures(folder, filter);
        self.write_pixels(write, None, cx, move |library, said, done, file, cx| {
            if done == Written::Unchanged {
                // Something else has just written the same.
                return;
            }
            let after = library.varying.tries;
            let last = PixelsKept { said, after };
            library.varying.steps.push(Done::Pixels(Box::new(last)));
            toast::withdraw(REFUSED, cx);
            let this = cx.weak_entity();
            let title = format!("The project has {} textures", filter.name());
            let said = Toast::success(title).detail(format!("Written in {}", shown(&file)));
            let said = said.action("Undo", move |_, cx: &mut App| {
                // The window may be closed.
                let _ = this.update(cx, Self::undo);
            });
            toast(said.keyed(DONE), cx);
        });
    }

    pub(super) fn take_pixels_back(&mut self, last: Box<PixelsKept>, cx: &mut Context<Self>) {
        toast::withdraw(DONE, cx);
        let kept = last.said;
        let write = move |folder: &Folder| project::take_textures_back(folder, kept);
        self.write_pixels(write, Some(last), cx, move |_, said, done, _, cx| {
            let notice = match done {
                Written::Unchanged => {
                    Toast::notice("Nothing was undone").detail("It was changed elsewhere since.")
                }
                Written::Written | Written::Removed => {
                    let filter = said.after.unwrap_or_default();
                    let title = format!("The project has {} textures again", filter.name());
                    Toast::notice(title).keyed(DONE)
                }
            };
            toast(notice, cx);
        });
    }

    /// What is seen stays: `then` only says what was done, with the file it is written in. `last` is
    /// what is being taken back.
    fn write_pixels(
        &mut self,
        write: impl FnOnce(&Folder) -> Result<(Said, Written), project::ProjectError> + Send + 'static,
        last: Option<Box<PixelsKept>>,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Said, Written, String, &mut Context<Self>) + 'static,
    ) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        if self.kept.is_saving || !self.varying.begin() {
            return not_kept("Something else is being written.", cx);
        }
        let round = self.varying.round();
        cx.spawn(async move |library, cx| {
            let done = cx.background_spawn(async move {
                let done = write(&folder).map_err(|error| of_file(&folder, &error));
                done.map(|(said, done)| (said, done, file_of(&folder)))
            });
            let done = done.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() != round {
                    return;
                }
                library.varying.end();
                // A reading that began before does not know of it.
                library.pixels.turn += 1;
                match done {
                    Ok((said, done, file)) => {
                        let filter = said.after.unwrap_or_default();
                        library
                            .view
                            .update(cx, |view, cx| view.pixels_were_kept(filter, cx));
                        library.pictures_follow(filter, cx);
                        then(library, said, done, file, cx);
                    }
                    Err(why) => {
                        let what = format!("{FILE} is not changed: {why}");
                        message_line("warning", None, None, &what);
                        if let Some(last) = last {
                            // It may be possible later.
                            library.varying.steps.push(Done::Pixels(last));
                        }
                        not_kept(&shown(&why), cx);
                    }
                }
                library.say_last(cx);
            });
        })
        .detach();
    }
}

/// What is tried stays as it is.
fn not_kept(why: &str, cx: &mut App) {
    let failure = Toast::failure("How textures look was not changed for the project");
    toast(failure.detail(why.to_owned()).keyed(REFUSED), cx);
}
