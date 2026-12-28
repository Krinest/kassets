//! What the library does of the scripts among its models: it asks before they run, says that one
//! runs, and keeps the last model of one that gives none any more.

use std::path::Path;

use gpui_design_system::{Toast, keys_held};
use gpui_kit::{AppContext, Context, SharedString, Window};
use kassets_core::scripts::is_script;
use kassets_render::{Loaded, Unread, Untrusted};

use super::{Library, text};
use crate::window::said::{Model, Wrong};
use crate::window::view::{Answer, StopRun};

impl Library {
    /// From the parts of the model to its script, or back.
    pub(super) fn turn_side(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !keys_held(cx) {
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
        self.renew_pictures();
        self.varying.shots.draw_again(|_| true);
        // Something else may be looked at since.
        if self.wanted().is_some_and(|row| is_script(&row.place.path)) {
            self.ask(cx);
        }
    }
}
