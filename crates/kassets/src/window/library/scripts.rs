//! What the library does of the scripts among its models: it asks before they run, says that one
//! runs, and keeps the last model of one that gives none any more.

use std::path::{Path, PathBuf};

use gpui_design_system::{Toast, keys_held};
use gpui_kit::{App, AppContext, Context, SharedString, Window};
use kassets_core::changes::Given;
use kassets_core::scripts::is_script;
use kassets_render::{Loaded, Unread, Untrusted};

use super::{Library, text};
use crate::window::said::{Model, Wrong};
use crate::window::trials::Way;
use crate::window::variants::Of;
use crate::window::view::{Answer, OpenPlaced, StopRun};

/// A script that is opened as an occurrence was placed: its values wait for its model, with what it
/// wears.
pub(super) struct Placing {
    script: PathBuf,
    of: Of,
    values: Vec<(String, Option<Given>)>,
    /// What the occurrence is called.
    name: SharedString,
}

impl Library {
    /// From the parts of the model to its script, or back.
    pub(super) fn turn_side(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !keys_held(cx) && !self.is_for_engine() {
            self.view.update(cx, |view, cx| view.turn_over(window, cx));
        }
    }

    /// Opens the model that a script gives in its own tab, or shows the one it has already. One that is not
    /// in the list is only said not to be.
    pub(super) fn open_source(
        &mut self,
        script: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let row = self.rows.find(script);
        let is_gone = row.is_some_and(|row| self.is_absent(row));
        let Some(row) = row.filter(|_| !is_gone).cloned() else {
            let name = text(Path::new(script.file_name().unwrap_or_default()));
            let why = match is_gone {
                true => "Its file is not there any more.",
                false => "It is not in the list of this folder.",
            };
            let notice = Toast::notice(format!("{name} is not opened")).detail(why);
            return self.toasts.update(cx, |toasts, cx| toasts.push(notice, cx));
        };
        if let Some(id) = self.tabs.of(script) {
            return self.go(id, window, cx);
        }
        self.tabs.open(row);
        self.turn_to_shown(window, cx);
    }

    /// Opens the model that a script gives as an occurrence was placed: it wears the variant that the
    /// occurrence was given, and its values are tried, as a hand would, once the model is there.
    pub(super) fn open_placed(
        &mut self,
        asked: &OpenPlaced,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.placing = None;
        self.open_source(&asked.script, window, cx);
        // It is not opened: it was said why.
        let is_opened = self.tabs.of(&asked.script).is_some();
        let Some(file) = self.file_of(&asked.script).filter(|_| is_opened) else {
            return;
        };
        let of = Of {
            file,
            variant: asked.variant.clone(),
        };
        // As the library wears a variant that is not read yet.
        let is_read = self.view.read(cx).trials.variants.get(&of).is_some();
        match of.variant.is_some() && !is_read {
            true => self.varying.to_wear = Some(of.clone()),
            false => self.view.update(cx, |view, cx| {
                view.trials.wear(&of);
                cx.notify();
            }),
        }
        self.placing = Some(Placing {
            script: asked.script.clone(),
            of,
            values: asked.values.clone(),
            name: asked.name.clone(),
        });
        self.place(cx);
    }

    /// The model that waits for the values of an occurrence is there: they are tried on it, in one step.
    /// What was tried on it before is the step back. Another tab gives them up.
    pub(super) fn place(&mut self, cx: &mut Context<Self>) {
        let Some(placing) = &self.placing else {
            return;
        };
        if self.tabs.of(&placing.script) != Some(self.tabs.shown()) {
            self.placing = None;
            return;
        }
        let file = &placing.of.file;
        let view = self.view.read(cx);
        let is_there = view.shown().is_some_and(|it| it.file == *file) && view.told().is_none();
        let is_worn = self
            .varying
            .to_wear
            .as_ref()
            .is_none_or(|it| it.file != *file);
        if !is_there || !is_worn || self.is_awaiting() {
            return;
        }
        let Some(placing) = self.placing.take() else {
            return;
        };
        let trials = &view.trials;
        let had = trials.worn().is_some_and(|worn| trials.is_unkept(&worn));
        self.view
            .update(cx, |view, cx| view.try_placed(placing.values, cx));
        let script = text(Path::new(placing.script.file_name().unwrap_or_default()));
        let title = format!("{script} with the values of {}", placing.name);
        let said = match had {
            true => {
                let library = cx.weak_entity();
                let undo = move |_: &mut Window, cx: &mut App| {
                    // The window may be closed.
                    let _ = library.update(cx, |library, cx| library.travel(Way::Undo, cx));
                };
                let said = Toast::success(title).detail("What was tried there is one step back.");
                said.action("Undo", undo)
            }
            false => Toast::success(title).detail("They are tried: nothing is written."),
        };
        self.toasts.update(cx, |toasts, cx| toasts.push(said, cx));
    }

    /// Says to the view which script the model comes from, and what its run says of the text.
    pub(super) fn tell_script(
        &self,
        path: &Path,
        answer: &Result<Loaded, Unread>,
        cx: &mut Context<Self>,
    ) {
        let said = is_script(path).then(|| Answer {
            path: path.to_owned(),
            used: answer.as_ref().ok().map(Loaded::scripts),
            places: answer.as_ref().ok().map(Loaded::places),
            wrong: match answer {
                Err(Unread::Script(error)) => Some(Wrong::of(path, error)),
                _ => None,
            },
            is_locked: matches!(answer, Err(Unread::Untrusted(_))),
        });
        self.view
            .update(cx, |view, cx| view.script_answers(said, cx));
    }

    /// The model that is looked at was asked for: whether it is a script is said to the view, which
    /// says that it runs when it takes some time.
    pub(super) fn tell_run(&self, path: &Path, cx: &mut Context<Self>) {
        let file = path.file_name().filter(|_| is_script(path));
        let file = file.map(|name| text(Path::new(name)));
        self.view.update(cx, |view, cx| match file {
            Some(file) => view.run_begins(file, cx),
            None => view.run_ends(cx),
        });
    }

    /// Shows the last model that the script of a file gave, and says why it is not a new one. Whether
    /// there is one.
    pub(super) fn say_stale(
        &self,
        path: &Path,
        (name, file): (&SharedString, &SharedString),
        error: &Unread,
        cx: &mut Context<Self>,
    ) -> bool {
        let Unread::Script(error) = error else {
            return false;
        };
        let shown = self.view.read(cx).shown();
        let shown = shown.filter(|model| model.file == *file).cloned();
        let kept = || {
            let loaded = self.loader.last(self.folder()?, path)?;
            Some(Model::of(name.clone(), file.clone(), loaded))
        };
        let Some(last) = shown.or_else(kept) else {
            return false;
        };
        let wrong = Wrong::of(path, error);
        self.view.update(cx, |view, cx| {
            view.show(last, cx);
            view.say_wrong(Some((file.clone(), wrong)), cx);
        });
        true
    }

    /// The yes of the user, for all the scripts of the project.
    pub(super) fn trust(&mut self, project: &Untrusted, cx: &mut Context<Self>) {
        self.take_keys_back(cx);
        let (scripts, project) = (self.loader.scripts().clone(), project.clone());
        let said = cx.background_spawn(async move { scripts.trust(&project) });
        cx.spawn(async move |library, cx| {
            let said = said.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| library.trusted(said, cx));
        })
        .detach();
    }

    pub(super) fn stop_run(&mut self, asked: &StopRun, cx: &mut Context<Self>) {
        self.loader.stop();
        self.view.update(cx, |view, cx| view.stop_playing(cx));
        if asked.gives_keys {
            self.take_keys_back(cx);
        }
    }

    /// The button that was clicked goes away: the keys would go with it.
    fn take_keys_back(&mut self, cx: &mut Context<Self>) {
        self.takes_focus = true;
        cx.notify();
    }

    fn trusted(&mut self, said: Result<(), String>, cx: &mut Context<Self>) {
        self.trust_answered(said.is_ok(), cx);
        if let Err(why) = said {
            let toast = Toast::failure("The scripts of this project do not run").detail(why);
            return self.toasts.update(cx, |toasts, cx| toasts.push(toast, cx));
        }
        // What is late may be made now.
        self.count_all_exports(cx);
        self.plan_again(cx);
        self.renew_pictures();
        self.varying.shots.draw_again(|_| true);
        // Something else may be looked at since.
        if self.wanted().is_some_and(|row| is_script(&row.place.path)) {
            self.ask(cx);
        }
    }
}
