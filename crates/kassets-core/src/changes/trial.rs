//! What a hand does to the changes of a model, one gesture after the other.

use std::collections::{BTreeMap, HashSet, VecDeque};

use super::looks::Place;
use super::{Changes, Places, Setting, Settings, Target};

/// The gestures that can be undone.
const MOST_STEPS: usize = 1_000;

/// The places they have changed, all together: one gesture may change thousands.
const MOST_CHANGED: usize = 100_000;

/// What each place said before a gesture, and after it.
type Step = BTreeMap<Target, (Settings, Settings)>;

/// The changes of a model while they are made, and their history. It goes by names: it holds on
/// when the model is read again, with the [`Places`] of the new one.
#[derive(Clone, Debug, Default)]
pub struct Trial {
    changes: Changes,
    /// What each place touched by the gesture under way said before it.
    gesture: Option<BTreeMap<Target, Settings>>,
    done: VecDeque<Step>,
    undone: Vec<Step>,
}

impl Trial {
    /// Goes on from changes that were kept. Their history was not.
    pub fn new(changes: Changes) -> Self {
        Self {
            changes,
            ..Self::default()
        }
    }

    pub fn changes(&self) -> &Changes {
        &self.changes
    }

    /// Starts a gesture: all that is done until [`Self::end`] is one step. Without it, each call is
    /// a step of its own.
    pub fn begin(&mut self) {
        self.end();
        self.gesture = Some(BTreeMap::new());
    }

    /// A gesture that ends where it began is no step.
    pub fn end(&mut self) {
        let Some(before) = self.gesture.take() else {
            return;
        };
        let step = before.into_iter().filter_map(|(target, was)| {
            let is = self.changes.get(&target);
            (was != is).then_some((target, (was, is)))
        });
        let step: Step = step.collect();
        if step.is_empty() {
            return;
        }
        self.undone.clear();
        self.done.push_back(step);
        let mut changed: usize = self.done.iter().map(BTreeMap::len).sum();
        while self.done.len() > MOST_STEPS || (changed > MOST_CHANGED && self.done.len() > 1) {
            changed -= self.done.pop_front().map_or(0, |step| step.len());
        }
    }

    /// Gives up the gesture under way: all is as it was before [`Self::begin`], and nothing of it
    /// is in the history. What was undone before it can still be done again.
    pub fn give_up(&mut self) {
        for (target, was) in self.gesture.take().into_iter().flatten() {
            self.changes.put(target, was);
        }
    }

    /// Gives a setting to some places, and to all that is inside: what was said there of that
    /// setting goes away, so that what is touched is what changes. A material that is changed
    /// wherever it is also changes in the objects that said otherwise as a whole.
    ///
    /// What the model says already is no difference: nothing is kept that changes nothing. A place
    /// the model does not have is left alone.
    pub fn set(&mut self, places: &Places, targets: &[Target], setting: Setting) {
        self.in_one_step(|trial| trial.say(places, targets, &setting));
    }

    /// Puts one setting back as the model says it.
    pub fn put_back(&mut self, places: &Places, targets: &[Target], setting: Setting) {
        self.set(places, targets, setting.as_opened());
    }

    /// Hides objects or materials, or shows them again. What is inside keeps what it says: it is
    /// found again as it was, and stays hidden as long as something around it is. The whole model
    /// is never hidden.
    pub fn hide(&mut self, places: &Places, targets: &[Target], hidden: bool) {
        self.in_one_step(|trial| {
            for target in targets.iter().filter(|target| places.has(target)) {
                let settings = trial.changes.get(target);
                trial.put(target.clone(), Settings { hidden, ..settings });
            }
        });
    }

    /// Takes back every change, those that wait for their place included.
    pub fn all_as_opened(&mut self) {
        self.in_one_step(|trial| {
            let all: Vec<Target> = trial.changes.iter().map(|(it, _)| it.clone()).collect();
            for target in all {
                trial.put(target, Settings::default());
            }
        });
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// Takes back the last gesture. False when there is none.
    pub fn undo(&mut self) -> bool {
        self.end();
        let Some(step) = self.done.pop_back() else {
            return false;
        };
        for (target, (was, _)) in &step {
            self.changes.put(target.clone(), was.clone());
        }
        self.undone.push(step);
        true
    }

    /// Does again the last gesture taken back, as long as nothing else was changed since.
    pub fn redo(&mut self) -> bool {
        self.end();
        let Some(step) = self.undone.pop() else {
            return false;
        };
        for (target, (_, is)) in &step {
            self.changes.put(target.clone(), is.clone());
        }
        self.done.push_back(step);
        true
    }

    fn in_one_step(&mut self, change: impl FnOnce(&mut Self)) {
        let alone = self.gesture.is_none();
        if alone {
            self.begin();
        }
        change(self);
        if alone {
            self.end();
        }
    }

    /// The only way the changes are written during a gesture.
    fn put(&mut self, target: Target, settings: Settings) {
        let was = self.changes.get(&target);
        if was == settings {
            return;
        }
        if let Some(before) = &mut self.gesture {
            before.entry(target.clone()).or_insert(was);
        }
        self.changes.put(target, settings);
    }

    fn say(&mut self, places: &Places, targets: &[Target], setting: &Setting) {
        let found = targets.iter().filter_map(|it| Some((it, places.find(it)?)));
        let found: Vec<(&Target, Place)> = found.collect();
        let only: Vec<Place> = found.iter().map(|&(_, place)| place).collect();
        let cover = places.cover(&only);

        let said = self.changes.iter();
        let said = said.filter(|(_, settings)| settings.like(setting).is_some());
        let inside = said.filter(|(target, _)| {
            let place = places.find(target);
            place.is_some_and(|place| places.is_in(&cover, place))
        });
        let inside: Vec<(Target, Settings)> =
            inside.map(|(it, is)| (it.clone(), is.clone())).collect();
        for (target, settings) in inside {
            self.put(target, settings.without(setting));
        }

        let in_model = places.everywhere(|piece| places.plain(piece, setting) != *setting);
        let wanted = |place| {
            if places.is_so(&in_model, place) {
                setting.as_opened()
            } else {
                setting.clone()
            }
        };
        let looks = places.looks(&self.changes);
        let already = places.everywhere(|piece| places.is_seen(&looks, piece, setting));
        let mut written = HashSet::new();
        for &(target, place) in &found {
            if !places.is_so(&already, place) && written.insert(target) {
                let settings = self.changes.get(target).with(wanted(place));
                self.put(target.clone(), settings);
            }
        }
        if written.is_empty() {
            return;
        }

        // A material that an object still speaks for: said for that object alone.
        let looks = places.looks(&self.changes);
        for piece in places.pieces() {
            let touched = places.is_in(&cover, Place::MaterialOf(piece));
            if touched && !places.is_seen(&looks, piece, setting) {
                let target = places.target_of(piece);
                let settings = self.changes.get(&target).with(places.plain(piece, setting));
                self.put(target, settings);
            }
        }
    }
}
