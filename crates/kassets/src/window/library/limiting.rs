//! The limits of the project: read when a folder is opened and again when `kassets.toml` changes, and
//! written when the view asks for it and only then. The rules are those of the core. How many models
//! would go over what is tried is counted here, on what was read since the folder was opened: no model
//! is read for it.

use std::cmp::Reverse;
use std::collections::VecDeque;
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_design_system::{Toast, toast};
use gpui_kit::{App, AppContext, Context, SharedString, Task, Window};
use kassets_core::facts::{Facts, MaterialFacts, PartFacts, SourceFacts, TextureFacts};
use kassets_core::limits::{Measures, ProjectLimits};
use kassets_core::project::{self, FILE, ProjectError};
use kassets_core::solids::grouped;
use kassets_core::{Finding, Folder};
use kassets_render::Loaded;

use super::Library;
use super::column::Entry;
use super::filing::{DONE, file_of};
use super::variants::Done;
use crate::output::{message_line, shown};
use crate::window::said::sentence;
use crate::window::tabs::LIBRARY;
use crate::window::view::{Goes, NoLimits, OnLimits, Set, Would};

/// The toast of what could not be written.
const REFUSED: &str = "limits-not-saved";
const BUSY: &str = "Something else is being written.";

/// What is kept of the models that were read may take so many bytes, together. Those read the longest
/// ago are not known any more.
const MOST_KEPT: usize = 64 << 20;

/// Those that are named, of the models that would go over.
const MOST_NAMED: usize = 40;

/// What the window knows of the limits, and of the models to judge by them.
#[derive(Default)]
pub struct Limiting {
    /// Goes up with what is written here: a reading that began before does not know of it.
    writes: u64,
    is_reading: bool,
    /// They have to be read once more.
    is_due: bool,
    /// The last one that was read is at the end.
    models: VecDeque<Known>,
    /// The bytes that they take.
    weight: usize,
    /// The one for what is typed now: another one takes its place.
    _counting: Option<Task<()>>,
}

/// What is kept of a model: facts and numbers.
#[derive(Clone)]
struct Known {
    path: PathBuf,
    name: SharedString,
    facts: Arc<Facts>,
    measures: Arc<Measures>,
    weight: usize,
    /// It was read again since, and that is not judged yet.
    is_of_before: bool,
}

/// About how many bytes they take. The names may be long.
fn weight(facts: &Facts) -> usize {
    let parts = facts.parts.iter().map(|part| {
        let materials = part.materials.iter();
        let materials = materials.map(|key| size_of::<String>() + key.len());
        let parent = part.parent.as_ref().map_or(0, String::len);
        size_of::<PartFacts>()
            + part.path.len()
            + part.name.len()
            + parent
            + materials.sum::<usize>()
    });
    let sources = facts.sources.iter().flatten().map(|it| {
        let settings = it.settings.iter();
        let settings = settings.map(|it| size_of_val(it) + it.0.len());
        let variant = it.variant.as_ref().map_or(0, String::len);
        let file = it.file.as_ref().map_or(0, String::len);
        let texts = it.key.len() + it.label.len() + it.script.len() + variant + file;
        size_of::<SourceFacts>() + texts + settings.sum::<usize>()
    });
    let materials = facts.materials.iter();
    let materials = materials.map(|it| size_of::<MaterialFacts>() + it.key.len() + it.name.len());
    let textures = facts.textures.iter();
    let textures = textures.map(|it| size_of::<TextureFacts>() + it.name.len());
    let findings = facts.findings.iter();
    let findings = findings.map(|it| size_of::<Finding>() + it.place.len() + it.what.len());
    let all = parts.chain(sources).chain(materials);
    let all = all.chain(textures).chain(findings);
    size_of::<Facts>() + all.sum::<usize>()
}

impl Limiting {
    /// What was measured of a model since it was kept, known by its facts. False when it was not kept.
    fn judged(&mut self, (facts, measures): (Arc<Facts>, Arc<Measures>)) -> bool {
        let known = self.models.iter_mut();
        let known = known.rev().find(|it| Arc::ptr_eq(&it.facts, &facts));
        known.map(|known| known.measures = measures).is_some()
    }

    /// What was read of a model is not judged yet.
    fn outdate(&mut self, path: &Path) {
        if let Some(known) = self.models.iter_mut().find(|it| it.path == path) {
            known.is_of_before = true;
        }
    }

    fn keep(&mut self, known: Known) {
        if let Some(at) = self.models.iter().position(|it| it.path == known.path) {
            let before = self.models.remove(at);
            self.weight -= before.map_or(0, |before| before.weight);
        }
        self.weight += known.weight;
        self.models.push_back(known);
        while self.weight > MOST_KEPT
            && let Some(first) = self.models.pop_front()
        {
            self.weight -= first.weight;
        }
    }
}

/// Limits that were written together, and what was there before.
struct Written {
    now: Set,
    before: Set,
}

/// What was written of the limits, and can be taken back.
pub struct Limited {
    /// One for each page: those of the project, or of a category.
    written: Vec<Written>,
    /// How many times something was tried before: what was done last is taken back first.
    pub after: u64,
}

/// What came of a save.
struct Saved {
    written: Vec<Written>,
    /// As they are in the file then. None when nothing was written.
    limits: Option<ProjectLimits>,
    /// How the file is said.
    file: String,
    /// Why the rest was not.
    refused: Option<ProjectError>,
}

/// What a set would have to say to change nothing.
fn as_it_is(limits: &ProjectLimits, (category, changes): &Set) -> Set {
    let own = changes.keys().map(|kind| {
        let line = limits.get(*kind, category.as_deref());
        (*kind, line.map(|line| line.allowed))
    });
    (category.clone(), own.collect())
}

/// For the background. Each page is written alone, the others stay when one cannot be.
fn write(folder: &Folder, sets: Vec<Set>) -> Saved {
    let mut saved = Saved {
        written: Vec::new(),
        limits: None,
        file: file_of(folder),
        refused: None,
    };
    for now in sets {
        let done = project::limits(folder).and_then(|limits| {
            let (after, _) = project::limit(folder, now.0.as_deref(), &now.1)?;
            Ok((as_it_is(&limits, &now), after))
        });
        match done {
            Ok((before, after)) => {
                saved.limits = Some(after);
                saved.written.push(Written { now, before });
            }
            Err(why) => {
                saved.refused = Some(why);
                break;
            }
        }
    }
    saved
}

/// For the background. None when something else has changed one of them since: nothing is then done.
fn take_back(folder: &Folder, written: &[Written]) -> Result<Option<ProjectLimits>, ProjectError> {
    let mut limits = project::limits(folder)?;
    if written
        .iter()
        .any(|it| as_it_is(&limits, &it.now) != it.now)
    {
        return Ok(None);
    }
    for Written { before, .. } in written {
        limits = project::limit(folder, before.0.as_deref(), &before.1)?.0;
    }
    Ok(Some(limits))
}

fn no_limits(error: ProjectError) -> NoLimits {
    let (title, why) = match error {
        ProjectError::NotUnderstood(what) => (format!("{FILE} is not understood"), what),
        error => (format!("{FILE} cannot be read"), error.to_string()),
    };
    NoLimits {
        title: title.into(),
        why: sentence(&why).into(),
    }
}

/// Those that go over, the ones with the most first. Each model comes with the key of its category.
fn count(limits: &ProjectLimits, known: Vec<(Known, Option<String>)>) -> Would {
    let mut over = Vec::new();
    let of = known.len();
    for (model, category) in known {
        let own = limits.of(category.as_deref());
        let findings = own.judge_measured(&model.path, &model.facts, &model.measures);
        // What was not looked at is neither right nor wrong.
        let findings: Vec<_> = findings
            .into_iter()
            .filter(|it| it.limit.is_some())
            .collect();
        if !findings.is_empty() {
            over.push((findings.len(), model, findings));
        }
    }
    over.sort_by_key(|(limits, ..)| Reverse(*limits));
    let count = over.len();
    let named = over.into_iter().take(MOST_NAMED);
    let named = named.map(|(_, model, findings)| {
        let what = findings.iter().map(|finding| shown(&finding.what));
        Goes {
            path: model.path,
            name: model.name,
            what: what.collect::<Vec<_>>().join(" · ").into(),
        }
    });
    Would {
        of,
        count,
        over: named.collect(),
    }
}

impl Library {
    /// The limits are read, or read again, in the background.
    pub(super) fn limits_again(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        if mem::replace(&mut self.limiting.is_reading, true) {
            self.limiting.is_due = true;
            return;
        }
        let (round, writes) = (self.varying.round(), self.limiting.writes);
        cx.spawn(async move |library, cx| {
            let read = cx.background_spawn(async move { project::limits(&folder) });
            let read = read.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() != round {
                    return;
                }
                library.limiting.is_reading = false;
                let is_due = mem::take(&mut library.limiting.is_due);
                if is_due || library.limiting.writes != writes {
                    return library.limits_again(cx);
                }
                let limits = read.map(Arc::new).map_err(no_limits);
                library
                    .view
                    .update(cx, |view, cx| view.has_limits(limits, false, cx));
            });
        })
        .detach();
    }

    /// The limits are for categories: the view is told which are there, and which one its model is in.
    pub(super) fn categories_for_limits(&mut self, cx: &mut Context<Self>) {
        let kinds = self.filing.shelf.list().iter();
        let names = kinds.map(|kind| kind.name.clone().into()).collect();
        self.view
            .update(cx, |view, cx| view.has_categories(names, cx));
        self.follow_limited(cx);
        self.count_over(cx);
    }

    /// The model that is shown may be another one, in another category. To call each time the view
    /// changes.
    pub(super) fn follow_limited(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.wanted().map(|row| row.place.path.clone()) else {
            return;
        };
        // The one that is shown is still the one before.
        let file = self.view.read(cx).shown().map(|model| model.file.clone());
        if file.is_none() || file != self.file_of(&path) {
            return;
        }
        let category = self.key_of(&path);
        self.view
            .update(cx, |view, cx| view.is_in_category(category, cx));
    }

    /// The key of the category of a model. None as long as it is not known.
    fn key_of(&self, path: &Path) -> Option<String> {
        let shelf = &self.filing.shelf;
        let number = self.rows.find(path)?.number;
        let at = shelf.of().get(number).copied().flatten()?;
        Some(shelf.list().get(at)?.key().to_owned())
    }

    /// A model was read.
    pub(super) fn knows_model(&mut self, path: &Path, name: SharedString, loaded: &Loaded) {
        self.scaling.knows(path, loaded);
        // It is kept once it is judged.
        let Some((facts, measures)) = loaded.judged() else {
            return self.limiting.outdate(path);
        };
        self.limiting.keep(Known {
            path: path.to_owned(),
            name,
            weight: weight(&facts),
            facts,
            measures,
            is_of_before: false,
        });
    }

    pub(super) fn limits_asked(
        &mut self,
        asked: &OnLimits,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match asked {
            OnLimits::Save(sets) => self.save_limits(sets.clone(), cx),
            OnLimits::Count => self.count_over(cx),
            OnLimits::LookAt(path) => self.look_at(path, window, cx),
            OnLimits::Judged => self.judged(cx),
        }
    }

    /// What is known of the model that is shown is what was judged of it once nothing moved.
    fn judged(&mut self, cx: &mut Context<Self>) {
        let view = self.view.read(cx);
        let (Some(shown), is_played) = (view.shown(), view.played().is_some()) else {
            return;
        };
        let judged = (shown.facts.clone(), shown.measures.clone());
        let (name, file) = (shown.name.clone(), shown.file.clone());
        if !self.limiting.judged(judged.clone()) && !is_played {
            let path = self.wanted().map(|row| row.place.path.clone());
            // The one that is shown is still the one of the model that is chosen.
            if let Some(path) = path.filter(|path| self.file_of(path) == Some(file)) {
                let (facts, measures) = judged;
                self.limiting.keep(Known {
                    path,
                    name,
                    weight: weight(&facts),
                    facts,
                    measures,
                    is_of_before: false,
                });
            }
        }
        self.count_over(cx);
    }

    /// Counts the models that go over what the page says now. The count of what it said before is
    /// given up.
    pub(super) fn count_over(&mut self, cx: &mut Context<Self>) {
        self.limiting._counting = None;
        let Some((limits, scope)) = self.view.read(cx).limits_to_count() else {
            return self
                .view
                .update(cx, |view, cx| view.would_go_over(None, cx));
        };
        let wanted = self.wanted().map(|row| row.place.path.as_path());
        let known = self.limiting.models.iter().filter_map(|known| {
            // The one that is looked at is judged in a moment: its count stays until then. Another one was
            // left before it was.
            if known.is_of_before && wanted != Some(&*known.path) {
                return None;
            }
            let row = self.rows.find(&known.path)?;
            let category = self.key_of(&known.path);
            let is_there = !row.is_lost && !row.is_export;
            let is_looked_at = scope.is_none() || scope == category;
            (is_there && is_looked_at).then(|| (known.clone(), category))
        });
        let known: Vec<_> = known.collect();
        let counted = cx.background_spawn(async move { count(&limits, known) });
        self.limiting._counting = Some(cx.spawn(async move |library, cx| {
            let would = counted.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                library
                    .view
                    .update(cx, |view, cx| view.would_go_over(Some(would), cx));
            });
        }));
    }

    /// Shows a model in the library, which is about every model when it would not be in the list.
    fn look_at(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        self.go(LIBRARY, window, cx);
        if !self.rows.choose_path(path) {
            return;
        }
        if self.rows.chosen_index().is_none() {
            self.look_for("", window, cx);
            self.look_in(Entry::All, cx);
        }
        self.is_used = true;
        self.show_chosen(cx);
        self.list.bring_chosen();
        cx.notify();
    }

    /// Opens the page of the limits, of the project or of a category.
    pub(super) fn open_limits(
        &mut self,
        category: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave_engine(cx);
        let category = category.map(SharedString::from);
        self.view.update(cx, |view, cx| {
            view.open_limits(category, None, window, cx);
        });
    }

    /// Writes the limits: the one place where that is done.
    fn save_limits(&mut self, sets: Vec<Set>, cx: &mut Context<Self>) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        if self.kept.is_saving || !self.varying.begin() {
            return self.limits_not_saved(BUSY.to_owned(), cx);
        }
        let round = self.varying.round();
        cx.spawn(async move |library, cx| {
            let saved = cx.background_spawn(async move { write(&folder, sets) });
            let saved = saved.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() != round {
                    return;
                }
                library.varying.end();
                library.limits_saved(saved, cx);
            });
        })
        .detach();
    }

    fn limits_saved(&mut self, saved: Saved, cx: &mut Context<Self>) {
        toast::withdraw(REFUSED, cx);
        if let Some(limits) = saved.limits {
            self.limiting.writes += 1;
            self.view.update(cx, |view, cx| {
                view.has_limits(Ok(Arc::new(limits)), true, cx);
            });
            let count = saved.written.iter().map(|it| it.now.1.len()).sum::<usize>();
            let title = match count {
                1 => "1 limit saved".to_owned(),
                many => format!("{} limits saved", grouped(many as u64)),
            };
            let last = Box::new(Limited {
                written: saved.written,
                after: self.varying.tries,
            });
            self.varying.steps.push(Done::Limited(last));
            self.say_last(cx);
            let library = cx.weak_entity();
            let said = Toast::success(title).detail(shown(&saved.file));
            let said = said.action("Undo", move |_, cx: &mut App| {
                // The window may be closed.
                let _ = library.update(cx, Self::undo);
            });
            toast(said.keyed(DONE), cx);
        }
        if let Some(why) = saved.refused {
            self.limits_not_saved(format!("{}: {why}", saved.file), cx);
            // What it was refused for may not be known here yet.
            self.limits_again(cx);
        }
    }

    /// What is typed stays, not saved.
    fn limits_not_saved(&mut self, why: String, cx: &mut Context<Self>) {
        message_line(
            "warning",
            None,
            None,
            &format!("the limits are not saved: {why}"),
        );
        let failure = Toast::failure("The limits were not saved");
        toast(failure.detail(shown(&why)).keyed(REFUSED), cx);
    }

    pub(super) fn take_limits_back(&mut self, last: Box<Limited>, cx: &mut Context<Self>) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        if !self.varying.begin() {
            return self.varying.steps.push(Done::Limited(last));
        }
        toast::withdraw(DONE, cx);
        let round = self.varying.round();
        cx.spawn(async move |library, cx| {
            let done = cx.background_spawn(async move {
                let done = take_back(&folder, &last.written);
                (last, done)
            });
            let (last, done) = done.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() != round {
                    return;
                }
                library.varying.end();
                library.limiting.writes += 1;
                let nothing = Toast::notice("Nothing was undone");
                match done {
                    Ok(Some(limits)) => {
                        library.view.update(cx, |view, cx| {
                            view.has_limits(Ok(Arc::new(limits)), true, cx);
                        });
                        let said = Toast::notice("The limits are as they were");
                        toast(said.keyed(DONE), cx);
                    }
                    Ok(None) => {
                        toast(nothing.detail("Something else has changed them since."), cx);
                    }
                    Err(why) => {
                        toast(nothing.detail(sentence(&why.to_string())), cx);
                        // It may be possible later.
                        library.varying.steps.push(Done::Limited(last));
                    }
                }
                library.limits_again(cx);
                library.say_last(cx);
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(path: &str, weight: usize) -> Known {
        Known {
            path: path.into(),
            name: SharedString::default(),
            facts: Arc::default(),
            measures: Arc::default(),
            weight,
            is_of_before: false,
        }
    }

    #[test]
    fn what_is_kept_of_the_models_is_bounded() {
        let mut limiting = Limiting::default();
        let paths = |limiting: &Limiting| {
            let models = limiting.models.iter();
            let paths = models.map(|it| it.path.display().to_string());
            paths.collect::<Vec<_>>()
        };
        for path in ["box", "stool", "chair"] {
            limiting.keep(known(path, MOST_KEPT / 3));
        }
        // Read again, it is the last one, and takes what it takes now.
        limiting.keep(known("box", 10));
        assert_eq!(paths(&limiting), ["stool", "chair", "box"]);
        assert_eq!(limiting.weight, 2 * (MOST_KEPT / 3) + 10);
        limiting.keep(known("table", MOST_KEPT / 2));
        assert_eq!(paths(&limiting), ["chair", "box", "table"]);
        limiting.keep(known("wall", MOST_KEPT + 1));
        assert!(limiting.models.is_empty());
        assert_eq!(limiting.weight, 0);
    }
}
