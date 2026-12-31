//! The views of the project: read when a folder is opened and again when something else writes them,
//! kept, renamed and deleted when the view asks for it and only then. All of it can be taken back.
//! The files are only written by the core, which refuses what something else has changed since.

use std::collections::HashSet;
use std::mem;
use std::path::PathBuf;
use std::sync::Arc;

use gpui_design_system::{Toast, toast};
use gpui_kit::{App, AppContext, Context, SharedString};
use kassets_core::Folder;
use kassets_core::solids::grouped;
use kassets_core::variants::folded;
use kassets_core::views::{Deleted, KeptError, VIEWS, View, ViewError, Views};

use super::Library;
use super::filing::DONE;
use super::variants::Done;
use crate::output::{message_line, shown};
use crate::window::said::sentence;
use crate::window::view::{OnView, SAME};

/// The toast of what could not be done.
const REFUSED: &str = "view-not-changed";
const BUSY: &str = "Something else is being written.";

/// What the window knows of the reading of the views.
#[derive(Default)]
pub struct Viewing {
    /// Goes up with what is written here: a listing that began before does not know of it.
    writes: u64,
    is_listing: bool,
    /// They have to be listed once more.
    is_due: bool,
    /// The files that were said not to be read.
    told: HashSet<PathBuf>,
}

/// What was done to a view, and can be taken back.
pub struct Viewed {
    step: Step,
    /// How many times something was tried before: what was done last is taken back first.
    pub after: u64,
}

enum Step {
    Kept {
        now: View,
        /// The one it took the place of.
        before: Option<Arc<View>>,
        /// The folders that were made for it.
        made: Vec<PathBuf>,
    },
    Renamed {
        now: View,
        before: Arc<View>,
    },
    Deleted {
        view: Arc<View>,
        deleted: Deleted,
    },
}

/// Why nothing was written.
enum Refused {
    /// Another view has the name.
    Same,
    Why(ViewError),
}

impl From<ViewError> for Refused {
    fn from(why: ViewError) -> Self {
        Self::Why(why)
    }
}

impl Refused {
    /// Something else wrote the file since it was read, or took it away.
    fn is_other(&self) -> bool {
        let kept = match self {
            Self::Why(ViewError::Kept(kept)) => kept,
            Self::Why(_) | Self::Same => return false,
        };
        matches!(kept, KeptError::Changed | KeptError::NotThere)
    }

    fn sentence(&self) -> String {
        match self {
            Self::Same => SAME.to_owned(),
            Self::Why(ViewError::Kept(KeptError::Changed)) => {
                "Something else has changed it since.".to_owned()
            }
            Self::Why(why) => sentence(&why.to_string()),
        }
    }
}

/// Never two views of one name, whatever came on the disk since they were listed.
fn is_free(views: &Views, name: &str, but: Option<&str>) -> Result<(), Refused> {
    let listed = views.list()?.views;
    let mut others = listed.iter().filter(|view| Some(&*view.file) != but);
    match others.any(|view| folded(&view.name) == folded(name)) {
        true => Err(Refused::Same),
        false => Ok(()),
    }
}

/// For the background.
fn write(folder: &Folder, asked: OnView) -> Result<Step, Refused> {
    let views = Views::of(folder);
    Ok(match asked {
        OnView::Keep {
            eyes,
            direction,
            is_inside,
            over: Some(before),
            ..
        } => Step::Kept {
            now: views.keep_over(&before, eyes, direction, is_inside)?,
            before: Some(before),
            made: Vec::new(),
        },
        OnView::Keep {
            name,
            eyes,
            direction,
            is_inside,
            over: None,
        } => {
            is_free(&views, &name, None)?;
            let made = views.not_there();
            Step::Kept {
                now: views.keep(&name, eyes, direction, is_inside)?,
                before: None,
                made,
            }
        }
        OnView::Rename(before, name) => {
            is_free(&views, &name, Some(&before.file))?;
            Step::Renamed {
                now: views.rename(&before, &name)?,
                before,
            }
        }
        OnView::Delete(view) => Step::Deleted {
            deleted: views.delete(&view)?,
            view,
        },
    })
}

impl Step {
    /// For the background.
    fn take_back(&self, folder: &Folder) -> Result<(), Refused> {
        let views = Views::of(folder);
        match self {
            Self::Kept { now, before, made } => views.take_back(now, before.as_deref(), made)?,
            Self::Renamed { now, before } => {
                is_free(&views, &before.name, Some(&before.file))?;
                views.take_back(now, Some(before), &[])?;
            }
            Self::Deleted { view, deleted } => {
                is_free(&views, &view.name, None)?;
                views.put_back(deleted)?;
            }
        }
        Ok(())
    }

    /// What is said once it is taken back.
    fn taken_back(&self) -> String {
        match self {
            Self::Kept {
                now, before: None, ..
            } => format!("{} is taken back", shown(&now.name)),
            Self::Kept { now, .. } => format!("{} is as it was", shown(&now.name)),
            Self::Renamed { now, before } => {
                format!("{} is {} again", shown(&now.name), shown(&before.name))
            }
            Self::Deleted { view, .. } => format!("{} is there again", shown(&view.name)),
        }
    }
}

impl Library {
    /// The views are read, or read again, in the background.
    pub(super) fn views_again(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        if mem::replace(&mut self.viewing.is_listing, true) {
            self.viewing.is_due = true;
            return;
        }
        let (round, writes) = (self.varying.round(), self.viewing.writes);
        cx.spawn(async move |library, cx| {
            let listed = cx.background_spawn(async move { Views::of(&folder).list() });
            let listed = listed.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() != round {
                    return;
                }
                library.viewing.is_listing = false;
                let is_due = mem::take(&mut library.viewing.is_due);
                if is_due || library.viewing.writes != writes {
                    return library.views_again(cx);
                }
                match listed {
                    Ok(listed) => {
                        let views = listed.views.into_iter().map(Arc::new).collect();
                        library
                            .view
                            .update(cx, |view, cx| view.has_views(views, cx));
                        library.say_unread_views(&listed.unread, cx);
                    }
                    Err(why) => {
                        let what = format!("the views are not listed: {why}");
                        message_line("warning", Some(VIEWS), None, &what);
                    }
                }
            });
        })
        .detach();
    }

    fn say_unread_views(&mut self, unread: &[(PathBuf, ViewError)], cx: &mut Context<Self>) {
        let told = &mut self.viewing.told;
        let new = unread.iter().filter(|(path, _)| told.insert(path.clone()));
        let new: Vec<&(PathBuf, ViewError)> = new.collect();
        for (path, why) in &new {
            let why = why.to_string();
            message_line("warning", Some(&path.to_string_lossy()), None, &why);
        }
        if let Some((path, why)) = new.first() {
            let title = match new.len() {
                1 => "1 view cannot be read".to_owned(),
                many => format!("{} views cannot be read", grouped(many as u64)),
            };
            let file = path.file_name().unwrap_or_default().to_string_lossy();
            let detail = format!("{}: {}", shown(&file), sentence(&why.to_string()));
            toast(Toast::failure(title).detail(detail), cx);
        }
    }

    /// Writes among the views of the project: the one place where that is done.
    pub(super) fn view_asked(&mut self, asked: &OnView, cx: &mut Context<Self>) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        let name = match asked {
            OnView::Keep { name, .. } => name.clone(),
            OnView::Rename(view, _) | OnView::Delete(view) => view.name.clone().into(),
        };
        if self.kept.is_saving || !self.varying.begin() {
            return self.not_viewed(asked, &name, BUSY.to_owned(), cx);
        }
        let (round, asked) = (self.varying.round(), asked.clone());
        cx.spawn(async move |library, cx| {
            let given = asked.clone();
            let done = cx.background_spawn(async move { write(&folder, given) });
            let done = done.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() != round {
                    return;
                }
                library.varying.end();
                match done {
                    Ok(step) => library.viewed(step, cx),
                    Err(why) => {
                        library.not_viewed(&asked, &name, why.sentence(), cx);
                        // What it was refused for may not be known here yet.
                        library.views_again(cx);
                    }
                }
            });
        })
        .detach();
    }

    fn viewed(&mut self, step: Step, cx: &mut Context<Self>) {
        self.viewing.writes += 1;
        let mut detail = None;
        let title = self.view.update(cx, |view, cx| {
            let mut all = view.views().to_vec();
            let title = match &step {
                Step::Kept { now, .. } => {
                    all.retain(|it| it.file != now.file);
                    all.push(Arc::new(now.clone()));
                    view.view_was_kept(now);
                    detail = Some(format!("{VIEWS}/{}.toml", now.file));
                    format!("{} kept", shown(&now.name))
                }
                Step::Renamed { now, before } => {
                    all.retain(|it| it.file != now.file);
                    all.push(Arc::new(now.clone()));
                    format!("{} is now {}", shown(&before.name), shown(&now.name))
                }
                Step::Deleted { view: gone, .. } => {
                    all.retain(|it| it.file != gone.file);
                    format!("{} deleted", shown(&gone.name))
                }
            };
            view.has_views(all, cx);
            title
        });
        let after = self.varying.tries;
        let last = Box::new(Viewed { step, after });
        self.varying.steps.push(Done::Viewed(last));
        self.say_last(cx);
        toast::withdraw(REFUSED, cx);
        let library = cx.weak_entity();
        let said = Toast::success(title).action("Undo", move |_, cx: &mut App| {
            // The window may be closed.
            let _ = library.update(cx, Self::undo);
        });
        let said = match detail {
            Some(detail) => said.detail(shown(&detail)),
            None => said,
        };
        toast(said.keyed(DONE), cx);
    }

    fn not_viewed(
        &mut self,
        asked: &OnView,
        name: &SharedString,
        why: String,
        cx: &mut Context<Self>,
    ) {
        let done = match asked {
            OnView::Keep { name, .. } => {
                self.view
                    .update(cx, |view, _| view.propose_view(name.clone()));
                "kept"
            }
            OnView::Rename(..) => "renamed",
            OnView::Delete(_) => "deleted",
        };
        message_line(
            "warning",
            None,
            None,
            &format!("a view is not {done}: {why}"),
        );
        let failure = Toast::failure(format!("{} was not {done}", shown(name)));
        toast(failure.detail(why).keyed(REFUSED), cx);
    }

    pub(super) fn take_view_back(&mut self, last: Box<Viewed>, cx: &mut Context<Self>) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        if !self.varying.begin() {
            return self.varying.steps.push(Done::Viewed(last));
        }
        toast::withdraw(DONE, cx);
        let round = self.varying.round();
        cx.spawn(async move |library, cx| {
            let done = cx.background_spawn(async move {
                let done = last.step.take_back(&folder);
                (last, done)
            });
            let (last, done) = done.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.varying.round() != round {
                    return;
                }
                library.varying.end();
                library.viewing.writes += 1;
                match done {
                    Ok(()) => {
                        let said = Toast::notice(last.step.taken_back());
                        toast(said.keyed(DONE), cx);
                    }
                    Err(why) => {
                        let nothing = Toast::notice("Nothing was undone");
                        toast(nothing.detail(why.sentence()), cx);
                        if !why.is_other() {
                            // It may be possible later.
                            library.varying.steps.push(Done::Viewed(last));
                        }
                    }
                }
                library.views_again(cx);
                library.say_last(cx);
            });
        })
        .detach();
    }
}
