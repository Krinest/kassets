//! What was set on a part that is not in the model any more, given to one that is.

use std::collections::{BTreeMap, BTreeSet};

use super::layers::MOST_HELD;
use super::{Changes, Choices, Layer, LayerId, Layers, Places, Settings, Target, Trial, Whole};

/// A part that is gone, and the one that takes what was set on it.
///
/// **What it held follows**, where the new one holds the same. And when what held the part is gone
/// too, and the end of the two paths is the same, it is what held it that has another name: all
/// that was inside follows in the same way. So one part given is enough for an object whose root
/// was renamed.
#[derive(Clone, Copy)]
pub struct Giving<'a> {
    places: &'a Places,
    from: &'a Target,
    to: &'a Target,
}

impl<'a> Giving<'a> {
    /// None unless the first is not in the model, the second is, and both are an object, a material
    /// or the material of an object.
    pub fn new(places: &'a Places, from: &'a Target, to: &'a Target) -> Option<Self> {
        let is_like = matches!(
            (from, to),
            (Target::Object(_), Target::Object(_))
                | (Target::Material(_), Target::Material(_))
                | (Target::MaterialOf { .. }, Target::MaterialOf { .. })
        );
        let is_right = is_like && !places.has(from) && places.has(to);
        is_right.then_some(Self { places, from, to })
    }

    /// The new names of a place, from its object and its material. None when they stay.
    pub(super) fn names(
        &self,
        object: Option<&str>,
        material: Option<&str>,
    ) -> Option<(Option<String>, Option<String>)> {
        let owned = |name: Option<&str>| name.map(str::to_owned);
        match (self.from, self.to) {
            (Target::Object(from), Target::Object(to)) => {
                let object = self.object(from, to, object?)?;
                Some((Some(object), owned(material)))
            }
            (Target::Material(from), Target::Material(to)) => {
                (material? == from).then(|| (owned(object), Some(to.clone())))
            }
            _ => {
                let (new_object, new_material) = self.to.names();
                let is_it = (object, material) == self.from.names();
                is_it.then(|| (owned(new_object), owned(new_material)))
            }
        }
    }

    pub(super) fn target(&self, target: &Target) -> Option<Target> {
        let (object, material) = target.names();
        let (object, material) = self.names(object, material)?;
        if let Target::Zone { zone, .. } = target {
            let zone = zone.clone();
            return object.map(|object| Target::Zone { object, zone });
        }
        Target::of_names(object, material)
    }

    /// The new key of a piece of an assembly. None when it stays.
    pub(super) fn key(&self, key: &str) -> Option<String> {
        self.names(Some(key), None)?.0
    }

    fn object(&self, from: &str, to: &str, path: &str) -> Option<String> {
        if path == from {
            return Some(to.to_owned());
        }
        let (from, to) = holders(self.places, from, to);
        let inside = path.strip_prefix(from)?.strip_prefix('/')?;
        let new = match to {
            "" => inside.to_owned(),
            to => format!("{to}/{inside}"),
        };
        self.places.object(&new).is_some().then_some(new)
    }
}

/// The highest parts of two paths that are one and the other name of the same thing: without the
/// steps they both end with, as long as what is left of the first is not in the model. The second
/// is empty for the root of the model.
pub(super) fn holders<'a>(places: &Places, from: &'a str, to: &'a str) -> (&'a str, &'a str) {
    let gone = places.first_gone(from).map_or(from.len(), str::len);
    let (mut from, mut to) = (from, to);
    while let Some((holder, last)) = from.rsplit_once('/') {
        let (new_holder, new_last) = to.rsplit_once('/').unwrap_or(("", to));
        if last != new_last || holder.len() < gone || to.is_empty() {
            break;
        }
        (from, to) = (holder, new_holder);
    }
    (from, to)
}

impl Changes {
    /// The same changes, once a part is given to another one.
    ///
    /// What the other part says already stays, and the rest is added. What could not be added,
    /// since both say it, stays where it was: it still waits, and [`lost`](super::lost()) still tells
    /// it. The layers that are given go under those that are there.
    pub fn given(&self, giving: &Giving) -> Self {
        let mut changes = self.clone();
        changes.give(giving);
        changes
    }

    /// Gives the layers that stay where they were.
    pub(super) fn give(&mut self, giving: &Giving) -> BTreeSet<(Target, LayerId)> {
        let mut stay = BTreeSet::new();
        let moves = self.by_target.keys();
        let moves = moves.filter_map(|from| Some((from.clone(), giving.target(from)?)));
        for (from, to) in moves.collect::<Vec<_>>() {
            let given = self.by_target.remove(&from).unwrap_or_default();
            let mut there = self.by_target.remove(&to).unwrap_or_default();
            if there.zone.is_some() {
                // Two zones of one name are two: what is set on one means nothing on the other.
                let layers = given.layers.list.iter();
                stay.extend(layers.map(|layer| (from.clone(), layer.id)));
                self.put_whole(to, there);
                self.put_whole(from, given);
                continue;
            }
            there.zone = given.zone;
            let rest = Whole {
                settings: there.settings.take(given.settings),
                layers: there.layers.take(given.layers),
                zone: None,
            };
            let layers = rest.layers.list.iter();
            stay.extend(layers.map(|layer| (from.clone(), layer.id)));
            self.put_whole(to, there);
            self.put_whole(from, rest);
        }
        let moves = self.placed.keys();
        let moves = moves.filter_map(|from| Some((from.clone(), giving.key(from)?)));
        for (from, to) in moves.collect::<Vec<_>>() {
            let given = self.placed.remove(&from).unwrap_or_default();
            let there = self.placed.entry(to).or_default();
            let mut rest = Choices::default();
            for (name, value) in given.iter() {
                if there.get(name).is_none() {
                    there.put(name, Some(value.clone()), &[]);
                }
                if there.get(name) != Some(value) {
                    rest.put(name, Some(value.clone()), &[]);
                }
            }
            self.put_placed(&from, rest);
        }
        stay
    }
}

impl Settings {
    /// Adds what is not said here, and gives back what is said otherwise.
    fn take(&mut self, given: Self) -> Self {
        fn one<T: PartialEq>(there: &mut Option<T>, given: Option<T>) -> Option<T> {
            if there.is_none() {
                *there = given;
                return None;
            }
            given.filter(|given| there.as_ref() != Some(given))
        }
        self.hidden |= given.hidden;
        Self {
            texture: one(&mut self.texture, given.texture),
            pattern: one(&mut self.pattern, given.pattern),
            tint: one(&mut self.tint, given.tint),
            roughness: one(&mut self.roughness, given.roughness),
            metallic: one(&mut self.metallic, given.metallic),
            hidden: false,
        }
    }
}

impl Layers {
    /// The same for the layers.
    fn take(&mut self, given: Self) -> Self {
        let there: BTreeMap<LayerId, &Layer> =
            self.list.iter().map(|layer| (layer.id, layer)).collect();
        let is_said = |id: &LayerId| there.contains_key(id) || self.without.contains(id);
        let (mut rest, mut new): (Vec<Layer>, Vec<Layer>) =
            given.list.into_iter().partition(|it| is_said(&it.id));
        rest.retain(|layer| there.get(&layer.id) != Some(&layer));
        let (said, without): (BTreeSet<LayerId>, BTreeSet<LayerId>) = given
            .without
            .into_iter()
            .partition(|id| there.contains_key(id));
        // Those that are there would not all be looked at any more.
        if new.len() + self.list.len() > MOST_HELD {
            rest.append(&mut new);
        }
        new.append(&mut self.list);
        self.list = new;
        self.without.extend(without);
        Self {
            list: rest,
            without: said,
        }
    }
}

impl Trial {
    /// Gives a part to another one, as one gesture: see [`Changes::given`].
    pub fn give_part(&mut self, giving: &Giving) {
        let mut now = self.changes.given(giving);
        self.in_one_step(|trial| {
            let before: Vec<Target> = trial.changes.by_target.keys().cloned().collect();
            for target in before {
                let whole = now.by_target.remove(&target).unwrap_or_default();
                trial.put_whole(target, whole);
            }
            for (target, whole) in now.by_target {
                trial.put_whole(target, whole);
            }
            trial.put_all_placed(&now.placed);
        });
    }
}
