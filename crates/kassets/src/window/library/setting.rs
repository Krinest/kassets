//! The model of a script with what is seen of its settings. The view says what that is after each
//! gesture, and the script runs again when it is not what the model was asked with: a value under a
//! hand, a variant that is pointed at, a step back, the model as it was opened.

use std::collections::{BTreeSet, HashMap};
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui_kit::{App, AppContext, AsyncApp, Context, RenderImage, SharedString, Task};
use kassets_core::changes::{Changes, Known, Looks, Target, lost_but};
use kassets_core::scripts::is_script;
use kassets_core::solids::Detail;
use kassets_core::typed::Typed;
use kassets_core::{Folder, Limits};
use kassets_render::{Filter, Noting, Portrait, Renderer, Scripts, Shadows, Unread, With};
use kassets_script::Sleeping;

use super::Library;
use super::again::Asked;
use crate::window::card::Ready;
use crate::window::pictures;
use crate::window::view::BreakUp;

/// What runs for nobody who looks waits so long before it tries again, and so many times.
const PAUSE: Duration = Duration::from_millis(300);
/// How long a model that is chosen in the list rests before its movements are noted: one that is
/// only gone through is not.
const NOTED_AFTER: Duration = Duration::from_secs(1);
const TRIES: usize = 40;

#[derive(Default)]
pub struct Making {
    /// The script that was asked for last, and with what.
    asked: Option<(PathBuf, With)>,
    /// It is not run before its trial is there: it would run twice.
    is_due: bool,
    /// Why it gives nothing with what was tried on it, while it runs as it is written.
    refused: Option<Unread>,
    /// What is tried is being written in the text of the script.
    pub(super) is_inscribing: bool,
    /// The small pictures wait for the hand.
    is_held: bool,
    /// Goes up when a script is saved, or typed in: what was made before is of another text.
    texts: u64,
    sleeping: HashMap<SharedString, Sleeping>,
    /// The parts that are being looked for, one model at a time.
    looking: Option<Task<()>>,
    /// What they were last looked for in.
    looked: Option<Looked>,
    /// The model whose movements are about to be noted, by its number.
    noting: Option<(u64, Task<()>)>,
    /// How many times the script ran again for what is seen of its settings.
    #[cfg(test)]
    pub runs: usize,
}

/// A model, by its number, and what was said of its parts.
#[derive(Clone, PartialEq)]
struct Looked {
    file: SharedString,
    model: u64,
    texts: u64,
    waiting: Vec<Target>,
    /// All that is changed in its variants and its trials, when some wait.
    said: BTreeSet<Target>,
}

impl Making {
    /// Another folder is opened.
    pub fn leave(&mut self) {
        *self = Self {
            texts: self.texts + 1,
            ..Self::default()
        };
    }

    /// What tells a model of a script from the one before it: neither its settings nor how often it
    /// was read.
    pub fn texts(&self) -> u64 {
        self.texts
    }

    /// A picture that they use changed.
    pub fn repainted(&mut self) {
        self.texts += 1;
    }

    /// Nothing is looked for any more.
    #[cfg(test)]
    pub fn is_at_rest(&self) -> bool {
        self.looking.is_none()
    }

    pub fn is_due(&self) -> bool {
        self.is_due
    }

    /// A script was saved, or typed in, maybe one that others use.
    pub fn saved(&mut self) {
        self.texts += 1;
        self.sleeping.clear();
        self.looking = None;
        self.looked = None;
    }

    /// The model is read again whatever was wrong.
    pub fn ask(&mut self, path: &Path, with: &With) {
        self.asked = Some((path.to_owned(), with.clone()));
        self.is_due = false;
        self.refused = None;
    }

    /// Another model is asked for, which has to wait for its trial.
    pub fn wait(&mut self) {
        self.asked = None;
        self.is_due = true;
        self.refused = None;
    }

    pub fn take_refused(&mut self) -> Option<Unread> {
        self.refused.take()
    }
}

impl Library {
    /// What the model of the tab that is shown has to be made with.
    pub(super) fn with(&self, path: &Path, cx: &App) -> With {
        let Some(file) = self.file_of(path).filter(|_| is_script(path)) else {
            return With::default();
        };
        let view = self.view.read(cx);
        if view.shown().is_some_and(|shown| shown.file == file) {
            return view.with();
        }
        let worn = view.trials.variants.worn(&file);
        let changes = view.trials.of(&worn);
        With {
            kept: changes
                .map(|changes| changes.choices().clone())
                .unwrap_or_default(),
            placed: changes
                .map(|changes| changes.placed().clone())
                .unwrap_or_default(),
            detail: Detail::Fine,
            typed: view.typed(),
        }
    }

    /// Asks the loader for the model that is wanted, or waits for what was tried on it.
    pub(super) fn ask_loader(&mut self, cx: &App) {
        let (Some(folder), Some(row)) = (self.folder(), self.wanted()) else {
            return;
        };
        let path = row.place.path.clone();
        if is_script(&path) && self.awaits_trial() {
            self.loader.leave();
            return self.making.wait();
        }
        let with = self.with(&path, cx);
        self.loader.ask(folder, &path, &with);
        self.making.ask(&path, &with);
    }

    /// The trial is there, or is too late.
    pub(super) fn ask_if_due(&mut self, cx: &App) {
        if self.making.is_due() && !self.awaits_trial() {
            self.ask_loader(cx);
        }
    }

    /// The view was changed: the script that is looked at runs with what is seen of it now. What
    /// waited for the hand goes on only after: the model that is there may be of a value that was
    /// only played.
    pub(super) fn follow_settings(&mut self, cx: &mut Context<Self>) {
        // Before another value is asked for: the movement that goes on along it is the one that is wanted.
        self.want_motions(cx);
        self.run_with_settings(cx);
        if !self.is_awaiting() {
            self.view.update(cx, |view, _| view.returned());
        }
        self.rest(cx);
    }

    fn run_with_settings(&mut self, cx: &mut Context<Self>) {
        let (Some(folder), Some(row)) = (self.folder(), self.wanted()) else {
            return;
        };
        let path = row.place.path.clone();
        let Some((asked, before)) = &self.making.asked else {
            return;
        };
        // Another tab may have been shown just now, and not be asked for yet.
        if *asked != path || !is_script(&path) {
            return;
        }
        let with = self.with(&path, cx);
        if *before == with {
            return;
        }
        match before.typed == with.typed {
            true => self.loader.follow(folder, &path, &with),
            // What was typed before may never end, and nobody waits for it: it is stopped.
            false => self.loader.ask(folder, &path, &with),
        }
        self.view.update(cx, |view, _| view.timing.asks(&with));
        self.making.ask(&path, &with);
        #[cfg(test)]
        {
            self.making.runs += 1;
        }
        if let Some(pictures) = &mut self.pictures {
            pictures.wait();
        }
        // One that runs already goes on, and so does what is said of it.
        if !self.is_awaiting() {
            self.again.asked = Some(Asked::Changed);
            self.tell_run(&path, cx);
        }
    }

    /// The small pictures go on once nothing is made for who looks, and no hand is on a setting.
    pub(super) fn pictures_go_on(&mut self, cx: &mut Context<Self>) {
        self.making.is_held = self.view.read(cx).is_setting_moved();
        if !self.making.is_held
            && let Some(pictures) = &mut self.pictures
        {
            pictures.go_on();
            self.shots_go_on(cx);
        }
    }

    /// What waited for the hand.
    fn rest(&mut self, cx: &mut Context<Self>) {
        if self.is_awaiting() {
            return;
        }
        if self.view.read(cx).is_setting_moved() {
            return self.note_held(cx);
        }
        self.note_soon(cx);
        if mem::take(&mut self.making.is_held) {
            self.pictures_go_on(cx);
        }
        self.look_for_parts(cx);
    }

    /// Says to the loader which movements are waited for the most. It costs nothing to say it again.
    pub(super) fn want_motions(&self, cx: &App) {
        self.loader.want(self.view.read(cx).wanted_motions());
    }

    /// The movement of the setting that a hand holds, or that is played, is noted without waiting for
    /// the hand to rest: once it is, the model follows without its script. The others wait.
    fn note_held(&self, cx: &App) {
        let view = self.view.read(cx);
        let wanted = view.wanted_motions();
        let is_waiting = |name: &String| view.noting(name) == Some(Noting::Waits);
        // The model of another value may be on its way to the picture: its own rest is the one to go from.
        if !wanted.is_held || !wanted.first.iter().any(is_waiting) || view.is_another_coming() {
            return;
        }
        if let Some(read) = view.shown().and_then(|shown| shown.read.as_ref()) {
            self.loader.note(read);
        }
    }

    /// The movements of the model that is shown are noted once it rests: at once in a tab, after a
    /// second in the list, so that one that is only gone through is not. Never for another model.
    fn note_soon(&mut self, cx: &mut Context<Self>) {
        let view = self.view.read(cx);
        let Some(shown) = view.shown() else { return };
        let id = shown.id();
        let motions = shown.read.iter().flat_map(|read| &read.script.motions);
        let waits = motions.filter(|motion| view.noting(&motion.name) == Some(Noting::Waits));
        let is_on_its_way = (self.making.noting.as_ref()).is_some_and(|(of, _)| *of == id);
        if waits.count() == 0 || is_on_its_way {
            return;
        }
        let after = match self.tabs.is_library() {
            true => NOTED_AFTER,
            false => Duration::ZERO,
        };
        let task = cx.spawn(async move |library, cx| {
            cx.background_executor().timer(after).await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                library.making.noting = None;
                // Another one may be shown since.
                let view = library.view.read(cx);
                let shown = view.shown().filter(|shown| shown.id() == id);
                if let Some(read) = shown.and_then(|shown| shown.read.clone()) {
                    library.loader.note(&read);
                }
            });
        });
        self.making.noting = Some((id, task));
    }

    /// A movement is asked to be played: those of the model that is shown are noted at once.
    pub(super) fn note_motions(&mut self, cx: &mut Context<Self>) {
        let shown = self
            .view
            .read(cx)
            .shown()
            .and_then(|shown| shown.read.clone());
        if let Some(read) = shown {
            self.want_motions(cx);
            self.making.noting = None;
            self.loader.note(&read);
        }
    }

    /// A hand placed a piece beside models that move: their scripts run alone for it, by the turns of those
    /// of the window.
    pub(super) fn find_moves(&mut self, cx: &mut Context<Self>) {
        let scripts = self.loader.scripts().clone();
        self.view
            .update(cx, |view, cx| view.find_moves(scripts, cx));
    }

    /// The pieces of the model that is shown are asked for.
    pub(super) fn break_up(&mut self, asked: &BreakUp, cx: &mut Context<Self>) {
        let before = self.view.read(cx).shards();
        let shards = self
            .loader
            .shatter(&asked.read, &asked.changes, before.as_ref());
        self.view
            .update(cx, |view, cx| view.breaks_into(shards, cx));
    }

    /// The script gives nothing with a value that is played: it stops, and the model is made again
    /// where it was, with why over it. Whether that is asked.
    pub(super) fn refuse_played(&mut self, error: &Unread, cx: &mut Context<Self>) -> bool {
        if self.view.read(cx).played().is_none() {
            return false;
        }
        self.view.update(cx, |view, cx| view.stop_playing(cx));
        // What cannot be read any more is said as it is.
        if !matches!(error, Unread::Script(_)) {
            return false;
        }
        let (Some(folder), Some(row)) = (self.folder(), self.wanted()) else {
            return false;
        };
        let (folder, path) = (folder.clone(), row.place.path.clone());
        let with = self.with(&path, cx);
        self.loader.ask(&folder, &path, &with);
        self.making.ask(&path, &with);
        self.making.refused = Some(error.clone());
        self.again.asked = Some(Asked::Chosen);
        self.tell_run(&path, cx);
        true
    }

    /// The script gives nothing with what was tried on it, and no model of it is known: it is run as
    /// it is written, for there to be something to go back from. Whether it is.
    pub(super) fn ask_as_written(&mut self, error: &Unread, cx: &mut Context<Self>) -> bool {
        let asked = self.making.asked.as_ref();
        let is_tried =
            asked.is_some_and(|(_, with)| !(with.kept.is_empty() && with.placed.is_empty()));
        if !is_tried || self.making.refused.is_some() || !matches!(error, Unread::Script(_)) {
            return false;
        }
        let (Some(folder), Some(row)) = (self.folder(), self.wanted()) else {
            return false;
        };
        let path = row.place.path.clone();
        let with = With {
            typed: self.view.read(cx).typed(),
            ..With::default()
        };
        self.loader.ask(folder, &path, &with);
        self.making.refused = Some(error.clone());
        self.again.asked = Some(Asked::Chosen);
        self.tell_run(&path, cx);
        true
    }

    /// Finds which of the changed parts that are not in the picture are gone, and those that may be them.
    /// The settings of a script may only have taken them away: nothing is said of these.
    fn look_for_parts(&mut self, cx: &mut Context<Self>) {
        if self.making.looking.is_some() {
            return;
        }
        let view = self.view.read(cx);
        // The one that is still in the picture may be of the text of before: its parts are not known to
        // be in the new one.
        if view.is_another_coming() {
            return;
        }
        let Some(shown) = view.shown() else { return };
        let is_made = is_script(Path::new(&*shown.file));
        let waiting = view.trials.waiting();
        // What is changed is not proposed: another change may leave another one.
        let said = view.trials.every(&shown.file).chain(view.trials.seen());
        let said = said.flat_map(Changes::iter).map(|(place, _)| place.clone());
        let said = match waiting.is_empty() {
            true => BTreeSet::new(),
            false => said.collect(),
        };
        let looked = Looked {
            file: shown.file.clone(),
            model: shown.id(),
            texts: self.making.texts,
            waiting,
            said,
        };
        if self.making.looked.as_ref() == Some(&looked) {
            return;
        }
        if !is_made && looked.waiting.is_empty() {
            // What a script gives is remembered. A file has nothing more to say.
            self.making.looked = Some(looked);
            return;
        }
        let model = self.kept.known().find(|(file, _)| **file == looked.file);
        let (Some(model), Some(folder)) = (model.map(|it| it.1.to_owned()), self.folder()) else {
            return;
        };
        let folder = folder.clone();
        let (places, with) = (shown.opened.places().clone(), shown.settings.with.clone());
        // What is seen comes first: the rest is where the script may be run to find a part.
        let trials = &view.trials;
        let mut all: Vec<Changes> = trials.seen().cloned().into_iter().collect();
        all.extend(trials.every(&looked.file).cloned());
        let (scripts, typed) = (self.loader.scripts().clone(), view.typed());
        let sleeping = self.making.sleeping.remove(&looked.file);
        let mut sleeping = sleeping.unwrap_or_default();
        self.making.looked = Some(looked.clone());
        let task = cx.spawn(async move |library, cx| {
            // The light one may lack parts that the script gives.
            if is_made && with.detail == Detail::Fine {
                sleeping.saw(&with.kept, &with.placed, &places);
            }
            let mut lost = None;
            if looked.waiting.is_empty() {
                lost = Some(Vec::new());
            }
            for _ in 0..TRIES {
                if lost.is_some() {
                    break;
                }
                let (scripts, folder, model) = (scripts.clone(), folder.clone(), model.clone());
                let (places, all, typed) = (places.clone(), all.clone(), typed.clone());
                let look = cx.background_spawn(async move {
                    let script = (&*model, &typed);
                    let known = match is_made {
                        true => scripts.known_for(&folder, script, &mut sleeping, &places, &all),
                        false => Some(Known::default()),
                    };
                    let lost = known.map(|known| {
                        // All of them say which parts are free, and only what is seen is said.
                        let all: Vec<&Changes> = all.iter().collect();
                        let mut lost = lost_but(&places, &known, &all);
                        lost.retain(|lost| lost.set.contains_key(&0));
                        lost
                    });
                    (sleeping, lost)
                });
                (sleeping, lost) = look.await;
                if lost.is_none() {
                    cx.background_executor().timer(PAUSE).await;
                }
            }
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                library.making.looking = None;
                (library.making.sleeping).insert(looked.file.clone(), sleeping);
                library.view.update(cx, |view, cx| {
                    view.say_lost(looked.file, &lost.unwrap_or_default(), cx);
                });
                // Something else may be shown since.
                library.rest(cx);
            });
        });
        self.making.looking = Some(task);
    }
}

/// A picture, or why there is none.
type Drawn = Result<Option<Arc<RenderImage>>, String>;

/// What draws a model away from the window, from its file.
#[derive(Clone)]
pub struct Artist {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub folder: Folder,
    pub scripts: Scripts,
    /// The texts that are not saved: a picture is of the model that is seen.
    pub typed: Typed,
    pub textures: Filter,
    pub shadows: Shadows,
    /// What draws its portraits, one after the other.
    pub renderer: Arc<Mutex<Option<Renderer>>>,
}

impl Artist {
    /// The model that is shown, that much smaller. None when there is nothing to see of it.
    pub async fn draw(
        &self,
        ready: Ready,
        looks: Arc<Looks>,
        smaller: u32,
        cx: &AsyncApp,
    ) -> Drawn {
        let artist = self.clone();
        let drawn = cx.background_spawn(async move {
            let drawn = artist.portrait().draw((*ready).as_ref(), &looks);
            drawn.map(|picture| pictures::reduced(&picture, smaller).map(Arc::new))
        });
        drawn.await
    }

    /// The same from its file, for one that is not shown, or not with these settings. A script lets
    /// the one that is looked at go first.
    pub async fn read(
        &self,
        model: &Path,
        changes: &Changes,
        smaller: u32,
        cx: &AsyncApp,
    ) -> Drawn {
        for _ in 0..TRIES {
            let (artist, model, changes) = (self.clone(), model.to_owned(), changes.clone());
            let drawn = cx.background_spawn(async move {
                let script = (&*model, &artist.typed);
                let drawn = artist.portrait().read(script, &changes, &artist.scripts)?;
                let small = |picture| pictures::reduced(&picture, smaller).map(Arc::new);
                Some(drawn.map(small))
            });
            match drawn.await {
                Some(drawn) => return drawn,
                None => cx.background_executor().timer(PAUSE).await,
            }
        }
        Err("other scripts have to run first".to_owned())
    }

    fn portrait(&self) -> Portrait<'_> {
        Portrait {
            device: &self.device,
            queue: &self.queue,
            folder: &self.folder,
            limits: Limits::default(),
            filter: self.textures,
            shadows: self.shadows,
            renderer: &self.renderer,
        }
    }
}
