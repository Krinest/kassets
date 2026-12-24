//! What is tried on the models of the opened folder: the changes of each of them, and what a hand is
//! doing to the one that is shown. Plain values, which know nothing of a window.

use std::collections::{HashMap, HashSet};
use std::mem;
use std::sync::Arc;

use gpui_kit::SharedString;
use kassets_core::changes::{Changes, Look, Looks, Places, Setting, Share, Target, Tint, Trial};
use kassets_core::facts::Facts;
use kassets_core::glam::Vec3;
use kassets_core::model::Material;
use kassets_render::PieceKey;

use super::parts::Tree;

/// What several pieces that are not alike say of a setting.
const MIXED: &str = "mixed";
/// What a piece says of a setting that its material gives by a picture: no single value is right.
const PICTURE: &str = "texture";

/// What a model that was read can be changed by, and what it says before that.
pub struct Opened {
    places: Arc<Places>,
    /// What each material says, then what the surfaces that have none do.
    materials: Vec<Own>,
}

/// What a material of the model says.
struct Own {
    tint: Given<Tint>,
    roughness: Given<Share>,
    metallic: Given<Share>,
}

/// A value of the model, or of its changes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Given<T> {
    value: T,
    /// It multiplies a picture: it is not what is seen.
    is_picture: bool,
}

impl Opened {
    pub fn of(places: Arc<Places>, facts: &Facts) -> Self {
        let tint = |[r, g, b]: [f32; 3], is_picture| Given {
            // One that is out of what a screen shows starts from the nearest one.
            value: Tint::of_linear(Vec3::new(r, g, b).clamp(Vec3::ZERO, Vec3::ONE))
                .unwrap_or(Tint([0; 3])),
            is_picture,
        };
        let share = |value: f32, has_map: bool| Given {
            value: nearest(f64::from(value)),
            is_picture: has_map && value != 0.0,
        };
        let materials = facts.materials.iter().map(|it| Own {
            tint: tint(it.base_color, it.textures.base_color.is_some()),
            roughness: share(it.roughness, it.textures.roughness.is_some()),
            metallic: share(it.metallic, it.textures.metallic.is_some()),
        });
        let neutral = Material::default();
        let neutral = Own {
            tint: tint(neutral.base_color.to_array(), false),
            roughness: share(neutral.roughness, false),
            metallic: share(neutral.metallic, false),
        };
        Self {
            places,
            materials: materials.chain([neutral]).collect(),
        }
    }

    fn own(&self, piece: PieceKey) -> &Own {
        let last = self.materials.len() - 1;
        &self.materials[piece.material.unwrap_or(last).min(last)]
    }
}

/// The nearest value a setting can have.
fn nearest(value: f64) -> Share {
    let inside = if value.is_nan() { 0.0 } else { value };
    Share::new(inside.clamp(0.0, 1.0) as f32).expect("it is inside")
}

/// A share as a slider holds it, in hundredths.
pub fn hundredths(share: Share) -> f64 {
    (f64::from(share.get()) * 1000.0).round() / 10.0
}

pub fn of_hundredths(value: f64) -> Share {
    nearest(value / 100.0)
}

/// Which way a step of the history is taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Undo,
    Redo,
}

/// What can be done with what was tried on the model that is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct History {
    pub can_undo: bool,
    pub can_redo: bool,
    /// The model is not as it was opened.
    pub is_changed: bool,
}

/// A setting over all that is chosen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown<T> {
    /// The one they all have, or where a hand starts from when there is none.
    pub value: T,
    /// Said in place of the value when there is no single one.
    pub word: Option<&'static str>,
    /// What the model says, when it is one value for all.
    pub opened: Option<T>,
    /// It is not as the model says somewhere.
    pub is_changed: bool,
}

/// The settings over all that is chosen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Values {
    pub tint: Shown<Tint>,
    pub roughness: Shown<Share>,
    pub metallic: Shown<Share>,
    /// Nothing of it is seen.
    pub is_hidden: bool,
}

/// From what the model says for each piece, and what the changes do.
fn over<T: Copy + PartialEq>(
    mut pieces: impl Iterator<Item = (Given<T>, Option<T>)>,
) -> Option<Shown<T>> {
    let now = |(own, said): (Given<T>, Option<T>)| {
        let said = said.map(|value| Given {
            value,
            is_picture: false,
        });
        said.unwrap_or(own)
    };
    let first = pieces.next()?;
    let (own, is) = (first.0, now(first));
    let mut opened = (!own.is_picture).then_some(own.value);
    let mut is_changed = is != own;
    let mut word = is.is_picture.then_some(PICTURE);
    for piece in pieces {
        let (other, there) = (piece.0, now(piece));
        opened = opened.filter(|value| !other.is_picture && *value == other.value);
        is_changed |= there != other;
        // Two pictures say as little as one.
        let is_alike = match (is.is_picture, there.is_picture) {
            (true, true) => true,
            (false, false) => is.value == there.value,
            _ => false,
        };
        if !is_alike {
            word = Some(MIXED);
        }
    }
    Some(Shown {
        value: is.value,
        word,
        opened,
        is_changed,
    })
}

/// What a control tells of a setting.
#[derive(Clone, Debug)]
pub enum Change {
    /// The hand goes on.
    Going(Setting),
    Done(Setting),
    /// All is as it was before the hand came.
    GivenUp,
}

/// What a hand is doing. It holds on to what was chosen when it began.
struct Gesture {
    targets: Vec<Target>,
    /// The last thing it said, until the next image.
    said: Option<Setting>,
    /// Which setting it is on, whatever its value.
    kind: Setting,
}

/// The model that is shown.
struct Now {
    file: SharedString,
    opened: Arc<Opened>,
    tree: Arc<Tree>,
    looks: Arc<Looks>,
    /// What it looks like without any change.
    as_opened: Arc<Looks>,
    /// The rows nothing is seen of.
    hidden: Arc<HashSet<usize>>,
    /// How many pieces are hidden.
    hidden_count: usize,
}

/// One trial for each model of the folder, by its file. They last as long as it is open: what is on
/// the disk is for the library.
#[derive(Default)]
pub struct Trials {
    by_file: HashMap<SharedString, Trial>,
    now: Option<Now>,
    gesture: Option<Gesture>,
    /// Those that changed and were not [taken](Self::take_changed) since.
    changed: HashSet<SharedString>,
}

impl Trials {
    /// Another model is shown, or the same one that was read again: its changes are put on it.
    pub fn show(&mut self, file: &SharedString, opened: &Arc<Opened>, tree: &Arc<Tree>) {
        self.leave();
        let as_opened = Arc::new(opened.places.looks(&Changes::default()));
        self.now = Some(Now {
            file: file.clone(),
            opened: opened.clone(),
            tree: tree.clone(),
            looks: as_opened.clone(),
            as_opened,
            hidden: Arc::default(),
            hidden_count: 0,
        });
        self.see();
    }

    /// No model is shown any more. What was done to it stays.
    pub fn leave(&mut self) {
        self.finish();
        self.now = None;
    }

    /// The folder is not open any more.
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    /// What changed since the last time, whatever did it. A gesture that is under way is for later:
    /// it is one change, once it ends.
    pub fn take_changed(&mut self) -> Vec<(SharedString, Changes)> {
        let on = self.gesture.as_ref().and(self.now.as_ref());
        let on = on.map(|now| now.file.clone());
        let files = self
            .changed
            .iter()
            .filter(|file| Some(*file) != on.as_ref());
        let files: Vec<SharedString> = files.cloned().collect();
        let taken = files.into_iter().map(|file| {
            self.changed.remove(&file);
            let changes = self.of(&file).cloned().unwrap_or_default();
            (file, changes)
        });
        taken.collect()
    }

    /// A hand is on a control.
    pub fn is_held(&self) -> bool {
        self.gesture.is_some()
    }

    pub fn has_changed(&self) -> bool {
        !self.changed.is_empty()
    }

    /// What was tried on a model, as far as it is known here.
    pub fn of(&self, file: &SharedString) -> Option<&Changes> {
        self.by_file.get(file).map(Trial::changes)
    }

    /// Whether something was done here on a model: what the disk says of it does not replace that.
    pub fn is_used(&self, file: &SharedString) -> bool {
        let trial = self.by_file.get(file);
        let is_now = self.now.as_ref().is_some_and(|now| now.file == *file);
        let is_held = is_now && self.gesture.is_some();
        is_held
            || self.changed.contains(file)
            || trial.is_some_and(|it| it.can_undo() || it.can_redo())
    }

    /// What was tried on a model is this, in place of all that was done here. Without a history.
    pub fn put(&mut self, file: &SharedString, changes: Changes) {
        if self.now.as_ref().is_some_and(|now| now.file == *file) {
            self.gesture = None;
        }
        self.changed.remove(file);
        if changes.is_empty() {
            self.by_file.remove(file);
        } else {
            self.by_file.insert(file.clone(), Trial::new(changes));
        }
        self.see();
    }

    /// The changes whose part the model that is shown does not have.
    pub fn waiting(&self) -> &[Target] {
        let now = self.now.as_ref();
        now.map(|now| now.looks.waiting()).unwrap_or_default()
    }

    /// What the model that is shown looks like now.
    pub fn looks(&self) -> Option<&Arc<Looks>> {
        self.now.as_ref().map(|now| &now.looks)
    }

    /// What it looked like when it was opened.
    pub fn as_opened(&self) -> Option<&Arc<Looks>> {
        self.now.as_ref().map(|now| &now.as_opened)
    }

    /// The rows nothing is seen of.
    pub fn hidden(&self) -> Arc<HashSet<usize>> {
        let now = self.now.as_ref();
        now.map(|now| now.hidden.clone()).unwrap_or_default()
    }

    /// How many pieces are hidden.
    pub fn hidden_count(&self) -> usize {
        self.now.as_ref().map_or(0, |now| now.hidden_count)
    }

    /// The changes of the model that is shown.
    #[cfg(test)]
    pub fn changes(&self) -> Changes {
        let trial = self
            .now
            .as_ref()
            .and_then(|now| self.by_file.get(&now.file));
        trial.map(|it| it.changes().clone()).unwrap_or_default()
    }

    pub fn history(&self) -> History {
        let now = self.now.as_ref();
        let Some(trial) = now.and_then(|now| self.by_file.get(&now.file)) else {
            return History::default();
        };
        History {
            // A gesture that is under way is a step once it ends, which undoing does first.
            can_undo: trial.can_undo() || self.gesture.is_some(),
            can_redo: trial.can_redo(),
            is_changed: !trial.changes().is_empty(),
        }
    }

    /// Takes the last step back, or does it again. A gesture that is under way is ended first: it
    /// is then the last one. The pieces that do not look the same, or none when there was no step.
    pub fn travel(&mut self, way: Way) -> Option<Vec<PieceKey>> {
        self.finish();
        let before = self.now.as_ref()?.looks.clone();
        let (trial, _) = self.trial()?;
        let is_done = match way {
            Way::Undo => trial.undo(),
            Way::Redo => trial.redo(),
        };
        if !is_done {
            return None;
        }
        self.look();
        let now = self.now.as_ref()?;
        Some(now.opened.places.changed(&before, &now.looks))
    }

    /// Puts one setting of some places back as the model says it, in one step.
    pub fn put_back(&mut self, targets: &[Target], setting: Setting) {
        self.in_one_step(|trial, now| trial.put_back(&now.opened.places, targets, setting));
    }

    /// Takes back every change, in one step.
    pub fn all_as_opened(&mut self) {
        self.in_one_step(|trial, _| trial.all_as_opened());
    }

    fn in_one_step(&mut self, change: impl FnOnce(&mut Trial, &Now)) {
        self.finish();
        let Some((trial, now)) = self.trial() else {
            return;
        };
        trial.begin();
        change(trial, now);
        self.finish();
        self.look();
    }

    /// What the settings are over these pieces. None without any.
    pub fn values(&self, pieces: &[PieceKey]) -> Option<Values> {
        let now = self.now.as_ref()?;
        let looks: Vec<(&Own, Look)> = pieces
            .iter()
            .map(|piece| (now.opened.own(*piece), now.looks.of(*piece)))
            .collect();
        let all = || looks.iter();
        Some(Values {
            tint: over(all().map(|(own, look)| (own.tint, look.tint)))?,
            roughness: over(all().map(|(own, look)| (own.roughness, look.roughness)))?,
            metallic: over(all().map(|(own, look)| (own.metallic, look.metallic)))?,
            is_hidden: all().all(|(_, look)| look.hidden),
        })
    }

    /// What a control says. It is on the model at the next [`Self::settle`]; what is done is one step
    /// of the trial, on the `targets` of its beginning.
    pub fn change(&mut self, change: Change, targets: impl FnOnce() -> Vec<Target>) {
        let (setting, is_done) = match change {
            Change::Going(setting) => (setting, false),
            Change::Done(setting) => (setting, true),
            Change::GivenUp => return self.give_up(),
        };
        let kind = setting.as_opened();
        if self.gesture.as_ref().is_some_and(|it| it.kind != kind) {
            self.finish();
        }
        match &mut self.gesture {
            Some(gesture) => gesture.said = Some(setting),
            None => {
                let targets = targets();
                if targets.is_empty() || self.trial().is_none() {
                    return;
                }
                self.gesture = Some(Gesture {
                    targets,
                    said: Some(setting),
                    kind,
                });
                if let Some((trial, _)) = self.trial() {
                    trial.begin();
                }
            }
        }
        if is_done {
            self.finish();
        }
    }

    /// Puts on the model what the hand said last. Once for each image, however often it speaks.
    pub fn settle(&mut self) {
        let Some(gesture) = &mut self.gesture else {
            return;
        };
        let Some(setting) = gesture.said.take() else {
            return;
        };
        let targets = mem::take(&mut gesture.targets);
        if let Some((trial, now)) = self.trial() {
            trial.set(&now.opened.places, &targets, setting);
        }
        if let Some(gesture) = &mut self.gesture {
            gesture.targets = targets;
        }
        self.look();
    }

    /// Hides some places, or shows their pieces again when all of them are hidden.
    pub fn turn(&mut self, targets: &[Target], pieces: &[PieceKey]) {
        self.in_one_step(|trial, now| {
            if pieces.iter().any(|piece| !now.looks.of(*piece).hidden) {
                trial.hide(&now.opened.places, targets, true);
            } else {
                show(trial, now, pieces);
            }
        });
    }

    /// Shows all that is hidden.
    pub fn show_all(&mut self) {
        self.in_one_step(|trial, now| {
            let hidden = hidden(trial.changes());
            trial.hide(&now.opened.places, &hidden, false);
        });
    }

    fn give_up(&mut self) {
        if self.gesture.take().is_some() {
            if let Some((trial, _)) = self.trial() {
                trial.give_up();
            }
            self.look();
        }
    }

    /// The one place where a gesture ends, whatever it was: there is one more step in the trial, if
    /// it changed something.
    pub fn finish(&mut self) {
        self.settle();
        self.gesture = None;
        if let Some((trial, _)) = self.trial() {
            trial.end();
        }
    }

    /// The trial of the model that is shown.
    fn trial(&mut self) -> Option<(&mut Trial, &Now)> {
        let now = self.now.as_ref()?;
        let trial = self.by_file.entry(now.file.clone()).or_default();
        Some((trial, now))
    }

    /// The model that is shown was changed.
    fn look(&mut self) {
        if let Some(now) = &self.now {
            self.changed.insert(now.file.clone());
        }
        self.see();
    }

    /// Finds what the model looks like from its changes.
    fn see(&mut self) {
        let Some(now) = &mut self.now else { return };
        let trial = self.by_file.get(&now.file);
        let Some(trial) = trial.filter(|trial| !trial.changes().is_empty()) else {
            now.looks = now.as_opened.clone();
            now.hidden = Arc::default();
            now.hidden_count = 0;
            return;
        };
        let looks = now.opened.places.looks(trial.changes());
        let (rows, count) = now.tree.hidden(|piece| looks.of(piece).hidden);
        now.looks = Arc::new(looks);
        now.hidden = Arc::new(rows);
        now.hidden_count = count;
    }
}

/// The places that are said to be hidden.
fn hidden(changes: &Changes) -> Vec<Target> {
    let hidden = changes.iter().filter(|(_, settings)| settings.hidden);
    hidden.map(|(target, _)| target.clone()).collect()
}

/// Shows these pieces, and nothing else: of what was hidden around them, the rest stays hidden.
fn show(trial: &mut Trial, now: &Now, pieces: &[PieceKey]) {
    let places = &now.opened.places;
    let rows = now.tree.places();
    let wanted: HashSet<PieceKey> = pieces.iter().copied().collect();
    let piece = |row: usize| now.tree.get(row).and_then(|part| part.piece);
    let is_wanted = |row: &usize| piece(*row).is_some_and(|it| wanted.contains(&it));
    let mut around = HashSet::new();
    let mut shown = Vec::new();
    for target in hidden(trial.changes()) {
        let inside = now.tree.inside(&target, &rows);
        if inside.iter().any(is_wanted) {
            around.extend(inside.into_iter().filter(|row| !is_wanted(row)));
            shown.push(target);
        }
    }
    trial.hide(places, &shown, false);
    let looks = places.looks(trial.changes());
    let left = around.into_iter().filter_map(|row| now.tree.get(row));
    let left = left.filter(|part| part.piece.is_some_and(|it| !looks.of(it).hidden));
    let left: Vec<Target> = left.map(|part| part.target.clone()).collect();
    trial.hide(places, &left, true);
}
