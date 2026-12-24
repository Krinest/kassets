//! The categories of the models: read once every model is there, and changed, all away from the
//! thread of the window. The rules are those of `ka categories`.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_channel::{Receiver, Sender};
use gpui_design_system::{SelectOption, Toast, quoted_title, toast};
use gpui_kit::{App, AsyncApp, Context, SharedString, WeakEntity, Window};
use kassets_core::Folder;
use kassets_core::categories::{Categories, Change, Rules};
use kassets_core::project::{self, Done, ProjectError};

use super::Library;
use crate::output::shown;

/// One change is said at a time: the last one is what `Undo` takes back.
const FILED: &str = "filed";
const NOT_FILED: &str = "not-filed";

/// What the window knows of the categories of a folder.
#[derive(Default)]
pub struct Filing {
    /// Which opening of a folder it is of: an answer may come once another one is opened.
    round: u64,
    /// None until every model is read, or when `kassets.toml` cannot be.
    known: Option<Arc<Known>>,
    /// Why there are none.
    pub(super) refused: Option<String>,
    /// What is being written, the oldest first. It is shown as done.
    coming: VecDeque<Coming>,
    /// The file was said to be there.
    is_named: bool,
    /// Dropped with the folder: what was asked for before is still written.
    asks: Option<Sender<Ask>>,
}

struct Coming {
    models: HashSet<usize>,
    to: String,
}

enum Ask {
    Move(Move),
    /// Takes the last change back.
    Undo,
    /// These are the models now, each with its number.
    Follow(Vec<(usize, PathBuf)>),
}

struct Move {
    /// By their numbers.
    models: Vec<usize>,
    to: String,
    /// The name of the model when it is alone.
    name: Option<SharedString>,
}

pub struct Known {
    categories: Categories,
    /// The rank of each model in the categories, by its number. None for one that left the folder.
    ranks: Arc<[Option<usize>]>,
    /// The categories as they are offered, in the same order.
    options: Vec<SelectOption>,
}

impl Known {
    /// `models` are all those of the folder, each with its number.
    fn read(folder: &Folder, models: Vec<(usize, PathBuf)>) -> Result<Self, ProjectError> {
        Ok(Self::with(folder, models, project::read(folder)?))
    }

    /// The same rules, on other models.
    fn follow(&self, folder: &Folder, models: Vec<(usize, PathBuf)>) -> Self {
        Self::with(folder, models, self.categories.rules().clone())
    }

    fn with(folder: &Folder, mut models: Vec<(usize, PathBuf)>, rules: Rules) -> Self {
        models.sort_by(|one, other| one.1.cmp(&other.1));
        let most = models.iter().map(|(number, _)| number + 1).max();
        let mut ranks = vec![None; most.unwrap_or_default()];
        for (rank, (number, _)) in models.iter().enumerate() {
            ranks[*number] = Some(rank);
        }
        let below = |path: &Path| path.strip_prefix(folder.root()).unwrap_or(path).to_owned();
        let models = models.iter().map(|(_, path)| below(path)).collect();
        let categories = Categories::new(folder.root(), models, rules);
        Self::of(categories, ranks.into())
    }

    fn of(categories: Categories, ranks: Arc<[Option<usize>]>) -> Self {
        let options = categories.list().iter().map(|category| {
            let name = shown(&category.name);
            // No name is taken for another part of the list.
            SelectOption::new(format!("is-{name}"), name)
        });
        Self {
            options: options.collect(),
            categories,
            ranks,
        }
    }

    fn rank(&self, model: usize) -> Option<usize> {
        *self.ranks.get(model)?
    }

    /// None for a model that has just come, or that left the folder.
    fn name(&self, model: usize) -> Option<&str> {
        Some(&self.categories.of(self.rank(model)?).name)
    }

    /// What `ka categories move` does: the file is read again first, and what was changed in it
    /// meanwhile is kept.
    fn change(&self, folder: &Folder, asked: &Move) -> Result<Filed, String> {
        let rules = project::read(folder).map_err(of_file)?;
        let is_first = rules.is_empty();
        let before = self.categories.with(rules);
        let ranks = asked.models.iter().filter_map(|one| self.rank(*one));
        let ranks: Vec<usize> = ranks.collect();
        let change = before.move_to(&ranks, &asked.to);
        let change = change.map_err(|refusal| refusal.to_string())?;
        let kept = project::keep(folder, &change).map_err(of_file)?;
        let after = before.with(kept.rules);

        let is_moved = |rank: &&usize| before.of(**rank).name != after.of(**rank).name;
        let moved = ranks.iter().filter(is_moved).count();
        let to = ranks.first().map(|rank| after.of(*rank).name.clone());
        let what = match &asked.name {
            Some(name) => quoted_title(name),
            None if moved == 1 => "1 model".to_owned(),
            None => format!("{moved} models"),
        };
        Ok(Filed {
            known: Self::of(after, self.ranks.clone()),
            change,
            news: News {
                done: kept.done,
                is_first,
                said: format!("{what}: {}", shown(&to.unwrap_or_default())),
            },
        })
    }

    fn take_back(&self, folder: &Folder, change: &Change) -> Result<Filed, String> {
        let kept = project::keep(folder, &change.undo()).map_err(of_file)?;
        let after = self.categories.with(kept.rules);
        Ok(Filed {
            known: Self::of(after, self.ranks.clone()),
            change: change.clone(),
            news: News {
                done: kept.done,
                is_first: false,
                said: String::new(),
            },
        })
    }
}

fn of_file(error: ProjectError) -> String {
    format!("{}: {error}", project::FILE)
}

/// A change that is in the file.
struct Filed {
    known: Known,
    change: Change,
    news: News,
}

/// What is said of it.
struct News {
    done: Done,
    /// There was no rule before.
    is_first: bool,
    said: String,
}

/// What the line says of the category of some models.
pub struct Said {
    pub options: Vec<SelectOption>,
    /// The option they all are. None when they differ, or when it is new.
    pub at: Option<usize>,
    /// What is said when there is none.
    pub word: SharedString,
}

impl Filing {
    /// Nothing is known of the folder that comes.
    pub(super) fn leave(&mut self) {
        *self = Self {
            round: self.round + 1,
            ..Self::default()
        };
    }

    /// None as long as nothing right can be said.
    pub(super) fn say(&self, models: &[usize]) -> Option<Said> {
        let known = self.known.as_ref()?;
        let coming = |model: usize| {
            let mut last = self.coming.iter().rev();
            let coming = last.find(|coming| coming.models.contains(&model))?;
            Some(coming.to.as_str())
        };
        let names = models.iter();
        let names = names.map(|model| coming(*model).or_else(|| known.name(*model)));
        let names = names.collect::<Option<HashSet<&str>>>()?;
        let mut list = known.categories.list().iter();
        let (at, word) = match names.iter().next() {
            Some(name) if names.len() == 1 => {
                (list.position(|one| one.name == **name), shown(name))
            }
            _ => (None, format!("{} categories", names.len())),
        };
        Some(Said {
            options: known.options.clone(),
            at,
            word: word.into(),
        })
    }

    /// The name of a category, by its rank among those that are offered.
    fn offered(&self, index: usize) -> Option<String> {
        let list = self.known.as_ref()?.categories.list();
        list.get(index).map(|category| category.name.clone())
    }
}

impl Library {
    /// Reads the categories, then changes them as it is asked, one change after the other.
    pub(super) fn read_categories(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        let (asks, asked) = async_channel::unbounded();
        self.filing.asks = Some(asks);
        let (round, models) = (self.filing.round, self.rows.paths());
        // Not held by the library: what is asked for is written, whatever is opened meanwhile.
        cx.spawn(async move |library, cx| {
            let from = folder.clone();
            let read = async move { Known::read(&from, models) };
            let read = cx.background_executor().spawn(read).await.map(Arc::new);
            let known = read.as_ref().ok().cloned();
            // The window may be closed.
            let _ = library.update(cx, |library, cx| library.known(round, read, cx));
            if let Some(known) = known {
                file(&library, round, folder, known, asked, cx).await;
            }
        })
        .detach();
    }

    /// Models came in the folder or left it: they are filed again, after the changes that were asked
    /// for. To call each time those of the list are not the same.
    pub(super) fn models_changed(&self) {
        if let Some(asks) = &self.filing.asks {
            // Nobody listens when `kassets.toml` was not understood.
            let _ = asks.try_send(Ask::Follow(self.rows.paths()));
        }
    }

    fn known(
        &mut self,
        round: u64,
        read: Result<Arc<Known>, ProjectError>,
        cx: &mut Context<Self>,
    ) {
        if self.filing.round != round {
            return;
        }
        match read {
            Ok(known) => self.filing.known = Some(known),
            Err(error) => {
                let why = shown(&of_file(error));
                self.filing.refused = Some(format!("No category is shown. {why}"));
            }
        }
        cx.notify();
    }

    /// Puts what is chosen in one of the categories that are offered.
    pub(super) fn move_to_offered(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(to) = self.filing.offered(index) {
            self.move_to(to, window, cx);
        }
    }

    /// Puts what is chosen in a category, a new one if there is none of that name.
    pub(super) fn move_to(&mut self, to: String, window: &mut Window, cx: &mut Context<Self>) {
        // The list that was open had the keyboard.
        self.give_keys(window, cx);
        let models = self.changeable();
        let (Some(known), Some(asks)) = (&self.filing.known, &self.filing.asks) else {
            return;
        };
        if models.is_empty() {
            return;
        }
        let there = known.categories.named(&to);
        let to = there.map_or(to, |category| category.name.clone());
        let name = match models[..] {
            [_] => self.wanted().map(|row| row.name.clone()),
            _ => None,
        };
        self.filing.coming.push_back(Coming {
            models: models.iter().copied().collect(),
            to: to.clone(),
        });
        // Listened to as long as the categories are known.
        let _ = asks.try_send(Ask::Move(Move { models, to, name }));
        cx.notify();
    }

    /// Takes back the last change of the categories that was not.
    pub(super) fn undo(&mut self, cx: &mut Context<Self>) {
        toast::withdraw(FILED, cx);
        if let Some(asks) = &self.filing.asks {
            // Nobody listens when `kassets.toml` was not understood.
            let _ = asks.try_send(Ask::Undo);
        }
    }

    /// A change is in the file, or could not be written.
    fn filed(
        &mut self,
        round: u64,
        is_undo: bool,
        filed: Result<(Arc<Known>, News), String>,
        cx: &mut Context<Self>,
    ) {
        let is_here = self.filing.round == round;
        if is_here && !is_undo {
            // What the file says is shown again when it could not be changed.
            self.filing.coming.pop_front();
        }
        cx.notify();
        let (known, news) = match filed {
            Ok(filed) => filed,
            Err(why) => {
                let title = match is_undo {
                    true => "The change was not undone",
                    false => "The category was not changed",
                };
                let failure = Toast::failure(title).detail(shown(&why));
                return toast(failure.keyed(NOT_FILED), cx);
            }
        };
        toast::withdraw(NOT_FILED, cx);
        if !is_here {
            return;
        }
        self.filing.known = Some(known);
        match news.done {
            Done::Unchanged if is_undo => {
                let nothing = Toast::notice("Nothing was undone");
                toast(nothing.detail("It was changed elsewhere since."), cx);
            }
            Done::Written | Done::Removed if !is_undo => {
                let library = cx.weak_entity();
                let mut done = Toast::success(news.said);
                if news.is_first && !self.filing.is_named {
                    self.filing.is_named = true;
                    done = done.detail(format!("Written in {}", project::FILE));
                }
                let done = done.action("Undo", move |_, cx: &mut App| {
                    // The window may be closed.
                    let _ = library.update(cx, Self::undo);
                });
                toast(done.keyed(FILED), cx);
            }
            _ => {}
        }
    }
}

/// Makes the changes that are asked for, each on what the one before left, until the folder is no
/// longer the opened one.
async fn file(
    library: &WeakEntity<Library>,
    round: u64,
    folder: Folder,
    mut known: Arc<Known>,
    asked: Receiver<Ask>,
    cx: &mut AsyncApp,
) {
    // Those that `Undo` takes back, the last one first.
    let mut made: Vec<Change> = Vec::new();
    while let Ok(ask) = asked.recv().await {
        let (folder, before) = (folder.clone(), known.clone());
        let background = cx.background_executor();
        let (is_undo, filed) = match ask {
            Ask::Follow(models) => {
                let follow = async move { before.follow(&folder, models) };
                known = Arc::new(background.spawn(follow).await);
                let now = Ok(known.clone());
                // The window may be closed.
                let _ = library.update(cx, |library, cx| library.known(round, now, cx));
                continue;
            }
            Ask::Move(asked) => {
                let change = async move { before.change(&folder, &asked) };
                (false, background.spawn(change).await)
            }
            Ask::Undo => {
                let Some(change) = made.last().cloned() else {
                    continue;
                };
                let undo = async move { before.take_back(&folder, &change) };
                let undone = background.spawn(undo).await;
                if undone.is_ok() {
                    made.pop();
                }
                (true, undone)
            }
        };
        let filed = filed.map(|filed| {
            if !is_undo && !filed.change.is_empty() {
                made.push(filed.change);
            }
            known = Arc::new(filed.known);
            (known.clone(), filed.news)
        });
        // The window may be closed.
        let _ = library.update(cx, |library, cx| library.filed(round, is_undo, filed, cx));
    }
}
