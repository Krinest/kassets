//! `Write them in the script`: what is tried on the settings of a model goes in the text of its
//! script, which is then to be saved. The place of each value is looked for away from the window,
//! where the script is run to know that it is the right one.

use std::path::Path;
use std::sync::Arc;

use gpui_design_system::{Toast, toast};
use gpui_kit::{App, AppContext, Context, SharedString, Window};
use kassets_core::scripts::texts;
use kassets_core::solids::grouped;
use kassets_core::typed::shown as as_shown;
use kassets_core::{Folder, project};
use kassets_render::{Scripts, With};

use super::Library;
use super::unsaved::name_of;
use crate::window::said::sentence;
use crate::window::settings::title;
use crate::window::view::Inscription;

/// The toast of what was written.
const WRITTEN: &str = "settings-written";

const NOT_WRITTEN: &str = "The settings are not written";

/// The names that are said of what is left.
const MOST_NAMES: usize = 3;

/// What there is to write, and the settings that are left. For the background.
fn inscription(
    (folder, file, path): (&Folder, SharedString, &Path),
    scripts: &Scripts,
    with: &With,
) -> Result<(Inscription, Vec<String>), String> {
    // The project may be above the folder that is opened, as for a run.
    let project = Folder::open(project::root_of(folder)).map_err(|why| why.to_string())?;
    let read = texts(&project, path, &[], false).into_iter().next();
    let read = read.ok_or("the script is not found")?;
    let disk = read.text?;
    let typed = with.typed.get(&read.path);
    let before: Arc<str> = as_shown(typed.unwrap_or(&disk)).into();
    let done = scripts.inscribe(folder, (path, &before), with);
    let done = done.map_err(|why| why.to_string())?;
    let settings = done.written.into_iter().filter_map(|name| {
        let value = with.kept.get(&name)?.clone();
        Some((name, value))
    });
    let inscription = Inscription {
        file,
        script: read.path,
        disk,
        before,
        after: done.text,
        settings: settings.collect(),
    };
    Ok((inscription, done.left))
}

/// Which settings are still tried, and why. None when all of them are written.
fn said_of(left: &[String]) -> Option<String> {
    let shown = left
        .iter()
        .take(MOST_NAMES)
        .map(|name| title(name).to_string());
    let mut names = Vec::from_iter(shown).join(", ");
    match left.len() {
        0 => return None,
        1 => {
            return Some(format!(
                "{names} is not a plain value there, and stays tried."
            ));
        }
        many if many > MOST_NAMES => {
            names.push_str(&format!(" and {} more", many - MOST_NAMES));
        }
        _ => {}
    }
    Some(format!(
        "{names} are not plain values there, and stay tried."
    ))
}

impl Library {
    pub(super) fn write_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(folder), Some(row)) = (self.folder().cloned(), self.wanted()) else {
            return;
        };
        let path = row.place.path.clone();
        let Some(file) = self.file_of(&path).filter(|_| !self.making.is_inscribing) else {
            return;
        };
        let with = self.view.update(cx, |view, cx| {
            view.take_all_typed(cx);
            view.to_inscribe(&file)
        });
        let Some(with) = with else { return };
        self.making.is_inscribing = true;
        let (scripts, round) = (self.loader.scripts().clone(), self.kept.round());
        cx.spawn_in(window, async move |library, cx| {
            let (asked, of) = (with.clone(), file.clone());
            let done = cx.background_spawn(async move {
                let done = inscription((&folder, of, &path), &scripts, &asked);
                (name_of(&path), done)
            });
            let (name, done) = done.await;
            // The window may be closed.
            let _ = library.update_in(cx, |library, window, cx| {
                if library.kept.round() != round {
                    return;
                }
                library.making.is_inscribing = false;
                let now = library.view.update(cx, |view, cx| {
                    view.take_all_typed(cx);
                    view.to_inscribe(&file)
                });
                match done {
                    Err(why) => {
                        toast(Toast::failure(NOT_WRITTEN).detail(sentence(&why)), cx);
                    }
                    Ok(_) if now.as_ref() != Some(&with) => {
                        let why = "Something else was tried, typed or shown meanwhile.";
                        toast(Toast::notice(NOT_WRITTEN).detail(why), cx);
                    }
                    Ok((done, left)) => library.inscribed(&name, &done, &left, window, cx),
                }
            });
        })
        .detach();
    }

    fn inscribed(
        &mut self,
        name: &SharedString,
        done: &Inscription,
        left: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let left = said_of(left);
        let title = match done.settings.len() {
            0 => {
                let said = Toast::notice(format!("No setting is written in {name}"));
                return toast(said.detail(left.unwrap_or_default()), cx);
            }
            1 => format!("1 setting written in {name}"),
            many => format!("{} settings written in {name}", grouped(many as u64)),
        };
        self.view
            .update(cx, |view, cx| view.inscribe(done, window, cx));
        let detail: Vec<String> = [Some("Not saved yet.".to_owned()), left]
            .into_iter()
            .flatten()
            .collect();
        let (library, done, name) = (cx.weak_entity(), done.clone(), name.clone());
        let said = Toast::success(title).detail(detail.join(" "));
        let said = said.action("Undo", move |window, cx: &mut App| {
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                let is_done = library
                    .view
                    .update(cx, |view, cx| view.uninscribe(&done, window, cx));
                if !is_done {
                    let said = Toast::notice(format!("{name} is left as it is"));
                    toast(said.detail("Something else was done since."), cx);
                }
            });
        });
        toast(said.keyed(WRITTEN), cx);
    }
}
