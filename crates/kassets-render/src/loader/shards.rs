//! A model broken into its pieces, away from whoever asked and only once somebody did. See
//! [`Loader::shatter`].

use std::collections::HashMap;
use std::mem;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use kassets_core::Sources;
use kassets_core::changes::{Changes, Places};
use kassets_core::engine::EngineError;
use kassets_core::engine::breaks::{Break, Breaks, OfPart, Taken, Together, Unbroken, too_much};
use kassets_core::matters::Breakable;
use kassets_core::solids::Refusal;
use kassets_core::zones::{self, Worked};

use super::{Asked, Loaded, Loader, Shared, lock, panicked, spawn};
use crate::broken::{MOST, Worn, check, past_the_card, worn};
use crate::freed;
use crate::script::Who;
use crate::{InPieces, Prepared};

/// What a break gives, or why it gives nothing.
type Broken = Result<Arc<InPieces>, Refused>;

/// Why a break gives nothing, in a sentence, with the shapes of its part that it names.
#[derive(Clone, Debug)]
pub struct Refused {
    pub what: String,
    /// See [`Refusal::shapes`].
    pub shapes: Vec<u32>,
    /// Those of the part, in the order of `shapes`: the window shows them. None when it names none.
    pub of: Option<Arc<Breakable>>,
}

impl Refused {
    /// One that names no shape.
    fn said(what: String) -> Self {
        Self {
            what,
            shapes: Vec::new(),
            of: None,
        }
    }

    fn of(why: Refusal, breakable: &Arc<Breakable>) -> Self {
        let of = (!why.shapes.is_empty()).then(|| Arc::clone(breakable));
        Self {
            what: why.what,
            shapes: why.shapes,
            of,
        }
    }
}

/// The parts that are broken, each with its pieces as it wears them.
type Dressed = Vec<(usize, Arc<InPieces>)>;

/// Each break that is made, in their order, and the first part whose pieces would show more than the card is given.
type AllBroken = (Vec<Broken>, Option<usize>);

/// The pieces of a model, on their way or there. Each clone is about the same ones.
#[derive(Clone, Default)]
pub struct Shards(Arc<Inner>);

#[derive(Default)]
struct Inner {
    is_stopped: AtomicBool,
    made: Mutex<Made>,
}

/// See [`Break::key`].
type Id = [[u8; 32]; 2];

#[derive(Default)]
struct Made {
    parts: Arc<[Option<Result<usize, String>>]>,
    breaks: Vec<Id>,
    /// Each with what it took of the limit. Those of the model before, until the breaks of this one are known.
    known: HashMap<Id, (Broken, Taken)>,
    /// The first part whose pieces would show more than the card is given, and why it is whole, with those after
    /// it: the breaks that only they have are not made.
    past: Option<(usize, String)>,
    end: Option<Result<Arc<Prepared>, String>>,
}

/// How far the pieces of a model are.
#[derive(Clone, Default)]
pub struct Told {
    /// For each part, the place of its own among the breaks, or why it is not broken: see [`Breaks::parts`].
    /// Empty until its script ran.
    pub parts: Arc<[Option<Result<usize, String>>]>,
    /// Each break, in their order. None as long as it is not made.
    pub breaks: Vec<Option<Broken>>,
    /// The first part whose pieces would show more than the card is given: it and those after it are whole, and
    /// `parts` says why.
    pub past: Option<usize>,
    /// The model in its pieces, or why there is none. None as long as it is on its way.
    pub end: Option<Result<Arc<Prepared>, String>>,
}

/// How many times what the pieces of a model took was given back to the system.
static GIVEN_BACK: AtomicUsize = AtomicUsize::new(0);

/// What is to be broken.
pub(super) struct ToBreak {
    loaded: Loaded,
    changes: Changes,
    shards: Shards,
}

impl Loader {
    /// Breaks the parts of the model of a script, those that its project and their matters ask for, as they
    /// are with these changes. Never waits: what is made is in what this gives, and the window is woken
    /// each time there is more. Only the last model that was asked for is broken.
    ///
    /// The script runs once more, for the shapes that a model does not hold. What `before` has of the same
    /// shapes is not broken again.
    pub fn shatter(&self, loaded: &Loaded, changes: &Changes, before: Option<&Shards>) -> Shards {
        let shards = Shards::default();
        if let Some(before) = before {
            lock(&shards.0.made).known = lock(&before.0.made).known.clone();
        }
        let asked = ToBreak {
            loaded: loaded.clone(),
            changes: changes.clone(),
            shards: shards.clone(),
        };
        // Dropped once the lock is let go: it may hold a model.
        let _before = self.shared.lock().to_break.replace(asked);
        self.shared.changed.notify_all();
        shards
    }
}

impl Shards {
    /// Nobody wants them any more: nothing more is broken. What is made stays.
    pub fn stop(&self) {
        self.0.is_stopped.store(true, Ordering::Relaxed);
    }

    /// How many times what the pieces of a model took was given back to the system, for a test.
    #[doc(hidden)]
    pub fn given_back() -> usize {
        GIVEN_BACK.load(Ordering::Relaxed)
    }

    pub fn is_stopped(&self) -> bool {
        self.0.is_stopped.load(Ordering::Relaxed)
    }

    pub fn told(&self) -> Told {
        let made = lock(&self.0.made);
        let unmade: Option<Broken> = made
            .past
            .as_ref()
            .map(|(_, why)| Err(Refused::said(why.clone())));
        let of = |key: &Id| {
            let known = made.known.get(key).map(|(broken, _)| broken.clone());
            known.or_else(|| unmade.clone())
        };
        Told {
            parts: made.parts.clone(),
            breaks: made.breaks.iter().map(of).collect(),
            past: made.past.as_ref().map(|(part, _)| *part),
            end: made.end.clone(),
        }
    }
}

impl Made {
    /// The breaks of this model are found. Gives back what is not kept of those of the model before: what
    /// stays is no more than what the parts of each output may break into together, however many times the
    /// pieces were asked for.
    fn expects(&mut self, all: &Breaks) -> Vec<(Broken, Taken)> {
        self.breaks = all.breaks.iter().map(Break::key).collect();
        let outputs = firsts(all).into_iter().map(|part| all.outputs[part]);
        let there: HashMap<&Id, usize> = self.breaks.iter().zip(outputs).collect();
        let mut togethers: HashMap<usize, Together> = HashMap::new();
        let known = &mut self.known;
        let gone = known.extract_if(|key, (_, taken)| match there.get(key) {
            Some(output) => !togethers.entry(*output).or_default().again(taken),
            None => true,
        });
        gone.map(|(_, gone)| gone).collect()
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        let made = self.made.get_mut();
        let gone = mem::take(made.unwrap_or_else(|error| error.into_inner()));
        if !gone.known.is_empty() {
            // Thousands of shapes: not on the thread that draws. Without another one they are freed here.
            let _ = spawn("free pieces", move || {
                drop(gone);
                // Those of a large model are hundreds of megabytes, which glibc would keep.
                freed::give_back();
                GIVEN_BACK.fetch_add(1, Ordering::Relaxed);
            });
        }
    }
}

impl Shared {
    /// The thread that breaks models.
    pub(super) fn shatter(&self) {
        while let Some(asked) = self.wait(|state| state.to_break.take()) {
            let go_on = || {
                !asked.shards.is_stopped() && {
                    let state = self.lock();
                    state.to_break.is_none() && !state.closed
                }
            };
            let work = || self.in_pieces(&asked, &go_on);
            let path = &asked.loaded.0.from.1;
            let end = catch_unwind(AssertUnwindSafe(work))
                .unwrap_or_else(|cause| Some(Err(panicked(path, &*cause).to_string())));
            let Some(end) = end else { continue };
            lock(&asked.shards.0.made).end = Some(end.map(Arc::new));
            (self.wake)();
        }
    }

    /// None once it is not wanted.
    fn in_pieces(
        &self,
        asked: &ToBreak,
        go_on: &dyn Fn() -> bool,
    ) -> Option<Result<Prepared, String>> {
        let ToBreak {
            loaded,
            changes,
            shards,
        } = asked;
        let (key, path) = &loaded.0.from;
        let folder = &loaded.made_of().folder;
        // What is judged of the model is there already.
        let how = Asked {
            waits: true,
            breaks: true,
            ..Asked::default()
        };
        let read = loop {
            if !go_on() {
                return None;
            }
            let as_asked = (&key.size, &key.with, &(|| false) as &dyn Fn() -> bool, how);
            let mut sources = Sources::default();
            // Nothing when a model that is looked at goes first.
            if let Some(read) = (self.read)(Who::Small, folder, path, as_asked, &mut sources, go_on)
            {
                break read;
            }
        };
        let ready = match read {
            Ok(ready) => ready,
            Err(error) => return Some(Err(error.to_string())),
        };
        let mut prepared = ready.prepared;
        let mut zoned = ready.model.clone();
        if changes.zones().next().is_some() {
            zones::put(
                Arc::make_mut(&mut zoned),
                changes,
                &mut Worked::default(),
                go_on,
            )?;
            prepared = prepared.with_zones(&zoned);
        }
        let looks = Places::of(&zoned).looks(changes);
        let all = match Breaks::of(&ready.model, &ready.script.made_of, &looks, folder, go_on) {
            Ok(all) => all,
            Err(EngineError::Stopped) => return None,
            Err(error) => return Some(Err(error.to_string())),
        };
        let gone = {
            let mut made = lock(&shards.0.made);
            let parts = all.parts.iter();
            let place = |own: &Option<Result<OfPart, String>>| {
                Some(
                    own.as_ref()?
                        .as_ref()
                        .map(|own| own.at)
                        .map_err(Clone::clone),
                )
            };
            made.parts = parts.map(place).collect();
            made.expects(&all)
        };
        // Once the lock is let go: they may be thousands of shapes.
        drop(gone);
        (self.wake)();

        let made = &shards.0.made;
        let broken = broken(&all, Together::default(), made, go_on, &|| {
            (self.wake)();
        });
        let parts = broken.and_then(|broken| match broken {
            Ok((broken, past)) => {
                if let Some(past) = past {
                    let why = past_the_card(drawn(&all, &broken, past));
                    let mut made = lock(made);
                    let whole = |(part, own): (usize, &Option<Result<usize, String>>)| match own {
                        Some(Ok(_)) if part >= past => Some(Err(why.clone())),
                        own => own.clone(),
                    };
                    let parts: Arc<[_]> = made.parts.iter().enumerate().map(whole).collect();
                    made.parts = parts;
                    made.past = Some((past, why));
                }
                dressed(&all, &broken, past, go_on)
            }
            Err(why) => Some(Err(why)),
        });
        let parts = match parts? {
            Ok(parts) => parts,
            Err(why) => return Some(Err(why)),
        };
        match prepared.with_pieces_while(&zoned, &parts, go_on) {
            Err(_) if !go_on() => None,
            in_pieces => Some(in_pieces.map_err(|refusal| refusal.to_string())),
        }
    }
}

/// For each break, the first part that has it: its output counts it.
fn firsts(all: &Breaks) -> Vec<usize> {
    let mut firsts = vec![None; all.breaks.len()];
    for (part, own) in all.parts.iter().enumerate() {
        if let Some(Ok(own)) = own {
            firsts[own.at].get_or_insert(part);
        }
    }
    firsts.into_iter().map(Option::unwrap_or_default).collect()
}

/// Breaks them, but for what is known already, which takes its part of the limit all the same: what is
/// refused does not hang on what was asked for before. The parts of each output have all of `together` to
/// themselves, as in a build. Once the parts before a break would show more triangles than the card is given,
/// nothing more is broken: the first part that would is given with them. `wake` is called for each. None once
/// it is not wanted.
fn broken(
    all: &Breaks,
    together: Together,
    made: &Mutex<Made>,
    go_on: &dyn Fn() -> bool,
    wake: &dyn Fn(),
) -> Option<Result<AllBroken, String>> {
    let firsts = firsts(all);
    let mut togethers: HashMap<usize, Together> = HashMap::new();
    let mut made_all: Vec<Broken> = Vec::with_capacity(all.breaks.len());
    let mut shown = Shown::default();
    for (at, own) in all.breaks.iter().enumerate() {
        if !go_on() {
            return None;
        }
        // The parts before the first one that has it: their breaks are all made.
        if let Some(past) = shown.up_to(all, &made_all, firsts[at]) {
            return Some(Ok((made_all, Some(past))));
        }
        let output = all.outputs[firsts[at]];
        let together = togethers.entry(output).or_insert_with(|| together.clone());
        let known = lock(made).known.get(&own.key()).cloned();
        let (its, taken) = match known.filter(|(_, taken)| together.again(taken)) {
            // What wears them may be another material, or have another place in another model.
            Some((its, taken)) => (its.map(|pieces| as_worn(&pieces, &own.breakable)), taken),
            None => {
                let before = together.clone();
                let its = match together.pieces(own, go_on) {
                    Ok(its) => Ok(Arc::new(InPieces::worn(Arc::new(its), &own.breakable))),
                    Err(Unbroken::Alone(why)) => Err(Refused::of(why, &own.breakable)),
                    Err(Unbroken::Heavy(why)) => return Some(Err(why.to_string())),
                    Err(Unbroken::Together) => {
                        let parts = Arc::clone(&lock(made).parts);
                        let of_output = |part: &usize| all.outputs[*part] == output;
                        let to_break = || {
                            let parts =
                                parts.iter().enumerate().filter(|(part, _)| of_output(part));
                            parts.filter_map(|(_, own)| own.as_ref()?.as_ref().ok())
                        };
                        let is_done = |at: &&usize| made_all.get(**at).is_some_and(Broken::is_ok);
                        let why = too_much(to_break().filter(is_done).count(), to_break().count());
                        let what = format!(
                            "its parts are broken into too many pieces, all together: {why}. A larger size \
                             makes fewer"
                        );
                        return Some(Err(what));
                    }
                    Err(Unbroken::Stopped) => return None,
                };
                (its, together.since(&before))
            }
        };
        lock(made).known.insert(own.key(), (its.clone(), taken));
        made_all.push(its);
        wake();
    }
    let past = shown.up_to(all, &made_all, all.parts.len());
    Some(Ok((made_all, past)))
}

/// The triangles that the parts show in their pieces, counted in their order.
#[derive(Default)]
struct Shown {
    triangles: u64,
    /// The first part that is not counted yet.
    next: usize,
}

impl Shown {
    /// Counts those before `end`, whose breaks are in `broken`. Gives the first one that would show more than
    /// the card is given.
    fn up_to(&mut self, all: &Breaks, broken: &[Broken], end: usize) -> Option<usize> {
        while self.next < end {
            let part = self.next;
            let own = all.parts[part].as_ref().and_then(|own| own.as_ref().ok());
            if let Some(Ok(pieces)) = own.and_then(|own| broken.get(own.at)) {
                let triangles = self.triangles + pieces.triangles();
                if triangles > MOST {
                    return Some(part);
                }
                self.triangles = triangles;
            }
            self.next += 1;
        }
        None
    }
}

/// How many pieces the parts before `past` show.
fn drawn(all: &Breaks, broken: &[Broken], past: usize) -> usize {
    let parts = all.parts[..past].iter().flatten().flatten();
    let pieces = parts.filter_map(|own| broken.get(own.at)?.as_ref().ok());
    pieces.map(|own| own.broken.pieces.len()).sum()
}

/// The parts that are broken, with their pieces as each wears them. They are counted first: a loop may place
/// one shape a thousand times, each time in another colour. None once it is not wanted.
fn dressed(
    all: &Breaks,
    broken: &[Broken],
    past: Option<usize>,
    go_on: &dyn Fn() -> bool,
) -> Option<Result<Dressed, String>> {
    let parts = all
        .parts
        .iter()
        .enumerate()
        .take(past.unwrap_or(all.parts.len()));
    let parts = parts.filter_map(|(part, own)| {
        let own = own.as_ref()?.as_ref().ok()?;
        Some((part, broken[own.at].as_ref().ok()?.clone()))
    });
    let mut parts: Dressed = parts.collect();
    if parts.is_empty() && past.is_some() {
        return Some(Err(past_the_card(0)));
    }
    if parts.is_empty() {
        // Nothing is said of a part that is hidden.
        let why = match all.parts.iter().any(Option::is_some) {
            true => "none of the parts that are seen can be broken",
            false => "all of its parts that are to be broken are hidden",
        };
        return Some(Err(why.to_owned()));
    }
    if let Err(refusal) = check(&parts) {
        return Some(Err(refusal.to_string()));
    }
    // Painted otherwise, two parts break alike and are not drawn alike.
    let mut known: HashMap<(usize, Worn), Arc<InPieces>> = HashMap::new();
    for (part, pieces) in &mut parts {
        if !go_on() {
            return None;
        }
        if let Some(Ok(own)) = &all.parts[*part] {
            let its = known.entry((own.at, worn(&own.breakable)));
            let its = its.or_insert_with(|| as_worn(pieces, &own.breakable));
            *pieces = its.clone();
        }
    }
    Some(Ok(parts))
}

/// The same pieces for a part that wears this.
fn as_worn(pieces: &Arc<InPieces>, worn: &Breakable) -> Arc<InPieces> {
    pieces
        .dressed(worn)
        .map_or_else(|| pieces.clone(), Arc::new)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use kassets_core::matters::Painted;
    use kassets_core::solids::{Budget, Detail, Solid, cuboid};

    use super::*;

    /// A cube of a metre in pieces of half of it, by this number of chance.
    fn cube(seed: u64) -> Break {
        let shape = cuboid([1.0; 3], 0.0, Detail::Fine, &mut Budget::default()).unwrap();
        Break {
            breakable: painted(&shape, 0),
            from: shape.broken_from(0.5, seed),
            of: 0,
            shapes: vec![shape],
            size: 0.5,
            into: None,
            seed,
        }
    }

    fn painted(shape: &Solid, paint: usize) -> Arc<Breakable> {
        Arc::new(Breakable {
            shapes: vec![Painted {
                shape: shape.clone(),
                faces: Vec::new(),
                paint: Some(paint),
            }],
            inside: None,
        })
    }

    /// The same cube so many times, each in its own colour of so many.
    fn cubes(count: usize, colours: usize) -> Breaks {
        let own = cube(1);
        let part = |at: usize| {
            Some(Ok(OfPart {
                at: 0,
                breakable: painted(&own.shapes[0], at % colours),
            }))
        };
        Breaks {
            parts: (0..count).map(part).collect(),
            breaks: vec![own],
            outputs: vec![0; count],
        }
    }

    /// A part for each of these, in one output or each in its own.
    fn of(breaks: &[Break], is_one: bool) -> Breaks {
        let part = |(at, own): (usize, &Break)| {
            Some(Ok(OfPart {
                at,
                breakable: own.breakable.clone(),
            }))
        };
        Breaks {
            parts: breaks.iter().enumerate().map(part).collect(),
            breaks: breaks.to_vec(),
            outputs: (0..breaks.len())
                .map(|at| if is_one { 0 } else { at })
                .collect(),
        }
    }

    #[test]
    fn a_model_that_is_refused_is_refused_again() {
        let breaks = [cube(1), cube(2), cube(3)];
        // Enough for the first two.
        let mut together = Together::default();
        for own in &breaks[..2] {
            together.pieces(own, &|| true).unwrap();
        }
        let whole = together.since(&Together::default()).budget;
        let mut before = Made::default();
        let mut first: Vec<Arc<InPieces>> = Vec::new();
        for turn in 0..3 {
            let mut made = Made {
                known: before.known.clone(),
                ..Made::default()
            };
            let all = of(&breaks, true);
            assert!(made.expects(&all).is_empty());
            let made = Mutex::new(made);
            let together = Together::new(whole.clone());
            let end = broken(&all, together, &made, &|| true, &|| ()).expect("nobody stops it");
            let why = end.expect_err("a part more than the limit holds");
            assert!(why.contains("all together"), "{turn}: {why}");
            before = made.into_inner().unwrap();
            let its = breaks[..2]
                .iter()
                .map(|own| before.known[&own.key()].0.clone());
            let its: Vec<Arc<InPieces>> = its.map(Result::unwrap).collect();
            // They are kept all the same.
            let mut same = first.iter().zip(&its);
            assert!(same.all(|(one, other)| Arc::ptr_eq(one, other)), "{turn}");
            first = its;
        }
    }

    #[test]
    fn each_output_has_a_limit_of_its_own() {
        let breaks = [cube(1), cube(2), cube(3)];
        // Enough for two of them.
        let mut together = Together::default();
        for own in &breaks[..2] {
            together.pieces(own, &|| true).unwrap();
        }
        let whole = together.since(&Together::default()).budget;
        let made = Mutex::new(Made::default());
        let all = of(&breaks, false);
        let end = broken(&all, Together::new(whole), &made, &|| true, &|| ());
        let (made_all, past) = end.expect("nobody stops it").expect("each fits alone");
        assert!(made_all.iter().all(Result::is_ok));
        assert_eq!(past, None);
    }

    #[test]
    fn nothing_is_broken_past_what_the_card_shows() {
        let own = InPieces::of(&cube(1)).unwrap();
        let count = (MOST / own.triangles()) as usize + 1;
        let mut all = cubes(count, 1);
        // Only a part that is past the card has it.
        all.breaks.push(cube(2));
        all.parts.push(Some(Ok(OfPart {
            at: 1,
            breakable: cube(2).breakable,
        })));
        all.outputs.push(0);
        let made = Mutex::new(Made::default());
        let end = broken(&all, Together::default(), &made, &|| true, &|| ());
        let (made_all, past) = end.expect("nobody stops it").expect("it fits the limit");
        assert_eq!(past, Some(count - 1));
        assert_eq!(made_all.len(), 1);
        assert!(!made.lock().unwrap().known.contains_key(&cube(2).key()));
        let parts = dressed(&all, &made_all, past, &|| true).expect("nobody stopped it");
        assert_eq!(parts.unwrap().len(), count - 1);
    }

    #[test]
    fn what_another_model_had_is_let_go_of_once_the_breaks_are_known() {
        let made = Mutex::new(Made::default());
        let two = [cube(1), cube(2)];
        let all = broken(
            &of(&two, true),
            Together::default(),
            &made,
            &|| true,
            &|| (),
        );
        assert_eq!(all.unwrap().unwrap().0.len(), 2);
        let mut made = made.into_inner().unwrap();
        assert_eq!(made.expects(&of(&[cube(2), cube(3)], true)).len(), 1);
        let kept: Vec<Id> = made.known.into_keys().collect();
        assert_eq!(kept, [cube(2).key()]);
    }

    #[test]
    fn the_triangles_are_counted_before_any_part_is_dressed() {
        let all = cubes(1, 1);
        let own = Arc::new(InPieces::of(&all.breaks[0]).unwrap());
        let pieces = own.broken.pieces.iter();
        let triangles: usize = pieces.map(|it| it.triangle_count()).sum();
        let broken = [Ok(own)];
        let asked = Cell::new(0);
        let go_on = || {
            asked.set(asked.get() + 1);
            asked.get() < 5
        };
        // Each in its own colour.
        let count = 10_000_000 / triangles + 1;
        let refused =
            dressed(&cubes(count, count), &broken, None, &go_on).expect("nobody stopped it");
        assert!(refused.unwrap_err().contains("are shown at most"));
        assert_eq!(asked.get(), 0);

        // They share all but what they wear.
        let parts = dressed(&cubes(4, 2), &broken, None, &go_on).expect("nobody stopped it");
        let [one, other, third, _] = &parts.unwrap()[..] else {
            panic!("four parts are broken");
        };
        assert!(Arc::ptr_eq(&one.1, &third.1) && !Arc::ptr_eq(&one.1, &other.1));
        assert!(Arc::ptr_eq(&one.1.broken, &other.1.broken));
        let inside = [one, other].map(|(_, own)| own.faces[0].last().unwrap().material);
        assert_eq!(inside, [Some(0), Some(1)]);
        // And it can be stopped there.
        assert!(dressed(&cubes(4, 2), &broken, None, &go_on).is_none());
    }

    #[test]
    fn what_is_hidden_is_not_said_to_be_unbreakable() {
        let why = |parts: Vec<Option<Result<OfPart, String>>>| {
            let all = Breaks {
                outputs: vec![0; parts.len()],
                parts,
                breaks: Vec::new(),
            };
            let end = dressed(&all, &[], None, &|| true).expect("nobody stopped it");
            end.unwrap_err()
        };
        assert!(why(vec![None, None]).ends_with("are hidden"));
        assert!(why(vec![None, Some(Err("open".to_owned()))]).ends_with("can be broken"));
    }
}
