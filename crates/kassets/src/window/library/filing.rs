//! The categories of the models: read once every model is there, and changed, all away from the
//! thread of the window. The rules are those of `ka categories`.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_channel::{Receiver, Sender};
use gpui_design_system::{SelectOpener, SelectOption, Toast, quoted_title, toast};
use gpui_kit::{App, AsyncApp, Context, SharedString, WeakEntity, Window};
use kassets_core::Folder;
use kassets_core::categories::{Categories, Category, Change, Rules};
use kassets_core::project::{self, Done, ProjectError};
use kassets_core::solids::grouped;

use super::Library;
use super::shelf::Shelf;
use crate::output::shown;
use crate::window::choice::How;

/// One change is said at a time, of the categories or of a variant: the last one is what `Undo` takes
/// back.
pub const DONE: &str = "done";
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
    coming: VecDeque<Arc<What>>,
    /// The categories as they are shown.
    pub(super) shelf: Shelf,
    /// Opens the list of the categories over the view.
    pub(super) opener: SelectOpener,
    /// The file was said to be there.
    is_named: bool,
    /// Dropped with the folder: what was asked for before is still written.
    asks: Option<Sender<Ask>>,
}

enum Ask {
    Change(Arc<What>),
    /// Takes the last change back. With the time of its step, which is pushed again at that time when it
    /// cannot be.
    Undo(u64),
    /// These are the models now, each with its number.
    Follow(Vec<(usize, PathBuf)>),
}

/// A change that is asked for.
pub enum What {
    Move {
        /// By their numbers.
        models: Vec<usize>,
        to: String,
        /// The name of the model when it is alone.
        name: Option<SharedString>,
    },
    /// Into another one when its name is taken.
    Rename { from: String, to: String },
    /// A category is what the folders say again.
    Reset(String),
}

pub struct Known {
    categories: Categories,
    /// The rank of each model in the categories, by its number. None for one that left the folder.
    ranks: Arc<[Option<usize>]>,
}

impl Known {
    /// `models` are all those of the list, each with its number.
    fn read(folder: &Folder, models: Vec<(usize, PathBuf)>) -> Result<Self, String> {
        let rules = project::read(folder).map_err(|error| of_file(folder, &error))?;
        Ok(Self::with(folder, models, rules))
    }

    /// Other models, or other rules in the file. One that cannot be read changes nothing here: it is
    /// said with the next change.
    fn follow(&self, folder: &Folder, models: Vec<(usize, PathBuf)>) -> Self {
        let rules = project::read(folder);
        let rules = rules.unwrap_or_else(|_| self.categories.rules().clone());
        Self::with(folder, models, rules)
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
        Self {
            categories,
            ranks: ranks.into(),
        }
    }

    /// The same models, under other rules.
    fn under(&self, categories: Categories) -> Self {
        Self {
            categories,
            ranks: self.ranks.clone(),
        }
    }

    fn rank(&self, model: usize) -> Option<usize> {
        *self.ranks.get(model)?
    }

    /// What `ka categories` does: the file is read again first, and what was changed in it
    /// meanwhile is kept.
    fn change(&self, folder: &Folder, what: &What) -> Result<Filed, String> {
        let rules = project::read(folder).map_err(|error| of_file(folder, &error))?;
        let is_first = rules.is_empty();
        let before = self.categories.with(rules);
        let ranks = |models: &[usize]| -> Vec<usize> {
            let ranks = models.iter().filter_map(|one| self.rank(*one));
            ranks.collect()
        };
        let change = match what {
            What::Move { models, to, .. } => before.move_to(&ranks(models), to),
            What::Rename { from, to } => before.rename(from, to),
            What::Reset(category) => before.reset(category),
        };
        let change = change.map_err(|refusal| refusal.to_string())?;
        let kept = project::keep(folder, &change).map_err(|error| of_file(folder, &error))?;
        let after = before.with(kept.rules);

        let said = match what {
            What::Move { models, name, .. } => {
                let ranks = ranks(models);
                let is_moved = |rank: &&usize| before.of(**rank).name != after.of(**rank).name;
                let moved = ranks.iter().filter(is_moved).count();
                let to = ranks.first().map(|rank| after.of(*rank).name.clone());
                let what = match name {
                    Some(name) => quoted_title(name),
                    None if moved == 1 => "1 model".to_owned(),
                    None => format!("{} models", grouped(moved as u64)),
                };
                format!("{what}: {}", shown(&to.unwrap_or_default()))
            }
            What::Rename { from, to } => {
                let there = before.named(to).map(Category::key);
                let is_merged = there.is_some() && there != before.named(from).map(Category::key);
                let word = if is_merged { "now in" } else { "now" };
                let to = after.named(to).map_or(to, |category| &category.name);
                let name = |name: &str| quoted_title(&shown(name));
                format!("{} is {word} {}", name(from), name(to))
            }
            What::Reset(category) => {
                format!("{}: as the folders", quoted_title(&shown(category)))
            }
        };
        Ok(Filed {
            known: self.under(after),
            news: News {
                done: kept.done,
                is_first,
                is_step: !change.is_empty(),
                file: file_of(folder),
                said,
            },
            change,
        })
    }

    fn take_back(&self, folder: &Folder, change: &Change) -> Result<Filed, String> {
        let kept =
            project::keep(folder, &change.undo()).map_err(|error| of_file(folder, &error))?;
        let after = self.categories.with(kept.rules);
        Ok(Filed {
            known: self.under(after),
            change: change.clone(),
            news: News {
                done: kept.done,
                is_first: false,
                is_step: false,
                file: String::new(),
                said: String::new(),
            },
        })
    }
}

/// How the file is said: by its whole path when the project is around the opened folder. It asks the
/// disk.
pub(super) fn file_of(folder: &Folder) -> String {
    let file = project::file_of(folder);
    let name = file.strip_prefix(folder.root()).unwrap_or(&file);
    name.display().to_string()
}

pub(super) fn of_file(folder: &Folder, error: &ProjectError) -> String {
    format!("{}: {error}", file_of(folder))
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
    /// It can be taken back.
    is_step: bool,
    /// Where it is written.
    file: String,
    said: String,
}

/// What the line says of the category of some models.
pub struct Said {
    pub options: Vec<SelectOption>,
    /// The option they all are. None when they differ.
    pub at: Option<usize>,
    /// What is said when there is none.
    pub word: SharedString,
    /// The one they all are, or that word.
    pub name: SharedString,
}

impl Filing {
    /// Nothing is known of the folder that comes.
    pub(super) fn leave(&mut self) {
        *self = Self {
            round: self.round + 1,
            ..Self::default()
        };
    }

    pub(super) fn is_known(&self) -> bool {
        self.known.is_some()
    }

    /// What is shown follows what is known, and what is asked for.
    fn follow(&mut self) {
        if let Some(known) = &self.known {
            let coming = self.coming.iter().map(|what| &**what);
            self.shelf = Shelf::new(&known.categories, &known.ranks, coming, &self.shelf);
        }
    }

    /// None as long as nothing right can be said.
    pub(super) fn say(&self, models: &[usize]) -> Option<Said> {
        let of = self.shelf.of();
        let all = models.iter().map(|model| *of.get(*model)?);
        let all = all.collect::<Option<HashSet<usize>>>()?;
        let at = all.iter().next().copied().filter(|_| all.len() == 1);
        let word: SharedString = format!("{} categories", grouped(all.len() as u64)).into();
        let name = at.and_then(|at| self.shelf.list().get(at));
        let name = name.map_or(word.clone(), |kind| shown(&kind.name).into());
        (!all.is_empty()).then(|| Said {
            options: self.shelf.options().to_vec(),
            at,
            word,
            name,
        })
    }

    /// Whether something is to take back about a category.
    pub(super) fn is_changed(&self, category: &str) -> bool {
        let known = self.known.as_ref();
        let change = known.and_then(|known| known.categories.reset(category).ok());
        change.is_some_and(|change| !change.is_empty())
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
        let (round, models) = (self.filing.round, self.rows.every());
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

    /// Models came in the folder or left it, or the rules changed: they are filed again, after the
    /// changes that were asked for. To call each time those of the list are not the same.
    pub(super) fn models_changed(&self) {
        if let Some(asks) = &self.filing.asks {
            // Nobody listens when `kassets.toml` was not understood.
            let _ = asks.try_send(Ask::Follow(self.rows.every()));
        }
    }

    fn known(&mut self, round: u64, read: Result<Arc<Known>, String>, cx: &mut Context<Self>) {
        if self.filing.round != round {
            return;
        }
        match read {
            Ok(known) => {
                let is_first = self.rows.counts().categories.is_empty();
                self.filing.known = Some(known);
                self.shelve(cx);
                // Nobody looks at anything yet: the first one of the list is the one to show. Not one
                // that comes later.
                let is_new = is_first && self.back.is_first_chosen && self.is_untouched();
                if is_new && self.tabs.is_library() && self.rows.query().is_none() {
                    self.list.back_to_the_top();
                    if self.rows.chosen_index() != Some(0) {
                        self.show(0, How::Alone, cx);
                    }
                }
            }
            Err(why) => {
                let why = shown(&why);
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
        if let Some(kind) = self.filing.shelf.list().get(index) {
            self.move_to(kind.name.clone(), window, cx);
        }
    }

    /// Puts what is chosen in a category, a new one if there is none of that name.
    pub(super) fn move_to(&mut self, to: String, window: &mut Window, cx: &mut Context<Self>) {
        // The list that was open had the keyboard.
        self.give_keys(window, cx);
        self.file(self.changeable(), to, cx);
    }

    /// Puts models in a category, a new one if there is none of that name. Not those that left the
    /// folder while they were carried.
    pub(super) fn file(&mut self, models: Vec<usize>, to: String, cx: &mut Context<Self>) {
        let models = self.rows.there(models);
        if models.is_empty() {
            return;
        }
        let there = self.filing.shelf.named(&to);
        let to = there.map_or(to, |kind| kind.name.clone());
        let name = match models[..] {
            [model] => self.rows.of_number(model).map(|row| row.name.clone()),
            _ => None,
        };
        self.ask_for(What::Move { models, to, name }, cx);
    }

    /// Every change of the categories goes through here: it is shown at once, and written behind.
    pub(super) fn ask_for(&mut self, what: What, cx: &mut Context<Self>) {
        let Some(asks) = self.filing.asks.as_ref().filter(|_| self.filing.is_known()) else {
            return;
        };
        let what = Arc::new(what);
        // Listened to as long as the categories are known.
        let _ = asks.try_send(Ask::Change(what.clone()));
        self.filing.coming.push_back(what);
        self.filed_one(true, cx);
        self.shelve(cx);
    }

    /// The categories are others, or have other models.
    fn shelve(&mut self, cx: &mut Context<Self>) {
        self.filing.follow();
        self.reshelved(cx);
    }

    /// Takes back the last change of the categories that was not, whose step was taken at `after`.
    pub(super) fn unfile(&mut self, after: u64, cx: &mut Context<Self>) {
        toast::withdraw(DONE, cx);
        if let Some(asks) = &self.filing.asks {
            // Nobody listens when `kassets.toml` was not understood.
            let _ = asks.try_send(Ask::Undo(after));
        }
    }

    /// A change is in the file, or could not be written. `undone` is the time of the step that an undo took
    /// back.
    fn filed(
        &mut self,
        round: u64,
        undone: Option<u64>,
        filed: Result<(Arc<Known>, News), String>,
        cx: &mut Context<Self>,
    ) {
        let is_undo = undone.is_some();
        let is_here = self.filing.round == round;
        if is_here && !is_undo {
            // What the file says is shown again when it could not be changed.
            self.filing.coming.pop_front();
        }
        let (known, news) = match filed {
            Ok(filed) => filed,
            Err(why) => {
                if is_here {
                    match undone {
                        // It is still there, where it was in the history: what was done since comes after.
                        Some(after) => {
                            self.varying.not_unfiled(after);
                            self.say_last(cx);
                        }
                        // It is there no more.
                        None => self.filed_one(false, cx),
                    }
                    self.shelve(cx);
                }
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
        self.shelve(cx);
        if !is_undo && !news.is_step {
            self.filed_one(false, cx);
        }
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
                    done = done.detail(format!("Written in {}", shown(&news.file)));
                }
                let done = done.action("Undo", move |_, cx: &mut App| {
                    // The window may be closed.
                    let _ = library.update(cx, Self::undo);
                });
                toast(done.keyed(DONE), cx);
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
        let (undone, filed) = match ask {
            Ask::Follow(models) => {
                let follow = async move { before.follow(&folder, models) };
                known = Arc::new(background.spawn(follow).await);
                let now = Ok(known.clone());
                // The window may be closed.
                let _ = library.update(cx, |library, cx| library.known(round, now, cx));
                continue;
            }
            Ask::Change(what) => {
                let change = async move { before.change(&folder, &what) };
                (None, background.spawn(change).await)
            }
            Ask::Undo(after) => {
                let Some(change) = made.last().cloned() else {
                    continue;
                };
                let undo = async move { before.take_back(&folder, &change) };
                let undone = background.spawn(undo).await;
                if undone.is_ok() {
                    made.pop();
                }
                (Some(after), undone)
            }
        };
        let filed = filed.map(|filed| {
            if undone.is_none() && !filed.change.is_empty() {
                made.push(filed.change);
            }
            known = Arc::new(filed.known);
            (known.clone(), filed.news)
        });
        // The window may be closed.
        let _ = library.update(cx, |library, cx| library.filed(round, undone, filed, cx));
    }
}
