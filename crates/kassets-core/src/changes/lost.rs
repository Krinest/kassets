//! What was changed on parts that are not in the model any more, and the parts that may be them.
//!
//! Only the names and the materials are looked at: the model of before is not there. Nothing is
//! said when nothing is like the part that is gone.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::{iter, mem};

use super::given::holders;
use super::{Changes, Places, Target};

/// How many parts are said for one that is gone. When a rule gives more, none is likelier than the
/// others, and it gives none.
pub const MOST_LIKELY: usize = 4;

/// The words of a name. One with more is not the name of anything.
const MOST_WORDS: usize = 16;

/// The steps of a path that are looked at, from its end.
const MOST_STEPS: usize = 1_000;

/// A part that is not in the model, with what was set on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lost {
    /// An object or a material that is not there, or a material that its object does not wear any
    /// more. Of the parts that one gesture gives back together, the first.
    pub part: Target,
    /// All that comes back with that gesture, by the rank of the changes that say it.
    pub set: BTreeMap<usize, Changes>,
    /// The likeliest first. Often empty.
    pub likely: Vec<Likely>,
}

/// A part of the model that nothing was changed on, and that may be the one that is gone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Likely {
    /// What a [`Giving`](super::Giving) takes.
    pub part: Target,
    pub reason: Reason,
    /// Another part that is gone may be this one too.
    pub is_shared: bool,
}

/// Why a part may be the one that is gone, from the best reason to the weakest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reason {
    /// It has the same name elsewhere in the tree. It was moved, or what holds it was renamed.
    SameName,
    /// The same, but for the case, the separators and the zeros before a number.
    AlikeName,
    /// It is in the same place, and one of the two names starts with the whole of the other:
    /// `seat` and `seat_01`, or `seat_left`.
    LongerName,
    /// No other part that nothing was changed on wears the same material.
    SameMaterial,
    /// It is the only one of its place that nothing was changed on.
    OnlyOne,
}

/// The parts that several changes of a model say and that are not there. The changes are those of
/// its variants and of its trials: a part that one of them says is not proposed for another.
pub fn lost(places: &Places, all: &[&Changes]) -> Vec<Lost> {
    lost_but(places, &Known::default(), all)
}

/// The same for the model of a script, whose settings take parts away and bring them back. What is
/// `known` to be there with other settings only sleeps: it is not gone.
pub fn lost_but(places: &Places, known: &Known, all: &[&Changes]) -> Vec<Lost> {
    let mut gone: BTreeMap<Target, BTreeMap<usize, Changes>> = BTreeMap::new();
    let mut said = Said::default();
    for (rank, changes) in all.iter().enumerate() {
        for (target, whole) in &changes.by_target {
            if places.has(target) || places.waits_for_zones(target) {
                said.add(places, target);
                continue;
            }
            if known.has(target) || known.has_its_object(places, target) {
                continue;
            }
            let of_part = gone.entry(gone_in(places, target)).or_default();
            let set = of_part.entry(rank).or_default();
            set.put_whole(target.clone(), whole.clone());
        }
        // What is tried on a piece is lost with it, as a change on an object.
        for (key, choices) in &changes.placed {
            let piece = Target::Object(key.clone());
            if places.has(&piece) {
                said.add(places, &piece);
            } else if !known.has(&piece) {
                let set = gone.entry(piece).or_default().entry(rank).or_default();
                set.put_placed(key, choices.clone());
            }
        }
    }
    if gone.is_empty() {
        return Vec::new();
    }

    let names = Names::of(places, &said);
    let mut lost: Vec<Lost> = Vec::new();
    let mut together: HashMap<(String, String), usize> = HashMap::new();
    for (part, set) in gone {
        let likely = names.likely(&part, &set);
        if let (Target::Object(from), Some((Target::Object(to), _))) = (&part, likely.first()) {
            let (from, to) = holders(places, from, to);
            let both = (from.to_owned(), to.to_owned());
            // The same gesture gives it.
            if let Some(&first) = together.get(&both) {
                for (rank, changes) in set {
                    let first: &mut Changes = lost[first].set.entry(rank).or_default();
                    first.by_target.extend(changes.by_target);
                    first.placed.extend(changes.placed);
                }
                continue;
            }
            together.insert(both, lost.len());
        }
        let likely = likely.into_iter().map(|(part, reason)| Likely {
            part,
            reason,
            is_shared: false,
        });
        let likely = likely.collect();
        lost.push(Lost { part, set, likely });
    }

    let mut times: HashMap<Target, usize> = HashMap::new();
    for likely in lost.iter().flat_map(|it| &it.likely) {
        *times.entry(likely.part.clone()).or_default() += 1;
    }
    for likely in lost.iter_mut().flat_map(|it| &mut it.likely) {
        likely.is_shared = times[&likely.part] > 1;
    }
    lost
}

/// How many places [`Known`] holds. Past it, what is new is not known.
const MOST_KNOWN: usize = 1_000_000;

/// The places that a script is known to give, with some settings or others. It only grows: it is for
/// one text of the script, and another one starts from nothing.
#[derive(Clone, Debug, Default)]
pub struct Known {
    /// Numbers made from the places: there may be many, with long names.
    places: HashSet<u64>,
}

impl Known {
    /// Adds all the places of a model that the script gave.
    pub fn add(&mut self, places: &Places) {
        for part in 0..places.names().len() {
            self.add_place(&Target::Object(places.path_of(part)));
        }
        for key in places.keys() {
            self.add_place(&Target::Material(key.clone()));
        }
        for piece in places.pieces() {
            self.add_place(&places.target_of(piece));
            if piece.material.is_none() {
                self.add_place(&Target::Material(String::new()));
            }
        }
    }

    /// Adds one place, of which nothing is to be said.
    pub fn add_place(&mut self, place: &Target) {
        if self.places.len() < MOST_KNOWN {
            self.places.insert(number_of(place));
        }
    }

    pub fn has(&self, place: &Target) -> bool {
        self.places.contains(&number_of(place))
    }

    /// Whether the object of a place sleeps as a whole. Whether it still wears the material is seen
    /// once it is back.
    fn has_its_object(&self, places: &Places, place: &Target) -> bool {
        let object = place.names().0;
        object.is_some_and(|object| {
            places.object(object).is_none() && self.has(&Target::Object(object.to_owned()))
        })
    }
}

fn number_of(place: &Target) -> u64 {
    let mut hasher = DefaultHasher::new();
    place.hash(&mut hasher);
    hasher.finish()
}

/// The part that is gone, in a place that is not found.
fn gone_in(places: &Places, target: &Target) -> Target {
    match target {
        Target::Object(object)
        | Target::MaterialOf { object, .. }
        | Target::Zone { object, .. }
            if places.object(object).is_none() =>
        {
            Target::Object(object.clone())
        }
        Target::MaterialOf { material, .. } if places.material(material).is_none() => {
            Target::Material(material.clone())
        }
        target => target.clone(),
    }
}

/// What is changed, of what is in the model.
#[derive(Default)]
struct Said {
    parts: HashSet<usize>,
    materials: HashSet<usize>,
    pieces: HashSet<(usize, Option<usize>)>,
}

impl Said {
    fn add(&mut self, places: &Places, target: &Target) {
        let (object, material) = target.names();
        let part = object.and_then(|object| places.object(object));
        let material = material.and_then(|material| places.material(material));
        self.parts.extend(part);
        self.materials.extend(material.flatten());
        self.pieces.extend(part.zip(material));
    }
}

/// The names of the parts and of the materials, to find those that are alike.
struct Names<'a> {
    places: &'a Places,
    said: &'a Said,
    /// The last step of the path of each part, as it is compared.
    steps: Vec<String>,
    /// The parts that nothing says, by the steps of their paths from the last one.
    by_end: Vec<usize>,
    /// The same parts by the one that holds them, and the materials that nothing says.
    parts: Beside,
    materials: Beside,
    /// The parts that nothing says and that wear each material: how many, and the first.
    wearers: HashMap<usize, (usize, usize)>,
}

type Found = Vec<(Target, Reason)>;

impl<'a> Names<'a> {
    fn of(places: &'a Places, said: &'a Said) -> Self {
        let steps = places.names().iter().map(|name| plain(name)).collect();
        let is_free = |part: &usize| !said.parts.contains(part) && !places.is_zone(*part);
        let mut names = Self {
            places,
            said,
            steps,
            by_end: (0..places.names().len()).filter(is_free).collect(),
            parts: Beside::default(),
            materials: Beside::default(),
            wearers: HashMap::new(),
        };
        let mut by_end = mem::take(&mut names.by_end);
        for &part in &by_end {
            let holder = places.parents()[part];
            names.parts.add(holder, &places.names()[part], part);
            for material in places.worn(part).iter().flatten() {
                names.wearers.entry(*material).or_insert((0, part)).0 += 1;
            }
        }
        by_end.sort_by(|&a, &b| names.steps_up(a).cmp(names.steps_up(b)));
        names.by_end = by_end;
        for (material, key) in places.keys().iter().enumerate() {
            if !said.materials.contains(&material) {
                names.materials.add(None, key, material);
            }
        }
        names
    }

    fn likely(&self, gone: &Target, set: &BTreeMap<usize, Changes>) -> Found {
        match gone {
            Target::Object(path) => self.like_object(path, set),
            Target::Material(key) => self.like_material(key),
            Target::MaterialOf { object, .. } => self.like_worn(object),
            // A zone is found by its place: no other one may be it.
            Target::Model | Target::Zone { .. } => Found::new(),
        }
    }

    fn like_object(&self, path: &str, set: &BTreeMap<usize, Changes>) -> Found {
        let places = self.places;
        let (holder, name) = path.rsplit_once('/').unwrap_or(("", path));
        // The one that holds it, when it is there: none for the root of the model.
        let holder = match holder {
            "" => Some(None),
            holder => places.object(holder).map(Some),
        };

        let alike = self.at_end(path);
        // Close to where it was first, then what has a longer name there, then anywhere.
        let near = self.nearest(path);
        let (near, far): (Found, Found) = {
            let is_near = |part: usize| near.is_none_or(|near| self.is_in(part, near));
            let (near, far): (Vec<_>, Vec<_>) =
                alike.into_iter().partition(|(part, _)| is_near(*part));
            let named = |list: Vec<(usize, Reason)>| -> Found {
                let list = list.into_iter();
                list.map(|(part, why)| (self.object(part), why)).collect()
            };
            (named(near), named(far))
        };
        let mut found = near;
        if let Some(holder) = holder {
            let longer = self.parts.longer(holder, name).into_iter();
            found.extend(longer.map(|part| (self.object(part), Reason::LongerName)));
        }
        found.extend(far);
        if !found.is_empty() {
            return first_of_each(found);
        }

        let materials: BTreeSet<&str> = set
            .values()
            .flat_map(|changes| changes.by_target.keys())
            .filter_map(|target| target.names().1)
            .collect();
        for material in materials {
            if let Some(material) = places.material(material).flatten()
                && let Some(&(1, part)) = self.wearers.get(&material)
            {
                return vec![(self.object(part), Reason::SameMaterial)];
            }
        }

        let only = holder.and_then(|holder| self.parts.only(holder));
        // `leg#2` is gone when one of two was taken away: the other one is not it.
        let only = only.filter(|&part| words(&places.names()[part]) != words(name));
        let only = only.map(|part| (self.object(part), Reason::OnlyOne));
        only.into_iter().collect()
    }

    fn like_material(&self, key: &str) -> Found {
        let material = |material: usize| Target::Material(self.places.keys()[material].clone());
        let bare = |key: &str| key.split('#').next().map(str::to_owned);
        let alike = self.materials.alike(None, key).into_iter();
        // `Metal#2` is gone when one of two was taken away: the other one is not it.
        let alike = alike.filter(|&it| bare(&self.places.keys()[it]) != bare(key));
        let alike = alike.map(|it| (material(it), Reason::AlikeName));
        let longer = self.materials.longer(None, key).into_iter();
        let longer = longer.map(|it| (material(it), Reason::LongerName));
        let found: Found = alike.chain(longer).collect();
        if !found.is_empty() {
            return first_of_each(found);
        }
        let only = self.materials.only(None);
        let only = only.filter(|&it| words(&self.places.keys()[it]) != words(key));
        let only = only.map(|it| (material(it), Reason::OnlyOne));
        only.into_iter().collect()
    }

    /// The object and the material are there, and the one does not wear the other any more.
    fn like_worn(&self, object: &str) -> Found {
        let Some(part) = self.places.object(object) else {
            return Found::new();
        };
        let worn = self.places.worn(part).iter();
        let mut free = worn.filter(|&&material| !self.said.pieces.contains(&(part, material)));
        let (Some(&material), None) = (free.next(), free.next()) else {
            return Found::new();
        };
        let target = self.places.target_of(super::Piece { part, material });
        vec![(target, Reason::OnlyOne)]
    }

    fn object(&self, part: usize) -> Target {
        Target::Object(self.places.path_of(part))
    }

    /// The steps of the path of a part, from the last one.
    fn steps_up(&self, part: usize) -> impl Iterator<Item = &str> {
        let parents = self.places.parents();
        let up = iter::successors(Some(part), move |&part| parents[part]);
        up.map(move |part| self.steps[part].as_str())
    }

    /// The parts whose path ends with the most steps alike, one at least.
    fn at_end(&self, path: &str) -> Vec<(usize, Reason)> {
        let steps: Vec<String> = path.rsplit('/').take(MOST_STEPS).map(plain).collect();
        let steps = || steps.iter().map(String::as_str);
        let common = |part: usize| {
            let both = self.steps_up(part).zip(steps());
            both.take_while(|(a, b)| a == b).count()
        };
        let at = self
            .by_end
            .partition_point(|&part| self.steps_up(part).lt(steps()));
        let (before, after) = self.by_end.split_at(at);
        // Those with the same end are together, on both sides of where the path would be.
        let nearest = [before.last(), after.first()].into_iter().flatten();
        let most = nearest.map(|&part| common(part)).max().unwrap_or(0);
        if most == 0 {
            return Vec::new();
        }
        let is_like = |part: &&usize| common(**part) == most;
        let before = before.iter().rev().take_while(is_like);
        let after = after.iter().take_while(is_like);
        let found = before.chain(after).take(MOST_LIKELY + 1);
        let last = path.rsplit('/').next();
        let mut found: Vec<(usize, Reason)> = found
            .map(|&part| {
                let is_same = Some(self.places.names()[part].as_str()) == last;
                let why = if is_same {
                    Reason::SameName
                } else {
                    Reason::AlikeName
                };
                (part, why)
            })
            .collect();
        if found.len() > MOST_LIKELY {
            return Vec::new();
        }
        found.sort_by_key(|&(part, why)| (why, part));
        found
    }

    /// The nearest part that held a path and that is there. None when it is the root of the model.
    fn nearest(&self, path: &str) -> Option<usize> {
        let gone = self.places.first_gone(path)?;
        let (there, _) = gone.rsplit_once('/')?;
        self.places.object(there)
    }

    fn is_in(&self, part: usize, holder: usize) -> bool {
        let parents = self.places.parents();
        iter::successors(Some(part), |&part| parents[part]).any(|part| part == holder)
    }
}

/// Without what a better reason gave already.
fn first_of_each(mut found: Found) -> Found {
    let mut seen = HashSet::new();
    found.retain(|(target, _)| seen.insert(target.clone()));
    found.truncate(MOST_LIKELY);
    found
}

/// Things that one same thing holds, or nothing, by the words of their names.
#[derive(Default)]
struct Beside {
    /// By all the words of a name. One more than what is said is kept of each, to know that there
    /// are too many.
    whole: HashMap<(Option<usize>, String), Vec<usize>>,
    /// By the first words of a name, without all of them.
    starts: HashMap<(Option<usize>, String), Vec<usize>>,
    /// How many each holds, and the first.
    all: HashMap<Option<usize>, (usize, usize)>,
}

impl Beside {
    fn add(&mut self, holder: Option<usize>, name: &str, it: usize) {
        self.all.entry(holder).or_insert((0, it)).0 += 1;
        let words = words(name);
        if words.is_empty() || words.len() > MOST_WORDS {
            return;
        }
        let put = |list: &mut Vec<usize>| {
            if list.len() <= MOST_LIKELY {
                list.push(it);
            }
        };
        put(self.whole.entry((holder, words.join("_"))).or_default());
        for count in 1..words.len() {
            let start = words[..count].join("_");
            put(self.starts.entry((holder, start)).or_default());
        }
    }

    /// Those of the same words.
    fn alike(&self, holder: Option<usize>, name: &str) -> Vec<usize> {
        let words = words(name);
        if words.is_empty() {
            return Vec::new();
        }
        few(self.whole.get(&(holder, words.join("_"))))
    }

    /// Those whose name starts with the whole of this one, then those this one starts with.
    fn longer(&self, holder: Option<usize>, name: &str) -> Vec<usize> {
        let words = words(name);
        if words.is_empty() || words.len() > MOST_WORDS {
            return Vec::new();
        }
        let mut found = few(self.starts.get(&(holder, words.join("_"))));
        for count in (1..words.len()).rev() {
            let shorter = self.whole.get(&(holder, words[..count].join("_")));
            found.extend(few(shorter));
        }
        found
    }

    fn only(&self, holder: Option<usize>) -> Option<usize> {
        let &(count, first) = self.all.get(&holder)?;
        (count == 1).then_some(first)
    }
}

fn few(list: Option<&Vec<usize>>) -> Vec<usize> {
    let list = list.filter(|list| list.len() <= MOST_LIKELY);
    list.cloned().unwrap_or_default()
}

/// The words of a name, in lowercase: `SeatLeft.007` is `seat`, `left` and `7`. What tells it from
/// others of the same name is not one of them.
fn words(step: &str) -> Vec<String> {
    let name = step.split('#').next().unwrap_or(step);
    let mut words: Vec<String> = Vec::new();
    let mut before: Option<char> = None;
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        // How a path writes `~`, `/` and `#`.
        if c == '~' && chars.next_if(|c| ('0'..='2').contains(c)).is_some() {
            before = None;
            continue;
        }
        if !c.is_alphanumeric() {
            before = None;
            continue;
        }
        let is_new = before.is_none_or(|before| {
            before.is_numeric() != c.is_numeric() || (before.is_lowercase() && c.is_uppercase())
        });
        if is_new {
            words.push(String::new());
        }
        if let Some(word) = words.last_mut() {
            // Zeros before a number say nothing.
            if *word == "0" && c.is_numeric() {
                word.clear();
            }
            word.extend(c.to_lowercase());
        }
        before = Some(c);
    }
    words
}

/// A step as it is compared: its words, and its rank among those of the same name.
fn plain(step: &str) -> String {
    let words = words(step).join("_");
    if words.is_empty() {
        return step.to_owned();
    }
    match step.split_once('#') {
        Some((_, rank)) => format!("{words}#{rank}"),
        None => words,
    }
}
