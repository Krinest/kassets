//! What a hand does to the changes of a model, one gesture after the other.

use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};
use std::sync::Arc;

use super::layers::Stacks;
use super::looks::Place;
use super::{
    Appearance, Changes, Choices, Given, Layer, LayerChange, LayerId, Layers, Piece, PieceTried,
    Places, Setting, Settings, Target, TriedVariant, Whole,
};
use crate::by_hand::joining::joined;
use crate::zones::Steps;

/// The gestures that can be undone.
const MOST_STEPS: usize = 1_000;

/// The places they have changed, all together: one gesture may change thousands.
const MOST_CHANGED: usize = 100_000;

/// The bytes of a text that count as one of them.
const FOR_ONE: usize = 1_000;

/// What was said before a gesture, and after it, where it changed something.
#[derive(Clone, Debug, Default)]
struct Step {
    places: BTreeMap<Target, (Whole, Whole)>,
    choices: Option<(Choices, Choices)>,
    /// Of the pieces of an assembly, by their keys.
    placed: BTreeMap<String, (PieceTried, PieceTried)>,
    /// The text of the places given by hand: it is no change, and only its history is here.
    text: Option<Texts>,
}

/// The text of the places before a gesture, and after it.
#[derive(Clone, Debug)]
struct Texts {
    was: Arc<str>,
    is: Arc<str>,
    /// How many [joins](Trial::join) were made before it.
    after: usize,
}

/// What another tool wrote in the file of the places while they were not saved. It is no step.
#[derive(Clone, Debug)]
struct Join {
    base: Arc<str>,
    disk: Arc<str>,
    /// The pieces that both had changed, and that a person kept as they were here.
    kept: Vec<String>,
}

impl Step {
    fn is_empty(&self) -> bool {
        self.places.is_empty()
            && self.choices.is_none()
            && self.placed.is_empty()
            && self.text.is_none()
    }

    /// What it holds.
    fn len(&self) -> usize {
        let choices = self.choices.iter().map(|(was, is)| was.len() + is.len());
        let placed = self.placed.values().map(|(was, is)| was.len() + is.len());
        let text = self.text.iter().map(|text| text.is.len() / FOR_ONE);
        self.places.len() + choices.chain(placed).chain(text).sum::<usize>()
    }
}

/// What was said before the gesture under way, of what it touched.
#[derive(Clone, Debug, Default)]
struct Gesture {
    places: BTreeMap<Target, Whole>,
    choices: Option<Choices>,
    placed: BTreeMap<String, PieceTried>,
}

/// The changes of a model while they are made, and their history. It goes by names: it holds on
/// when the model is read again, with the [`Places`] of the new one.
#[derive(Clone, Debug, Default)]
pub struct Trial {
    pub(super) changes: Changes,
    gesture: Option<Gesture>,
    done: VecDeque<Step>,
    undone: Vec<Step>,
    /// The next gesture on the text is another one than the last step, even when it goes on: that one is back
    /// where it began, and is no step, or it kept what was tried on a piece.
    is_text_apart: bool,
    /// The text of the places that the steps lead to, once one has it.
    text: Option<Arc<str>>,
    /// See [`Self::over`].
    over: Option<Arc<str>>,
    /// In their order. The steps keep the texts that they had, and these are put on what a step gives.
    joins: Vec<Join>,
    /// The highest number a layer has had.
    last_layer: u64,
}

/// The highest number of the layers of these changes.
pub(super) fn highest_layer(changes: &Changes) -> u64 {
    let numbers = changes.layered().flat_map(|(_, layers)| {
        let own = layers.list.iter().map(|layer| layer.id);
        own.chain(layers.without.iter().copied())
    });
    numbers.map(LayerId::get).max().unwrap_or(0)
}

impl Trial {
    /// Goes on from changes that were kept. Their history was not.
    pub fn new(changes: Changes) -> Self {
        Self {
            last_layer: highest_layer(&changes),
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
        self.gesture = Some(Gesture::default());
    }

    /// A gesture that ends where it began is no step.
    pub fn end(&mut self) {
        let Some(before) = self.gesture.take() else {
            return;
        };
        let places = before.places.into_iter().filter_map(|(target, was)| {
            let is = self.changes.whole(&target);
            (was != is).then_some((target, (was, is)))
        });
        let is = &self.changes.choices;
        let choices = before.choices.filter(|was| was != is);
        let placed = before.placed.into_iter().filter_map(|(key, was)| {
            let is = self.changes.placed.get(&key).cloned().unwrap_or_default();
            (was != is).then_some((key, (was, is)))
        });
        let step = Step {
            places: places.collect(),
            choices: choices.map(|was| (was, is.clone())),
            placed: placed.collect(),
            text: None,
        };
        if !step.is_empty() {
            self.push(step);
        }
    }

    fn push(&mut self, step: Step) {
        self.undone.clear();
        self.done.push_back(step);
        let mut changed: usize = self.done.iter().map(Step::len).sum();
        while self.done.len() > MOST_STEPS || (changed > MOST_CHANGED && self.done.len() > 1) {
            changed -= self.done.pop_front().map_or(0, |step| step.len());
        }
        self.forget_joins();
    }

    /// Forgets what was joined before all the steps that are left: each one holds two whole texts.
    fn forget_joins(&mut self) {
        let steps = self.done.iter().chain(&self.undone);
        let first = steps.filter_map(|step| Some(step.text.as_ref()?.after));
        let count = first.min().unwrap_or(self.joins.len());
        self.joins.drain(..count);
        for step in self.done.iter_mut().chain(&mut self.undone) {
            if let Some(text) = &mut step.text {
                text.after -= count;
            }
        }
    }

    /// Gives up the gesture under way: all is as it was before [`Self::begin`], and nothing of it
    /// is in the history. What was undone before it can still be done again.
    pub fn give_up(&mut self) {
        let Some(before) = self.gesture.take() else {
            return;
        };
        for (target, was) in before.places {
            self.changes.put_whole(target, was);
        }
        if let Some(was) = before.choices {
            self.changes.choices = was;
        }
        for (key, was) in before.placed {
            self.changes.put_placed(&key, was);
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

    /// Gives a setting of the script a value, or none for the script to say it. `order` is the names
    /// of all of them, as the script gives them: they are written in that order. The value is taken
    /// as it is: whether it is in the limits, or the one of the script, is not known here.
    pub fn choose(&mut self, name: &str, value: Option<Given>, order: &[&str]) {
        let mut choices = self.changes.choices.clone();
        choices.put(name, value, order);
        self.in_one_step(|trial| trial.put_choices(choices));
    }

    /// The same for one piece of an assembly, by its key: with none, the assembly says the value. Of no
    /// effect on one more piece than [there is room for](Changes::has_room_for).
    pub fn choose_placed(&mut self, key: &str, name: &str, value: Option<Given>, order: &[&str]) {
        if !self.changes.has_room_for(key) {
            return;
        }
        let mut tried = self.changes.placed.get(key).cloned().unwrap_or_default();
        tried.settings.put(name, value, order);
        self.in_one_step(|trial| trial.put_placed(key, tried));
    }

    /// Tries another variant on a piece, or none, or leaves the one that the assembly gave. What is tried
    /// on its settings stays. Of no effect where [`Self::choose_placed`] has none.
    pub fn wear_placed(&mut self, key: &str, variant: TriedVariant) {
        if !self.changes.has_room_for(key) {
            return;
        }
        let mut tried = self.changes.placed.get(key).cloned().unwrap_or_default();
        tried.variant = variant;
        self.in_one_step(|trial| trial.put_placed(key, tried));
    }

    /// Takes away all that is tried on a piece, there or not: it is as the assembly placed it.
    pub fn leave_placed(&mut self, key: &str) {
        self.in_one_step(|trial| trial.put_placed(key, PieceTried::default()));
    }

    /// What is tried on a piece comes from another trial, or goes to one when nothing is given. It is no
    /// gesture, and those that were on this piece are forgotten: they would bring it back here.
    pub fn bring_placed(&mut self, key: &str, tried: PieceTried) {
        self.end();
        self.changes.put_placed(key, tried);
        for step in self.done.iter_mut().chain(&mut self.undone) {
            step.placed.remove(key);
        }
        self.done.retain(|step| !step.is_empty());
        self.undone.retain(|step| !step.is_empty());
    }

    /// Puts one setting back as the model says it.
    pub fn put_back(&mut self, places: &Places, targets: &[Target], setting: Setting) {
        self.set(places, targets, setting.as_opened());
    }

    /// Gives some places, and all that is inside, the look of another part: its settings and its layers
    /// take the place of all that is there, but for what is hidden. It is a copy: nothing leads back to
    /// where it comes from.
    pub fn dress(&mut self, places: &Places, targets: &[Target], look: &Appearance) {
        self.in_one_step(|trial| {
            for setting in look.to_set() {
                trial.say(places, targets, &setting);
            }
            trial.put_stack(places, targets, look.layers());
        });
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

    /// Makes a zone, changes what makes it, or takes it away with all that is set on it: see
    /// [`Changes::put_zone`]. The model has to be given its zones again after.
    pub fn put_zone(&mut self, zone: Target, steps: Option<Steps>) {
        let whole = self.changes.with_steps(&zone, steps);
        self.in_one_step(|trial| trial.put_whole(zone, whole));
    }

    /// Gives a zone another name, with all that is set on it. It stays where it is among those of its object.
    /// The model has to be given its zones again after.
    pub fn rename_zone(&mut self, zone: &Target, name: &str) {
        let Target::Zone {
            object,
            zone: before,
        } = zone
        else {
            return;
        };
        let whole = self.changes.whole(zone);
        if whole.zone.is_none() || before == name {
            return;
        }
        let renamed = Target::Zone {
            object: object.clone(),
            zone: name.to_owned(),
        };
        self.in_one_step(|trial| {
            trial.put_whole(zone.clone(), Whole::default());
            trial.put_whole(renamed, whole);
        });
    }

    /// Puts a new layer on some places, over those they have and under those of the more precise
    /// ones. It says nothing yet. None when the model has none of these places, or when one of them
    /// has as many layers as it can.
    ///
    /// A layer put on several places is one layer: it is changed on all of them at once, or on some.
    pub fn add_layer(
        &mut self,
        places: &Places,
        targets: &[Target],
        name: &str,
    ) -> Option<LayerId> {
        let found = targets.iter();
        let found = found.filter_map(|it| Some((it, places.find(it)?)));
        let found: BTreeMap<&Target, Place> = found.collect();
        let all: Vec<Place> = found.values().copied().collect();
        let cover = places.cover(&all);
        // One that is inside another has the layer already.
        let widest = found.into_iter();
        let widest = widest.filter(|&(_, place)| !places.is_in_a_wider(&cover, place));
        let widest: Vec<&Target> = widest.map(|(target, _)| target).collect();
        if widest.is_empty() || widest.iter().any(|it| self.changes.layers(it).is_full()) {
            return None;
        }
        let id = LayerId::new(self.last_layer.checked_add(1)?)?;
        self.last_layer = id.get();
        self.in_one_step(|trial| {
            for target in widest {
                let mut layers = trial.changes.layers(target);
                layers.list.push(Layer::new(id, name));
                trial.put_layers(target.clone(), layers);
            }
        });
        Some(id)
    }

    /// Changes a layer on some places and on all that is inside, and nowhere else. Where it is not,
    /// nothing changes.
    pub fn change_layer(
        &mut self,
        places: &Places,
        targets: &[Target],
        id: LayerId,
        change: &LayerChange,
    ) {
        self.relayer(places, targets, |stack| {
            if let Some(layer) = stack.iter_mut().find(|layer| layer.id == id) {
                change.put_on(layer);
            }
        });
    }

    /// Puts a layer just over another one, or under all of them, on some places and on all that is
    /// inside. Where one of the two is not, nothing changes.
    pub fn move_layer(
        &mut self,
        places: &Places,
        targets: &[Target],
        id: LayerId,
        over: Option<LayerId>,
    ) {
        let rank = |stack: &[Layer], id| stack.iter().position(|layer| layer.id == id);
        self.relayer(places, targets, |stack| {
            let is_there = over.is_none_or(|over| over != id && rank(stack, over).is_some());
            if let (true, Some(from)) = (is_there, rank(stack, id)) {
                let layer = stack.remove(from);
                let under = over.and_then(|over| rank(stack, over));
                stack.insert(under.map_or(0, |under| under + 1), layer);
            }
        });
    }

    /// Takes a layer away from some places and from all that is inside. Once no piece has it any
    /// more, nothing is left of it, except on the places that wait.
    pub fn remove_layer(&mut self, places: &Places, targets: &[Target], id: LayerId) {
        self.in_one_step(|trial| {
            trial.relayer(places, targets, |stack| {
                stack.retain(|layer| layer.id != id)
            });
            trial.forget_layer(places, id);
        });
    }

    /// A layer has one name, wherever it is.
    pub fn rename_layer(&mut self, id: LayerId, name: &str) {
        self.in_one_step(|trial| {
            for (target, mut layers) in trial.layered_with(id) {
                for layer in layers.list.iter_mut().filter(|layer| layer.id == id) {
                    layer.name = name.into();
                }
                trial.put_layers(target, layers);
            }
        });
    }

    /// Takes back every change, those that wait for their place included.
    pub fn all_as_opened(&mut self) {
        self.all_as(&Changes::default());
    }

    /// The changes are those that were kept, in place of all that was done since.
    pub fn all_as(&mut self, kept: &Changes) {
        // A layer that comes back is not taken for a new one.
        self.last_layer = self.last_layer.max(highest_layer(kept));
        self.in_one_step(|trial| {
            let all = trial.changes.iter().chain(kept.iter());
            let all: Vec<Target> = all.map(|(target, _)| target.clone()).collect();
            for target in all {
                let whole = kept.whole(&target);
                trial.put_whole(target, whole);
            }
            trial.put_choices(kept.choices.clone());
            trial.put_all_placed(&kept.placed);
        });
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// Notes a gesture on the text of the places given by hand, which was `was` and is `is`: a step of its
    /// own, or more of the last one when it `goes_on`: back where it began, that one is no step. Whoever has
    /// the text puts it there.
    pub fn place(&mut self, was: &Arc<str>, is: &Arc<str>, goes_on: bool) {
        self.end();
        self.follow_text(was);
        let is_apart = std::mem::take(&mut self.is_text_apart);
        let goes_on = goes_on && !is_apart;
        let after = self.joins.len();
        let last = self.done.back_mut().and_then(|step| step.text.as_mut());
        // What another tool wrote since the last time is not one step with the gesture.
        if let Some(last) = last.filter(|it| goes_on && it.after == after && it.is == *was) {
            last.is = is.clone();
            self.is_text_apart = last.was == last.is;
            if self.is_text_apart {
                self.done.pop_back();
            }
            self.undone.clear();
        } else if was != is {
            self.push(Step {
                text: Some(Texts {
                    was: was.clone(),
                    is: is.clone(),
                    after,
                }),
                ..Step::default()
            });
        }
        self.text = Some(is.clone());
    }

    /// What is tried on a piece is kept in that text, which was `was` and is `is`: nothing is tried on it any
    /// more, and both are one step.
    pub fn keep_placed(&mut self, key: &str, was: &Arc<str>, is: &Arc<str>) {
        self.end();
        self.follow_text(was);
        self.is_text_apart = true;
        let tried = self.changes.placed.remove(key).unwrap_or_default();
        self.push(Step {
            placed: BTreeMap::from([(key.to_owned(), (tried, PieceTried::default()))]),
            text: (was != is).then(|| Texts {
                was: was.clone(),
                is: is.clone(),
                after: self.joins.len(),
            }),
            ..Step::default()
        });
        self.text = Some(is.clone());
    }

    /// Notes that another tool wrote `disk` over `base` while the text was `was`, and that `now` has what both
    /// did. It is no step: what those of before give back has from now on what that tool did too. `kept` are the
    /// pieces that both had changed, for which a person chose what was here.
    pub fn join(
        &mut self,
        [was, now]: [&Arc<str>; 2],
        [base, disk]: [&Arc<str>; 2],
        kept: &[String],
    ) {
        self.follow_text(was);
        self.text = Some(now.clone());
        let count = self.joins.len();
        let steps = self.done.iter().chain(&self.undone);
        let last = steps.filter_map(|step| Some(step.text.as_ref()?.after));
        let Some(last) = last.max() else {
            self.joins.clear();
            return;
        };
        let before = self.joins.last_mut();
        // A tool that writes again and again after one gesture is joined once.
        match before.filter(|join| last < count && join.disk == *base) {
            Some(join) => {
                join.disk = disk.clone();
                join.kept.extend_from_slice(kept);
            }
            None => self.joins.push(Join {
                base: base.clone(),
                disk: disk.clone(),
                kept: kept.to_vec(),
            }),
        }
    }

    /// The text of the places that the steps lead to. None as long as none has it.
    pub fn text(&self) -> Option<&Arc<str>> {
        self.text.as_ref()
    }

    /// The file that the text of the last step that was taken is over, when it is an older one: that step and
    /// another tool changed the same piece, and which one stays is to be asked.
    pub fn over(&self) -> Option<&Arc<str>> {
        self.over.as_ref()
    }

    /// A step gives this text back, which had `after` joins before it: the others are put on it.
    fn give(&mut self, text: &Arc<str>, after: usize) {
        let mut text = text.clone();
        self.over = None;
        for rank in after..self.joins.len() {
            let Join { base, disk, kept } = &self.joins[rank];
            let both = joined(base, &text, disk);
            if let Some(both) = both.filter(|it| it.both.iter().all(|key| kept.contains(key))) {
                text = both.mine.into();
                continue;
            }
            // It is as before this join, which is to be made again.
            self.over = Some(base.clone());
            self.joins.truncate(rank);
            for step in self.done.iter_mut().chain(&mut self.undone) {
                if let Some(text) = &mut step.text {
                    text.after = text.after.min(rank);
                }
            }
            break;
        }
        self.text = Some(text);
    }

    /// The text that the next undo gives back, or that the next redo does, without what [was
    /// joined](Self::join) since.
    pub fn text_after(&self, is_undo: bool) -> Option<&Arc<str>> {
        let step = if is_undo {
            self.done.back()
        } else {
            self.undone.last()
        };
        let text = step?.text.as_ref()?;
        Some(if is_undo { &text.was } else { &text.is })
    }

    /// The text of the places is this one now, whatever made it so: when the steps do not lead to it, those that
    /// have a text are forgotten, as they would bring back what another one replaced.
    pub fn follow_text(&mut self, now: &Arc<str>) {
        if self.text.as_ref() == Some(now) {
            return;
        }
        self.done.retain(|step| step.text.is_none());
        self.undone.retain(|step| step.text.is_none());
        self.joins.clear();
        self.text = Some(now.clone());
    }

    /// The text that the steps lead to is written in other words, with the same places: a file that says nothing for
    /// one that is not there. Unlike [`Self::follow_text`], no step is forgotten.
    pub fn written_as(&mut self, now: &Arc<str>) {
        self.text = Some(now.clone());
    }

    /// Takes back the last gesture. False when there is none.
    pub fn undo(&mut self) -> bool {
        self.end();
        let Some(step) = self.done.pop_back() else {
            return false;
        };
        for (target, (was, _)) in &step.places {
            self.changes.put_whole(target.clone(), was.clone());
        }
        if let Some((was, _)) = &step.choices {
            self.changes.choices = was.clone();
        }
        for (key, (was, _)) in &step.placed {
            self.changes.put_placed(key, was.clone());
        }
        let text = step.text.clone();
        self.undone.push(step);
        if let Some(text) = text {
            self.give(&text.was, text.after);
        }
        true
    }

    /// Does again the last gesture taken back, as long as nothing else was changed since.
    pub fn redo(&mut self) -> bool {
        self.end();
        let Some(step) = self.undone.pop() else {
            return false;
        };
        for (target, (_, is)) in &step.places {
            self.changes.put_whole(target.clone(), is.clone());
        }
        if let Some((_, is)) = &step.choices {
            self.changes.choices = is.clone();
        }
        for (key, (_, is)) in &step.placed {
            self.changes.put_placed(key, is.clone());
        }
        let text = step.text.clone();
        self.done.push_back(step);
        if let Some(text) = text {
            self.give(&text.is, text.after);
        }
        true
    }

    pub(super) fn in_one_step(&mut self, change: impl FnOnce(&mut Self)) {
        let alone = self.gesture.is_none();
        if alone {
            self.begin();
        }
        change(self);
        if alone {
            self.end();
        }
    }

    fn put(&mut self, target: Target, settings: Settings) {
        let mut whole = self.changes.whole(&target);
        whole.settings = settings;
        self.put_whole(target, whole);
    }

    fn put_layers(&mut self, target: Target, layers: Layers) {
        let mut whole = self.changes.whole(&target);
        whole.layers = layers;
        self.put_whole(target, whole);
    }

    /// The only way the settings of the script are written during a gesture.
    fn put_choices(&mut self, choices: Choices) {
        if self.changes.choices == choices {
            return;
        }
        let was = std::mem::replace(&mut self.changes.choices, choices);
        if let Some(before) = &mut self.gesture {
            before.choices.get_or_insert(was);
        }
    }

    /// The only way what is tried on a piece is written during a gesture.
    fn put_placed(&mut self, key: &str, tried: PieceTried) {
        let was = self.changes.placed.get(key).cloned().unwrap_or_default();
        if was == tried {
            return;
        }
        if let Some(before) = &mut self.gesture {
            before.placed.entry(key.to_owned()).or_insert(was);
        }
        self.changes.put_placed(key, tried);
    }

    /// The same for all of them: nothing is tried on the others any more.
    pub(super) fn put_all_placed(&mut self, all: &BTreeMap<String, PieceTried>) {
        let gone = self
            .changes
            .placed
            .keys()
            .filter(|key| !all.contains_key(*key));
        for key in gone.cloned().collect::<Vec<_>>() {
            self.put_placed(&key, PieceTried::default());
        }
        for (key, tried) in all {
            self.put_placed(key, tried.clone());
        }
    }

    /// The only way the changes are written during a gesture.
    pub(super) fn put_whole(&mut self, target: Target, whole: Whole) {
        let was = self.changes.whole(&target);
        if was == whole {
            return;
        }
        if let Some(before) = &mut self.gesture {
            before.places.entry(target.clone()).or_insert(was);
        }
        self.changes.put_whole(target, whole);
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
        let looks = places.looks_under_layers(&self.changes);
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
        let looks = places.looks_under_layers(&self.changes);
        for piece in places.pieces() {
            let touched = places.is_in(&cover, Place::MaterialOf(piece));
            if touched && !places.is_seen(&looks, piece, setting) {
                let target = places.target_of(piece);
                let settings = self.changes.get(&target).with(places.plain(piece, setting));
                self.put(target, settings);
            }
        }
    }

    /// Changes the layers of all that some places hold, by their whole stack, and of nothing else.
    /// Each place is made to say what gives the new stack, from the widest to the most precise. A
    /// piece that is not as it should then says it for itself.
    fn relayer(&mut self, places: &Places, targets: &[Target], change: impl Fn(&mut Vec<Layer>)) {
        let found = targets.iter();
        let found = found.filter_map(|it| Some((it, places.find(it)?)));
        let mut inside: BTreeMap<&Target, Place> = found.collect();
        let chosen: Vec<Place> = inside.values().copied().collect();
        let cover = places.cover(&chosen);
        let is_touched = |place| places.is_in(&cover, place);
        // A place is touched too when all its pieces are: a material worn by one object only, when
        // that object is.
        let touched = places.everywhere(|piece| is_touched(Place::MaterialOf(piece)));
        for (target, _) in self.changes.layered() {
            let Some(place) = places.find(target) else {
                continue;
            };
            let is_whole =
                || places.is_so(&touched, place) && !places.materials_in(place).is_empty();
            if is_touched(place) || is_whole() {
                inside.insert(target, place);
            }
        }

        let said = places.layers(&self.changes);
        let mut to_say = said.clone();
        for place in inside.values() {
            to_say.entry(*place).or_default();
        }
        let mut before = Stacks::new(places, said);
        let mut now = Stacks::new(places, to_say);
        let mut written: Vec<(Target, Layers)> = Vec::new();
        for (target, place) in inside {
            let materials = places.materials_in(place);
            let mut materials: Vec<Option<Place>> = materials.into_iter().map(Some).collect();
            if materials.is_empty() {
                materials.push(None);
            }
            let cases = materials.into_iter().map(|material| {
                let mut wanted = before.through(place, material).to_vec();
                change(&mut wanted);
                (now.under(place, material), wanted)
            });
            // Its materials may be under different layers: what the neediest has to say may be
            // right for the others too. If it is not, it is for the pieces to say.
            let Some(mut says) = Layers::for_all(&cases.collect::<Vec<_>>()) else {
                continue;
            };
            if let Some(was) = before.said(place) {
                says.list.extend_from_slice(was.left_out());
            }
            written.push((target.clone(), says.clone()));
            now.say(place, says);
        }
        for piece in places.pieces() {
            let place = Place::MaterialOf(piece);
            if !is_touched(place) {
                continue;
            }
            let mut wanted = before.of(piece).to_vec();
            change(&mut wanted);
            if now.of(piece)[..] != wanted[..] {
                let under = now.under(place, Some(Place::Material(piece.material)));
                written.push((places.target_of(piece), Layers::between(&under, &wanted)));
            }
        }
        self.in_one_step(|trial| {
            for (target, layers) in written {
                trial.put_layers(target, layers);
            }
        });
    }

    /// Puts these layers in place of all those that some places have. They are new ones, unless those
    /// that are there say the same.
    fn put_stack(&mut self, places: &Places, targets: &[Target], layers: &[Layer]) {
        let found: Vec<Place> = targets.iter().filter_map(|it| places.find(it)).collect();
        let cover = places.cover(&found);
        let touched = places.pieces();
        let touched = touched.filter(|&it| places.is_in(&cover, Place::MaterialOf(it)));
        let touched: Vec<Piece> = touched.collect();
        let looks = places.looks(&self.changes);
        let is_there = |piece: &Piece| {
            let has = looks.layers(*piece);
            let mut both = has.iter().zip(layers);
            has.len() == layers.len()
                && both.all(|(has, wanted)| {
                    let id = wanted.id;
                    Layer { id, ..has.clone() } == *wanted
                })
        };
        if touched.iter().all(is_there) {
            return;
        }
        let gone = touched.iter().flat_map(|piece| looks.layers(*piece));
        let gone: BTreeSet<LayerId> = gone.map(|layer| layer.id).collect();
        let mut wanted = Vec::with_capacity(layers.len());
        for layer in layers {
            let id = self.last_layer.checked_add(1).and_then(LayerId::new);
            let Some(id) = id else { return };
            self.last_layer = id.get();
            wanted.push(Layer {
                id,
                ..layer.clone()
            });
        }
        self.relayer(places, targets, |stack| stack.clone_from(&wanted));
        for id in gone {
            self.forget_layer(places, id);
        }
    }

    /// Takes away what is still said of a layer that no piece has any more.
    fn forget_layer(&mut self, places: &Places, id: LayerId) {
        let looks = places.looks(&self.changes);
        let has = |piece| looks.layers(piece).iter().any(|layer| layer.id == id);
        if places.pieces().any(has) {
            return;
        }
        let all = self.layered_with(id);
        let waits = all
            .iter()
            .any(|(it, layers)| layers.has(id) && !places.has(it));
        for (target, mut layers) in all {
            if places.has(&target) {
                layers.list.retain(|layer| layer.id != id);
            }
            if !waits {
                layers.without.remove(&id);
            }
            self.put_layers(target, layers);
        }
    }

    /// The places that say something of a layer, those that wait included.
    fn layered_with(&self, id: LayerId) -> Vec<(Target, Layers)> {
        let all = self.changes.layered();
        let with = all.filter(|(_, layers)| layers.has(id) || layers.without.contains(&id));
        with.map(|(target, layers)| (target.clone(), layers.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_joined_leaves_with_the_steps_of_before_it() {
        let text = |what: &str, at: usize| Arc::<str>::from(format!("# {what} {at}\n"));
        let mut trial = Trial::default();
        for at in 0..MOST_STEPS + 10 {
            let moved = text("moved", at);
            trial.place(&text("joined", at), &moved, false);
            let files = [&text("disk", at), &text("disk", at + 1)];
            trial.join([&moved, &text("joined", at + 1)], files, &[]);
        }
        assert_eq!(
            (trial.done.len(), trial.joins.len()),
            (MOST_STEPS, MOST_STEPS)
        );
        let after = trial
            .done
            .iter()
            .map(|step| step.text.as_ref().unwrap().after);
        assert!(after.eq(0..MOST_STEPS));
    }

    #[test]
    fn a_text_that_says_nothing_in_other_words_keeps_the_steps() {
        let [none, nothing, moved]: [Arc<str>; 3] =
            ["", "version = 1\n", "version = 1\n# moved\n"].map(Arc::from);
        let mut trial = Trial::default();
        trial.place(&none, &moved, false);
        assert!(trial.undo());
        assert_eq!(trial.text(), Some(&none));
        // What the window writes where a file is there.
        trial.written_as(&nothing);
        assert_eq!(trial.text(), Some(&nothing));
        // The next gesture starts from the same text, and what was taken back can still be done again.
        assert!(trial.redo());
        assert_eq!(trial.text(), Some(&moved));
    }
}
