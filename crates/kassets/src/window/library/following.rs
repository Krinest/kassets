//! The list follows the opened folder: what other tools put in it comes in the list, what they take
//! away leaves it, and what they save has a new picture.
//!
//! What the watch says is taken in together, one group after the other: the names of a group are
//! prepared away from the window, which puts them in the list in one step. When some of it was not
//! said, or nothing is, the whole folder is compared with the list in the same way.
//!
//! A script may have its model from a module: when one changes, all are told again from their texts, of
//! which only those that changed are read again.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io;
use std::mem;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui_design_system::motion::PANEL;
use gpui_kit::{AppContext, Context, SharedString, Task};
use kassets_core::exports::{Exports, Filed, Numbers};
use kassets_core::scripts::{Reader, is_script};
use kassets_core::watch::{Changes, Unwatched};
use kassets_core::{Folder, is_model};
use kassets_render::Scripts;

use super::again::PATIENCE;
use super::{Library, Page};
use crate::window::rows::{Row, Rows};

/// More than this at once come and go without being animated.
const FEW: usize = 20;

/// The model that is no longer in the folder leaves the list this long after another one is chosen:
/// the second of two clicks is still on the same row.
const A_MOMENT: Duration = Duration::from_millis(600);

/// The least time between two comparisons with the disk that the window asks by coming back.
const BETWEEN: Duration = Duration::from_secs(5);

/// While the opened folder is not there, it is looked for this often.
const LOOKED_FOR: Duration = Duration::from_secs(2);

/// What is known of the folder that is not in the list yet. Dropped with the folder.
#[derive(Default)]
pub struct Following {
    due: Due,
    /// What was due is being prepared.
    working: Option<Task<()>>,
    /// The models that are not there any more, and when they leave the list: a tool may save by
    /// taking a file away and writing another one.
    absent: BTreeMap<PathBuf, Instant>,
    leaving: Option<Task<()>>,
    /// The exports that were read, but while others are looked at.
    numbers: Numbers,
    /// What the scripts said, but while they are told again.
    told: Told,
    /// Until those that fade are under their scripts.
    filing: Option<Task<()>>,
    /// When the whole folder was last compared as the window came back, and the next time.
    compared: Option<Instant>,
    comparing: Option<Task<()>>,
    /// The opened folder itself is not there.
    is_gone: bool,
    /// Until it is there again.
    returning: Option<Task<()>>,
    unwatched: Option<Unwatched>,
}

/// The models to put in the list, and those to take out of it.
#[derive(Default)]
struct Due {
    added: BTreeSet<PathBuf>,
    removed: BTreeSet<PathBuf>,
    /// Scripts that were saved: one may give a model from now on, or not any more.
    saved: BTreeSet<PathBuf>,
    /// Which files are exports has to be looked at again.
    exports: bool,
    /// The files that something happened to, among which some may be exports.
    touched: BTreeSet<PathBuf>,
    /// All of them have to be looked for.
    is_whole: bool,
}

impl Due {
    fn is_empty(&self) -> bool {
        let has_none = self.added.is_empty() && self.removed.is_empty() && self.saved.is_empty();
        !self.is_whole && !self.exports && has_none
    }

    /// Whether this file came, was saved or went away.
    fn touches(&self, path: &Path) -> bool {
        let mut all = [&self.added, &self.removed, &self.saved].into_iter();
        all.any(|paths| paths.contains(path))
    }

    fn has_script(&self) -> bool {
        let moved = self.added.iter().chain(&self.removed);
        moved.chain(&self.saved).any(|path| is_script(path))
    }
}

/// The scripts of the folder, and what their texts said.
#[derive(Default)]
struct Told {
    reader: Reader,
    /// None as long as they were not looked for.
    all: Option<BTreeSet<PathBuf>>,
}

impl Told {
    /// Every script of the folder, with whether it gives a model now.
    fn again(&mut self, folder: &Folder, due: &Due) -> Vec<(PathBuf, bool)> {
        let list = || folder.scripts().into_iter().collect();
        let all = self.all.get_or_insert_with(list);
        all.retain(|path| !due.removed.contains(path));
        let there = due.added.iter().chain(&due.saved);
        all.extend(there.filter(|path| is_script(path)).cloned());
        // Nothing tells of a module that is not among them, as one in a hidden folder.
        let reader = &mut self.reader;
        reader.keep(|path| all.contains(path) && !due.touches(path));
        let told = all
            .iter()
            .map(|path| (path.clone(), reader.gives_model(folder, path)));
        told.collect()
    }
}

impl Following {
    pub(super) fn is_gone(&self) -> bool {
        self.is_gone
    }

    /// The whole list is compared with the disk next. The folder was just [listed
    /// again](Library::list_again).
    pub(super) fn look_at_all(&mut self) {
        self.due.is_whole = true;
    }

    /// Which files are exports is looked at next.
    pub(super) fn look_at_exports(&mut self) {
        self.due.exports = true;
    }
}

/// The files of the opened folder that are the exports of its scripts. None as long as these do not
/// run: they would lead to nothing. A list that cannot be read hides nothing.
fn filed(folder: &Folder, scripts: &Scripts, numbers: &mut Numbers) -> Filed {
    of_exports(folder, scripts, |exports| {
        Some(exports.filed(&exports.list().ok()?, numbers))
    })
}

/// The same for the first image of a folder: see [`Exports::filed_by_size`].
pub(super) fn filed_by_size(folder: &Folder, scripts: &Scripts) -> Filed {
    of_exports(folder, scripts, |exports| {
        Some(exports.filed_by_size(&exports.list().ok()?))
    })
}

fn of_exports(
    folder: &Folder,
    scripts: &Scripts,
    look: impl FnOnce(&Exports) -> Option<Filed>,
) -> Filed {
    if !scripts.may_run(folder) {
        return Filed::new();
    }
    let exports = Exports::of(folder).ok();
    exports.as_ref().and_then(look).unwrap_or_default()
}

/// Whether a folder that had models is away. The place where a disk is mounted is there without it, and
/// holds nothing.
fn holds_nothing(root: &Path) -> bool {
    let is_bare = || fs::read_dir(root).is_ok_and(|mut entries| entries.next().is_none());
    !root.is_dir() || is_bare()
}

/// What the disk says.
struct Found {
    came: Vec<Row>,
    gone: Vec<PathBuf>,
    /// What could not be listed, when all was looked for. None when the folder is not there.
    whole: Option<Option<(Vec<PathBuf>, bool)>>,
    /// The files that are exports, when that was looked at.
    exports: Option<Filed>,
}

impl Found {
    /// `known` are the models of the list, or only its scripts when not all is looked for. Those of
    /// `looked_at` stay in it.
    fn of(
        folder: &Folder,
        due: Due,
        (known, looked_at): (&HashSet<PathBuf>, &HashSet<PathBuf>),
        told: &mut Told,
    ) -> Self {
        let row = |path: PathBuf| Row::of(folder.root(), path);
        if !due.is_whole {
            let scripts = match due.has_script() {
                true => told.again(folder, &due),
                false => Vec::new(),
            };
            let added = due.added.into_iter().filter(|path| is_model(path));
            let mut came: Vec<Row> = added.map(row).collect();
            let mut gone: Vec<PathBuf> = due.removed.into_iter().collect();
            for (path, gives_model) in scripts {
                match (known.contains(&path), gives_model) {
                    (false, true) => came.push(row(path)),
                    // What is wrong with one that is looked at is said in its place.
                    (true, false) if !looked_at.contains(&path) => gone.push(path),
                    _ => {}
                }
            }
            return Self {
                came,
                gone,
                whole: None,
                exports: None,
            };
        }
        // Some of what changed was not said.
        *told = Told::default();
        // A disk that is away does not empty the list.
        let had_none = known.is_empty() && folder.root().is_dir();
        if !had_none && holds_nothing(folder.root()) {
            return Self {
                came: Vec::new(),
                gone: Vec::new(),
                whole: Some(None),
                exports: None,
            };
        }
        let models = folder.models_and_scripts();
        let is_sure = models.unread.is_empty() && !models.cut;
        let listed: HashSet<&PathBuf> = models.files.iter().collect();
        let gone = known.iter().filter(|path| {
            let is_away = || {
                let about = fs::symlink_metadata(path);
                about.is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
            };
            !listed.contains(path) && (is_sure || is_away())
        });
        let gone = gone.cloned().collect();
        let came = models.files.into_iter();
        let came = came.filter(|path| !known.contains(path));
        Self {
            came: came.map(row).collect(),
            gone,
            whole: Some(Some((models.unread, models.cut))),
            exports: None,
        }
    }
}

impl Library {
    /// What the watch says of the models and of their pictures.
    pub(super) fn follow_changes(&mut self, changes: &Changes, cx: &mut Context<Self>) {
        self.following.unwatched = self.following.unwatched.or(changes.unwatched);
        if let Some(pictures) = &self.pictures
            && !changes.changed.is_empty()
        {
            let changed: Vec<PathBuf> = changes.changed.iter().cloned().collect();
            pictures.look_again(&changed);
            // A texture, or a script that others use, may be of any of them, and a script may place any
            // model.
            let is_any = !changed.iter().all(|path| is_model(path));
            for path in &changed {
                self.moving.numbers.forget(path);
            }
            let shots = &mut self.varying.shots;
            shots.draw_again(|model| is_any || is_script(model) || changes.changed.contains(model));
        }
        // A script may place any of them, and one that it looked for may come.
        let mut moved = changes.added.iter().chain(&changes.removed);
        let is_placed = changes.variants || moved.any(|path| is_model(path));
        if is_placed && self.rows.paths().iter().any(|(_, path)| is_script(path)) {
            self.renew_pictures();
            self.varying.shots.draw_again(is_script);
        }
        let due = &mut self.following.due;
        let moved = changes.added.iter().chain(&changes.removed);
        let touched = moved.chain(&changes.changed).filter(|path| is_model(path));
        due.touched.extend(touched.cloned());
        due.exports |= changes.exports || !due.touched.is_empty();
        let is_listed = |path: &&PathBuf| is_model(path) || is_script(path);
        for path in changes.added.iter().filter(is_listed) {
            due.removed.remove(path);
            due.added.insert(path.clone());
        }
        for path in changes.removed.iter().filter(is_listed) {
            due.added.remove(path);
            due.saved.remove(path);
            due.removed.insert(path.clone());
        }
        let saved = changes.changed.iter().filter(|path| is_script(path));
        due.saved.extend(saved.cloned());
        self.catch_up(cx);
    }

    /// The opened folder is not there: a disk may be away. Nothing of it was deleted, and what is on the
    /// screen stays. It is read again once it is back.
    pub(super) fn is_away(&mut self, cx: &mut Context<Self>) {
        self.following.is_gone = true;
        self.again.is_blind = true;
        cx.notify();
        let Some(root) = self.folder().map(|folder| folder.root().to_owned()) else {
            return;
        };
        self.following.returning = Some(cx.spawn(async move |library, cx| {
            loop {
                cx.background_executor().timer(LOOKED_FOR).await;
                let root = root.clone();
                let is_away = cx.background_spawn(async move { holds_nothing(&root) });
                if !is_away.await {
                    break;
                }
            }
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                library.following.returning = None;
                library.look_at_whole(cx);
            });
        }));
    }

    /// Compares the whole list with the disk as the window comes back, for a folder that does not
    /// tell its changes.
    pub(super) fn compare_soon(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let next = self.following.compared.map(|last| last + BETWEEN);
        if let Some(next) = next.filter(|next| *next > now) {
            let wait = cx.background_executor().timer(next - now);
            self.following.comparing.get_or_insert_with(|| {
                cx.spawn(async move |library, cx| {
                    wait.await;
                    // The window may be closed.
                    let _ = library.update(cx, |library, cx| {
                        library.following.comparing = None;
                        library.compare_soon(cx);
                        library.look_again(cx);
                    });
                })
            });
            return;
        }
        self.following.compared = Some(now);
        self.look_at_whole(cx);
    }

    fn look_at_whole(&mut self, cx: &mut Context<Self>) {
        self.list_again(cx);
        self.renew_pictures();
        self.following.look_at_all();
        self.catch_up(cx);
    }

    /// Any file of the folder may have come, gone or changed: every picture is looked at again, those
    /// in sight first.
    pub(super) fn renew_pictures(&mut self) {
        if let Page::Open(open) = &self.page
            && let Some(folder) = &open.folder
            && let Some(pictures) = &mut self.pictures
        {
            pictures.open(folder);
        }
    }

    /// Puts in the list what is due, once every model is read and what was due before is there.
    pub(super) fn catch_up(&mut self, cx: &mut Context<Self>) {
        let Page::Open(open) = &self.page else {
            return;
        };
        let Some(folder) = open.folder.clone().filter(|_| open.is_whole) else {
            return;
        };
        if self.following.working.is_some() || self.following.due.is_empty() {
            return;
        }
        let mut due = mem::take(&mut self.following.due);
        let mut numbers = mem::take(&mut self.following.numbers);
        let mut told = mem::take(&mut self.following.told);
        let scripts = self.loader.scripts().clone();
        let known: Vec<PathBuf> = match due.is_whole || due.has_script() {
            true => {
                let paths = self.rows.paths().into_iter().map(|(_, path)| path);
                let is_asked = |path: &PathBuf| due.is_whole || is_script(path);
                paths.filter(is_asked).collect()
            }
            false => Vec::new(),
        };
        let is_looked_at = |path: &&PathBuf| {
            let chosen = self.rows.chosen();
            self.tabs.of(path).is_some() || chosen.is_some_and(|it| it.path == **path)
        };
        let looked_at: HashSet<PathBuf> = known.iter().filter(is_looked_at).cloned().collect();
        // One that is there again is said to have come.
        let absent = self.following.absent.keys().cloned().collect::<Vec<_>>();
        let find = cx.background_executor().spawn(async move {
            let mut known: HashSet<PathBuf> = known.into_iter().collect();
            for path in &absent {
                known.remove(path);
            }
            for path in mem::take(&mut due.touched) {
                numbers.forget(&path);
            }
            // After the files: what is written meanwhile is told once more.
            let looks = due.exports || due.is_whole;
            let mut found = Found::of(&folder, due, (&known, &looked_at), &mut told);
            if looks && !matches!(found.whole, Some(None)) {
                found.exports = Some(filed(&folder, &scripts, &mut numbers));
            }
            (found, numbers, told)
        });
        self.following.working = Some(cx.spawn(async move |library, cx| {
            let (found, numbers, told) = find.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                library.following.numbers = numbers;
                library.following.told = told;
                library.caught_up(found, cx);
            });
        }));
    }

    fn caught_up(&mut self, found: Found, cx: &mut Context<Self>) {
        self.following.working = None;
        match found.whole {
            Some(None) => self.is_away(cx),
            Some(Some((unread, is_cut))) => {
                self.unread = unread;
                self.is_cut = is_cut;
                if mem::take(&mut self.following.is_gone)
                    && let Some(folder) = self.folder().cloned()
                {
                    // Its watch ended with it.
                    self.following.unwatched = None;
                    self.again.is_blind = false;
                    self.again.follow(&folder);
                }
            }
            None => {}
        }
        // An export was not in the list: it is not waited for there.
        let gone = found.gone.into_iter();
        let (exports, gone): (Vec<_>, Vec<_>) = gone.partition(|path| self.rows.is_export(path));
        if !exports.is_empty() {
            if let Some(pictures) = &mut self.pictures {
                pictures.without(&exports);
            }
            self.take_away(&exports, cx);
        }
        if let Some(exports) = found.exports {
            self.file_exports(exports, cx);
        }
        if !gone.is_empty() {
            self.miss(gone, cx);
        }
        if !found.came.is_empty() {
            self.welcome(found.came, cx);
        }
        cx.notify();
        self.catch_up(cx);
    }

    /// These models are not there any more. They leave the list if they do not come back soon.
    fn miss(&mut self, gone: Vec<PathBuf>, cx: &mut Context<Self>) {
        if let Some(pictures) = &mut self.pictures {
            pictures.without(&gone);
        }
        self.models_left(&gone, cx);
        let due = cx.background_executor().now() + PATIENCE;
        for path in gone {
            self.following.absent.entry(path).or_insert(due);
        }
        self.wait_for_absent(cx);
    }

    /// These models came, or came back.
    pub(super) fn welcome(&mut self, mut came: Vec<Row>, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let is_few = came.len() <= FEW;
        for row in &mut came {
            row.arrived = is_few.then_some(now);
            self.following.absent.remove(&row.place.path);
        }
        let mut paths: Vec<_> = came.iter().map(|row| row.place.path.clone()).collect();
        let is_more = self.rows.add(came);
        self.models_came(&paths, cx);
        self.follow_files(cx);
        paths.retain(|path| !self.rows.is_export(path));
        if let Some(pictures) = &self.pictures {
            pictures.also(&paths);
        }
        self.greet(cx);
        if !is_more {
            return;
        }
        self.say_count(cx);
        self.choose_first(true, cx);
        self.models_changed();
        self.corrected_again(cx);
    }

    /// The files that are exports are these now: they go under their scripts, and those that are no more
    /// come in the list.
    fn file_exports(&mut self, exports: Filed, cx: &mut Context<Self>) {
        if !self.rows.set_exports(exports) {
            return;
        }
        let now = cx.background_executor().now();
        if !self.rows.fade_exports(FEW, now) {
            return self.exports_filed(cx);
        }
        let wait = cx.background_executor().timer(PANEL);
        self.following.filing = Some(cx.spawn(async move |library, cx| {
            wait.await;
            // The window may be closed.
            let _ = library.update(cx, Self::exports_filed);
        }));
    }

    fn exports_filed(&mut self, cx: &mut Context<Self>) {
        self.relist(cx, Rows::follow_exports);
        self.greet(cx);
        self.leave_no_favourite(cx);
        self.choose_first(true, cx);
        self.models_changed();
        self.corrected_again(cx);
    }

    /// The files that are exports no more have just come.
    fn greet(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let out = self.rows.take_out(FEW, now);
        if let Some(pictures) = self.pictures.as_ref().filter(|_| !out.is_empty()) {
            pictures.also(&out);
        }
    }

    /// Another model is chosen: the one before leaves the list, if it is no longer in the folder.
    pub(super) fn let_go(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.rows.lost_behind().map(ToOwned::to_owned) else {
            return;
        };
        let due = cx.background_executor().now() + A_MOMENT;
        self.following.absent.entry(path).or_insert(due);
        self.wait_for_absent(cx);
    }

    fn wait_for_absent(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let next = self.following.absent.values().min();
        self.following.leaving = next.map(|next| {
            let wait = cx
                .background_executor()
                .timer(next.saturating_duration_since(now));
            cx.spawn(async move |library, cx| {
                wait.await;
                // The window may be closed.
                let _ = library.update(cx, Self::depart);
            })
        });
    }

    /// Those that were waited for enough fade, then leave.
    fn depart(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let absent = &mut self.following.absent;
        let due = absent.iter().filter(|(_, due)| **due <= now);
        let due: Vec<PathBuf> = due.map(|(path, _)| path.clone()).collect();
        let is_few = due.len() <= FEW;
        let mut out = Vec::new();
        for path in due {
            if is_few && self.rows.fade(&path, now) {
                absent.insert(path, now + PANEL);
            } else {
                absent.remove(&path);
                out.push(path);
            }
        }
        if !out.is_empty() {
            self.take_away(&out, cx);
        }
        self.wait_for_absent(cx);
        cx.notify();
    }

    pub(super) fn take_away(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let before = self.rows.chosen().cloned();
        self.rows.remove(paths);
        self.greet(cx);
        if self.rows.chosen() != before.as_ref() && self.tabs.is_library() {
            // It was one of several, and the keys go to another one.
            self.list.leave_chosen();
            self.show_chosen(cx);
        }
        self.follow_files(cx);
        self.say_count(cx);
        self.models_changed();
        self.corrected_again(cx);
    }

    /// Whether a model that is still shown is no longer in the folder.
    pub(super) fn is_lost(&self, row: &Row) -> bool {
        let is_whole = matches!(&self.page, Page::Open(open) if open.is_whole);
        is_whole && self.rows.is_lost(&row.place)
    }

    /// Whether nothing is made for a model, which may be on its way back.
    pub(super) fn is_absent(&self, row: &Row) -> bool {
        row.is_lost || self.following.absent.contains_key(&row.place.path)
    }

    /// What is said under the list.
    pub(super) fn foot(&self) -> Option<SharedString> {
        if let Some(notice) = self.notice {
            return Some(notice.into());
        }
        let followed = match self.following.unwatched {
            _ if self.following.is_gone => Some("The folder is not there any more."),
            None => None,
            Some(Unwatched::Limit) => Some(
                "Too many folders to be watched: what changes is seen when you come back to this \
                 window.",
            ),
            Some(Unwatched::Network) => Some(
                "A folder on the network: what changes is seen when you come back to this window.",
            ),
            Some(Unwatched::Failed(_)) => Some(
                "The folder is not watched: what changes is seen when you come back to this window.",
            ),
        };
        let missing = self.missing();
        match (missing, followed) {
            (Some(missing), Some(followed)) => Some(format!("{missing} {followed}").into()),
            (missing, followed) => missing.or(followed.map(Into::into)),
        }
    }
}
