//! What is tried on one occurrence, in the place of what the assembly gave it: its part is made again
//! with other settings, or another variant, while the model is put together, and put where the first
//! was. What a hand kept beside its place is made in the same way, before. The script knows nothing of it,
//! so what it computed from the settings it gave stays: see `docs/assemblies.md`.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::Arc;

use kassets_core::Model;
use kassets_core::changes::{Choices, Given, PieceTried, TriedVariant};
use kassets_core::made_of::{MadeOf, MadeValue, MadeWith, ValueFrom};
use kassets_core::model::key;
use kassets_core::solids::{Place, grouped};

use crate::check::Bench;
use crate::error::{Said, ScriptErrorKind};
use crate::library::{DEEPEST, MOST_PARTS, part_of_model};
use crate::lines::Line;
use crate::settings::{Setting, Unmet, asked, met};
use crate::shelf::Shelf;
use crate::sources::values_of;
use crate::things::{Content, Home, Making, Noted, Occurrence, Part, Placed};
use crate::words::{or_which, quoted};

/// The occurrences that a wrong key is compared with.
const MOST_COMPARED: usize = 1_000;

/// What is tried on one occurrence. It comes over what the assembly gave it, which stays otherwise.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Instead {
    /// What a trial says of its settings: the nearest that its script takes is used, and
    /// [`Again::unmet`] says it.
    pub kept: Choices,
    /// As someone types them. One that its script does not take is an error.
    pub typed: BTreeMap<String, String>,
    /// What a trial says of its variant. When its model has no such one, or it cannot be read, it stays
    /// the one of the assembly, and [`Again::unworn`] says it.
    pub variant: TriedVariant,
    /// As someone types it, by its name or by its file: it comes over that of the trial, and one that is
    /// not there is an error.
    pub typed_variant: TriedVariant,
}

impl Instead {
    /// What a trial says of some occurrences, by their keys.
    pub fn of_trial(placed: &BTreeMap<String, PieceTried>) -> BTreeMap<String, Self> {
        let all = placed.iter();
        all.map(|(key, tried)| (key.clone(), tried.into()))
            .collect()
    }
}

impl From<&PieceTried> for Instead {
    fn from(tried: &PieceTried) -> Self {
        Self {
            kept: tried.settings.clone(),
            variant: tried.variant.clone(),
            ..Self::default()
        }
    }
}

/// An occurrence that was made again.
#[derive(Clone, Debug, PartialEq)]
pub struct Again {
    /// Its part in the model.
    pub part: usize,
    /// The line that called `:make`, where what is tried can be written.
    pub at: Option<Line>,
    /// What the assembly made it with.
    pub given: MadeWith,
    /// The variant that the assembly gave it.
    pub given_variant: Option<String>,
    /// What it would be made with if none of its settings was tried: those of the assembly, with the
    /// variant that it wears now. A setting that is let go of goes back there.
    pub under: MadeWith,
    /// What it is made with now.
    pub tried: Arc<MadeWith>,
    /// The variant that it wears now.
    pub variant: Option<String>,
    /// What was kept, and that its script does not take as it is.
    pub unmet: Vec<Unmet>,
    /// Why it does not wear the variant that was kept, in a sentence.
    pub unworn: Option<String>,
}

/// Why nothing was tried on a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Untried {
    /// It is the model itself, whose settings are asked without a key.
    Itself,
    /// The part is there, and `:make` did not give it.
    NotGiven,
    /// No part has this key now. With the end of the sentence that says so, which has the nearest one.
    NotThere(String),
}

/// What a run keeps to make an occurrence again: the models that were made, by their homes, which are all
/// that an occurrence knows of its model.
#[derive(Default)]
pub struct Makings(RefCell<HashMap<*const Home, Rc<Making>>>);

impl Makings {
    /// Keeps a model that is made. It holds its home: no other one takes its address.
    pub fn keep(&self, making: &Rc<Making>) {
        let home = Rc::as_ptr(&making.home);
        self.0.borrow_mut().insert(home, Rc::clone(making));
    }

    fn of(&self, was: &Occurrence) -> Option<Rc<Making>> {
        self.0.borrow().get(&Rc::as_ptr(&was.home)).cloned()
    }
}

/// What is noted while something is tried on an occurrence.
#[derive(Default)]
pub struct Trying {
    /// The key of the one that is being made again.
    now: RefCell<Option<String>>,
}

impl Trying {
    pub fn now(&self) -> Option<String> {
        self.now.borrow().clone()
    }
}

/// Lets go of the models that were kept, once it is dropped: they hold functions of Luau, whose machine
/// holds what keeps them.
pub struct Emptied(pub Rc<Bench>);

impl Drop for Emptied {
    fn drop(&mut self) {
        // It may be dropped by a panic, in the middle of anything.
        if let Ok(mut makings) = self.0.makings.0.try_borrow_mut() {
            makings.clear();
        }
    }
}

/// All that is tried in a run, while its model is put together.
pub struct Tries {
    /// Which finds the variants.
    shelf: Rc<Shelf>,
    asked: BTreeMap<String, Instead>,
    made: Vec<Swapped>,
    /// What the whole model holds and shows, with those that were made again.
    parts: u64,
    triangles: u64,
}

struct Swapped {
    key: String,
    part: usize,
    was: Rc<Occurrence>,
    now: Rc<Occurrence>,
    left: Left,
    /// Held for as long as what is known of each content by its address: another one made after it would
    /// be given that address, and be taken for it.
    _content: Rc<Content>,
}

/// An occurrence that is made again, for the model.
pub struct Remade {
    pub part: Part,
    /// Where the part of before was made, and where this one is: see [`Place::instead`].
    pub made_at: [Place; 2],
}

/// What was kept, and that an occurrence does not have: see [`Again`].
pub struct Left {
    pub unmet: Vec<Unmet>,
    pub unworn: Option<String>,
}

impl Tries {
    /// `whole` is what the script gave.
    pub fn new(shelf: Rc<Shelf>, asked: BTreeMap<String, Instead>, whole: &Content) -> Self {
        Self {
            shelf,
            asked,
            made: Vec::new(),
            parts: whole.parts,
            triangles: whole.triangles,
        }
    }

    /// The part to put in the place of this one, when something is tried on it. It is the next one of
    /// `model`, under `parent` and with this rank.
    pub fn again(
        &mut self,
        part: &Part,
        (parent, rank): (Option<usize>, usize),
        model: &Model,
        bench: &Bench,
    ) -> Result<Option<Remade>, Said> {
        let was = part.given_by.as_ref().and_then(|all| all.first());
        // The root is given too: it is the model itself.
        let (Some(holder), Some(was), Some(trying)) = (parent, was, &bench.trying) else {
            return Ok(None);
        };
        let step = key(&part.name, rank);
        let mut all = self.asked.iter();
        let found = all.find(|(key, _)| {
            let steps = key.rsplit_once('/');
            steps.is_some_and(|(above, last)| last == step && model.part_path(holder) == above)
        });
        let Some((key, instead)) = found else {
            return Ok(None);
        };
        let key = key.clone();
        *trying.now.borrow_mut() = Some(key.clone());
        let (remade, left) = made(part, (was, instead), &self.shelf, bench)?;
        let new = &remade.part;
        self.weigh((&part.content, &new.content), holder, model, bench)?;
        *trying.now.borrow_mut() = None;
        // It was just given by `:make`.
        if let Some(now) = new.given_by.as_ref().and_then(|all| all.first()) {
            self.made.push(Swapped {
                key,
                part: model.parts.len(),
                was: Rc::clone(was),
                now: Rc::clone(now),
                left,
                _content: Rc::clone(&new.content),
            });
        }
        Ok(Some(remade))
    }

    /// Refuses a model that holds too much once `new` is in the place of `old`: what the script gave was
    /// judged as it made it.
    fn weigh(
        &mut self,
        (old, new): (&Content, &Content),
        holder: usize,
        model: &Model,
        bench: &Bench,
    ) -> Result<(), Said> {
        let instead = |all: u64, old: u64, new: u64| all.saturating_sub(old).saturating_add(new);
        self.parts = instead(self.parts, old.parts, new.parts);
        self.triangles = instead(self.triangles, old.triangles, new.triangles);
        let (mut deep, mut above) = (new.deep, Some(holder));
        while let Some(at) = above {
            deep += 1;
            above = model.parts[at].parent;
        }
        let (parts, triangles, most) = (self.parts, self.triangles, bench.most_shown);
        let over = if deep > DEEPEST {
            let what = format!("the model has more than {DEEPEST} parts inside each other");
            return Err(Said::failed(what));
        } else if parts > MOST_PARTS {
            format!(
                "the model holds {} parts: {} at most",
                grouped(parts),
                grouped(MOST_PARTS)
            )
        } else if triangles > most {
            format!(
                "the model shows {} triangles: {} at most",
                grouped(triangles),
                grouped(most)
            )
        } else {
            return Ok(());
        };
        Err(Said {
            kind: ScriptErrorKind::TooMuchMemory,
            ..Said::failed(over)
        })
    }

    /// The variants that are placed change more than `most`, and `weights` has the part and the weight of each.
    /// When it is by those of what was made again, the error is about the one that has the most of it.
    pub fn blame(&self, weights: &[(usize, u64)], most: u64, model: &Model, bench: &Bench) {
        // Which one each part is in: the innermost, as one may hold another.
        let mut holders: Vec<Option<usize>> = Vec::with_capacity(model.parts.len());
        for (at, part) in model.parts.iter().enumerate() {
            let own = self.made.iter().position(|it| it.part == at);
            let holder = own.or_else(|| part.parent.and_then(|parent| holders[parent]));
            holders.push(holder);
        }
        let mut tried = vec![0_u64; self.made.len()];
        let mut others = 0_u64;
        for (part, weight) in weights {
            match holders[*part] {
                Some(at) => tried[at] += weight,
                None => others += weight,
            }
        }
        let heaviest = tried
            .iter()
            .zip(&self.made)
            .max_by_key(|(weight, _)| **weight);
        if let (Some((_, it)), Some(trying), true) = (heaviest, &bench.trying, others <= most) {
            *trying.now.borrow_mut() = Some(it.key.clone());
        }
    }

    /// The names of a fixing are not found in the part `holder` with what is tried in it. The error is about the
    /// occurrence that one of these paths is in, or else about the last one that was made again there.
    pub fn blame_for(&self, paths: &[String], holder: usize, bench: &Bench) {
        let is_in = |path: &String, key: &str| {
            let under = path.strip_prefix(key);
            under.is_some_and(|under| under.is_empty() || under.starts_with('/'))
        };
        // What the part holds comes after it, and it is the last one that is known.
        let there = self.made.iter().rev().filter(|it| it.part > holder);
        let there: Vec<&Swapped> = there.collect();
        let mut all = there.iter().copied();
        let found = all.find(|it| paths.iter().any(|path| is_in(path, &it.key)));
        if let (Some(it), Some(trying)) = (found.or(there.first().copied()), &bench.trying) {
            *trying.now.borrow_mut() = Some(it.key.clone());
        }
    }

    /// What came of each key, once the model is there.
    pub fn end(
        self,
        model: &Model,
        noted: &[Noted],
        made_of: &MadeOf,
        bench: &Bench,
    ) -> Result<BTreeMap<String, Result<Again, Untried>>, Said> {
        let mut tried = BTreeMap::new();
        for Swapped {
            key,
            part,
            was,
            now,
            left,
            ..
        } in self.made
        {
            let ranks = made_of.parts.get(part).and_then(Option::as_ref);
            let source = ranks.and_then(|ranks| made_of.sources.get(*ranks.first()?));
            let Some(source) = source else {
                continue;
            };
            bench.keep(2 * was.values.len() * size_of::<MadeValue>())?;
            let with = |values| MadeWith {
                settings: Arc::clone(&source.made_with.settings),
                values,
            };
            let at = was.calling.as_ref().and_then(|calling| calling.at);
            let again = Again {
                part,
                at: at.map(|(script, line)| Line {
                    script: script as u32,
                    line,
                }),
                given: with(values_of(&was)),
                given_variant: was.variant.as_ref().map(|it| it.file.clone()),
                under: with(without_tried(&was, &now)),
                tried: Arc::clone(&source.made_with),
                variant: source.variant.clone(),
                unmet: left.unmet,
                unworn: left.unworn,
            };
            tried.insert(key, Ok(again));
        }
        for key in self.asked.into_keys() {
            if tried.contains_key(&key) {
                continue;
            }
            bench.go_on()?;
            let untried = match model.part_at(&key) {
                Some(part) if model.parts[part].parent.is_none() => Untried::Itself,
                Some(_) => Untried::NotGiven,
                None => Untried::NotThere(nearest(&key, model, noted)),
            };
            tried.insert(key, Err(untried));
        }
        Ok(tried)
    }
}

/// The values of an occurrence that is made again if none of its settings was tried: what the assembly gave
/// it, over what the variant that it wears now says.
fn without_tried(was: &Occurrence, now: &Occurrence) -> Vec<MadeValue> {
    let of_variant: HashMap<usize, &Given> = now
        .variant
        .iter()
        .flat_map(|it| &it.settings)
        .map(|(at, value)| (*at, value))
        .collect();
    let all = values_of(was).into_iter().zip(values_of(now)).enumerate();
    let all = all.map(|(at, (was_made, now_made))| {
        let of_variant = of_variant.get(&at).map(|it| (*it).clone());
        let (value, from, over) = match (was_made.from, of_variant) {
            (ValueFrom::Given, over) => (was_made.value, ValueFrom::Given, over),
            (_, Some(value)) => (value, ValueFrom::Variant, None),
            (_, None) => (was.declared[at].written.clone(), ValueFrom::Script, None),
        };
        MadeValue {
            value,
            is_read: now_made.is_read,
            from,
            over,
        }
    });
    all.collect()
}

/// The key that was meant, among those of the occurrences, as the end of a sentence.
fn nearest(written: &str, model: &Model, noted: &[Noted]) -> String {
    let all = model.parts.iter().zip(noted).enumerate();
    let all = all.filter(|(_, (part, noted))| part.parent.is_some() && noted.given_by.is_some());
    let all = all.take(MOST_COMPARED).map(|(at, _)| model.part_path(at));
    let all: Vec<String> = all.collect();
    or_which(written, all.iter().map(String::as_str))
}

/// Makes an occurrence again with what is tried over what it was given, where it was, and under the name,
/// the label and the identity that it has.
pub fn made(
    part: &Part,
    (was, instead): (&Occurrence, &Instead),
    shelf: &Shelf,
    bench: &Bench,
) -> Result<(Remade, Left), Said> {
    let Some(making) = bench.makings.of(was) else {
        // What cannot be: each is kept as it is made.
        return Err(Said::failed("Kassets does not find how this part was made"));
    };
    let before = was.settings.iter().filter_map(|(setting, value)| {
        let at = making
            .settings
            .iter()
            .position(|it| Rc::ptr_eq(it, setting));
        Some((at?, value.clone()))
    });
    let mut given: Vec<(usize, Given)> = before.collect();
    let settings: Vec<&Setting> = making.settings.iter().map(|it| &**it).collect();
    let (kept, unmet) = met(&settings, &instead.kept);
    given.extend(kept);
    let typed = asked(&settings, BTreeMap::new(), instead.typed.clone());
    given.extend(typed.map_err(|why| Said {
        kind: ScriptErrorKind::Refused,
        ..Said::failed(why)
    })?);
    let (variant, unworn) = worn((was, instead), &making, shelf, bench)?;
    // That of what holds it, when it was given none.
    let around = bench.detail.replace(was.made_at);
    let at = was.calling.as_ref().and_then(|calling| calling.at);
    let new = part_of_model(bench, &making, given, was.detail, variant, at);
    bench.detail.set(around);
    let (new, _) = new?;
    let place = part.place.instead(&was.place, &new.place);
    let place = place.ok_or_else(|| {
        let name = quoted(&part.name);
        Said::failed(format!(
            "the part {name} is flat as the assembly made it: nothing says where another one goes"
        ))
    })?;
    let made_at = [was.place, new.place];
    let part = Part {
        name: Rc::clone(&part.name),
        place,
        before: part.before.clone(),
        named: part.named.clone(),
        label: part.label.clone(),
        id: part.id.clone(),
        ..new
    };
    Ok((Remade { part, made_at }, Left { unmet, unworn }))
}

/// The variant that an occurrence is made again with, and why it is not the one that was kept.
fn worn(
    (was, instead): (&Occurrence, &Instead),
    making: &Making,
    shelf: &Shelf,
    bench: &Bench,
) -> Result<(Option<Rc<Placed>>, Option<String>), Said> {
    match &instead.typed_variant {
        TriedVariant::AsPlaced => {}
        TriedVariant::Without => return Ok((None, None)),
        TriedVariant::Named(given) => {
            let found = shelf.variant_named(bench, making, given);
            let found = found.map_err(|said| match said.kind {
                // The script is not at fault.
                ScriptErrorKind::Failed => Said {
                    kind: ScriptErrorKind::Refused,
                    ..said
                },
                _ => said,
            });
            return Ok((Some(found?), None));
        }
    }
    let file = match &instead.variant {
        TriedVariant::AsPlaced => return Ok((was.variant.clone(), None)),
        TriedVariant::Without => return Ok((None, None)),
        TriedVariant::Named(file) => file,
    };
    match shelf.tried_variant(bench, making, file) {
        Ok(found) => Ok((Some(found), None)),
        Err(said) => match said.kind {
            ScriptErrorKind::Failed | ScriptErrorKind::Unreadable => {
                // The run may have to stop, which is no fault of the variant.
                bench.go_on()?;
                let has = match was.variant {
                    Some(_) => "its variant is the one of the assembly",
                    None => "it has no variant, as in the assembly",
                };
                let what = format!("{has}: {}", said.what);
                Ok((was.variant.clone(), Some(what)))
            }
            _ => Err(said),
        },
    }
}
