//! The points that a part holds, by what a script writes to find one of them.

use std::collections::HashMap;
use std::rc::Rc;

use kassets_core::model::{Ranks, key};
use kassets_core::solids::Place;

use crate::check::Bench;
use crate::error::Said;
use crate::things::{Content, Held, Part};
use crate::words::{or_which, quoted};

/// What each part takes here, by excess, its name apart.
const FOR_A_PART: usize = 512;

/// The points that a wrong name is compared with, and those that are named when several have it.
const MOST_COMPARED: usize = 1_000;
const SHOWN: usize = 3;

/// All that is under a part, where it is in the space of that part: found once for all its copies,
/// wherever they are, as a script may ask for a point ten thousand times.
#[derive(Default)]
pub struct Points {
    /// In the order of the script, each one after what holds it.
    under: Vec<Under>,
    /// By what holds it, None for the part itself, and its step in a path.
    steps: HashMap<(Option<usize>, Rc<str>), usize>,
    /// The points of each name, and those names in the order they are first met.
    named: HashMap<Rc<str>, Vec<usize>>,
    names: Vec<Rc<str>>,
}

struct Under {
    holder: Option<usize>,
    step: Rc<str>,
    place: Place,
    /// None for what holds something.
    point: Option<Part>,
}

/// The point that is written so in a part, with its place where the part is: its path from the part,
/// or its name alone when no other has it.
pub fn find<'a>(part: &'a Part, written: &str, bench: &Bench) -> Result<(&'a Part, Place), Said> {
    let points = Points::of(&part.content, bench)?;
    let all = points.named.get(written);
    let all = all.map(Vec::as_slice).unwrap_or_default();
    // A path that is whole is right, whoever else has its name: else, the one the part holds itself
    // could not be asked for.
    let at = match (points.at(written), all) {
        (Some(at), _) | (None, &[at]) => at,
        (None, []) => return Err(points.unknown(part, written)),
        (None, all) => return Err(points.several(part, written, all)),
    };
    let found = &points.under[at];
    let point = found.point.as_ref();
    let point = point.ok_or_else(|| points.unknown(part, written))?;
    points.is_alone(part, written, (at, point))?;
    Ok((point, found.place.inside(&part.place)))
}

impl Points {
    fn of<'a>(content: &'a Content, bench: &Bench) -> Result<&'a Self, Said> {
        if let Some(known) = content.points.get() {
            return Ok(known);
        }
        bench.keep((content.parts as usize).saturating_mul(FOR_A_PART))?;
        let mut points = Self::default();
        points.add(content, None, bench)?;
        Ok(content.points.get_or_init(|| points))
    }

    fn add(
        &mut self,
        content: &Content,
        holder: Option<(usize, Place)>,
        bench: &Bench,
    ) -> Result<(), Said> {
        let mut ranks = Ranks::default();
        for thing in &content.things {
            let part = match thing {
                Held::Part(part) => part,
                Held::Gone(gone) => {
                    ranks.next(None, &gone.name);
                    continue;
                }
                Held::Shape(_) | Held::Mesh(_) => continue,
            };
            bench.go_on()?;
            // A name of a file has no end.
            bench.keep(part.name.len().saturating_mul(4))?;
            // As in the paths of the model.
            let rank = match part.content.rank {
                Some(rank) => rank,
                None => ranks.next(None, &part.name),
            };
            let step: Rc<str> = key(&part.name, rank).into();
            let place = match holder {
                Some((_, holder)) => part.place.inside(&holder),
                None => part.place,
            };
            let holder = holder.map(|(at, _)| at);
            let at = self.under.len();
            let is_point = part.holds_nothing();
            if is_point {
                let name: Rc<str> = key(&part.name, 1).into();
                let all = self.named.entry(Rc::clone(&name)).or_default();
                if all.is_empty() {
                    self.names.push(name);
                }
                all.push(at);
            }
            self.steps.insert((holder, Rc::clone(&step)), at);
            self.under.push(Under {
                holder,
                step,
                place,
                point: is_point.then(|| part.clone()),
            });
            self.add(&part.content, Some((at, place)), bench)?;
        }
        Ok(())
    }

    /// The point of that path.
    fn at(&self, path: &str) -> Option<usize> {
        let mut at = None;
        for step in path.split('/') {
            let step: Rc<str> = step.into();
            at = Some(*self.steps.get(&(at, step))?);
        }
        at.filter(|&at| self.under[at].point.is_some())
    }

    /// Refuses the first of two points that one part holds under one name: whoever writes that name may mean
    /// the other. One that is asked for by its rank is meant.
    fn is_alone(
        &self,
        part: &Part,
        written: &str,
        (at, point): (usize, &Part),
    ) -> Result<(), Said> {
        let Under { holder, step, .. } = &self.under[at];
        let first = key(&point.name, 1);
        let second: Rc<str> = key(&point.name, 2).into();
        let second = self.steps.get(&(*holder, second));
        let is_twice = second.is_some_and(|&second| self.under[second].point.is_some());
        if **step != *first || !is_twice {
            return Ok(());
        }
        let all = self.named.get(&**step).into_iter().flatten();
        let count = all.filter(|&&it| self.under[it].holder == *holder).count();
        let (name, written) = (quoted(&part.name), quoted(written));
        Err(Said::failed(format!(
            "the part {name} has {count} points {written}: only their order tells them apart, give each a name of its own"
        )))
    }

    fn path_of(&self, at: usize) -> String {
        let mut steps = Vec::new();
        let mut next = Some(at);
        while let Some(at) = next {
            steps.push(&*self.under[at].step);
            next = self.under[at].holder;
        }
        steps.reverse();
        steps.join("/")
    }

    fn unknown(&self, part: &Part, written: &str) -> Said {
        let which = if written.contains('/') {
            let points = self.under.iter().enumerate();
            let points = points.filter(|(_, it)| it.point.is_some());
            let points = points.take(MOST_COMPARED);
            let paths: Vec<String> = points.map(|(at, _)| self.path_of(at)).collect();
            or_which(written, paths.iter().map(String::as_str))
        } else {
            let names = self.names.iter().take(MOST_COMPARED);
            or_which(written, names.map(|it| &**it))
        };
        let (name, written) = (quoted(&part.name), quoted(written));
        Said::failed(format!("the part {name} has no point {written}{which}"))
    }

    fn several(&self, part: &Part, written: &str, all: &[usize]) -> Said {
        let paths = all.iter().take(SHOWN);
        let paths: Vec<String> = paths.map(|&at| quoted(&self.path_of(at))).collect();
        let (name, written) = (quoted(&part.name), quoted(written));
        let (count, paths) = (all.len(), paths.join(" or "));
        Said::failed(format!(
            "the part {name} has {count} points {written}: the path tells which, as {paths}"
        ))
    }
}
