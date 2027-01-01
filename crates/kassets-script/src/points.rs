//! The points that a part holds, by what a script writes to find one of them. The parts that a fixing holds are
//! found in the same way.

use std::collections::HashMap;
use std::rc::Rc;

use kassets_core::model::{Ranks, key};
use kassets_core::solids::{Place, grouped};

use crate::check::Bench;
use crate::error::Said;
use crate::things::{Content, Held, Holding, Other, Part};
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
    /// Whether the part itself draws: many points of one part may ask.
    draws: bool,
    /// In the order of the script, each one after what holds it.
    under: Vec<Under>,
    /// By what holds it, None for the part itself, and its step in a path.
    steps: HashMap<(Option<usize>, Rc<str>), usize>,
    /// The points of each name, and those names in the order they are first met.
    named: HashMap<Rc<str>, Vec<usize>>,
    names: Vec<Rc<str>>,
    /// The same of the parts that draw something themselves.
    drawing: HashMap<Rc<str>, Vec<usize>>,
    drawing_names: Vec<Rc<str>>,
    /// How many of those under it are in the model.
    there: usize,
}

struct Under {
    /// Its rank among those that are in the model. None for one that a hand took away: it keeps its name, for no other
    /// one to be taken for it.
    rank: Option<usize>,
    /// A hand put it down in this very model, whose script never names it.
    is_added: bool,
    holder: Option<usize>,
    step: Rc<str>,
    place: Place,
    /// None for what holds something.
    point: Option<Part>,
    draws: bool,
    is_rope: bool,
}

/// Whether a part has a shape of its own: what a group holds is not its own.
fn draws(content: &Content) -> bool {
    let mut things = content.things.iter();
    things.any(|thing| matches!(thing, Held::Shape(_) | Held::Mesh(_)))
}

fn is_rope(content: &Content) -> bool {
    let mut things = content.things.iter();
    things.any(|thing| matches!(thing, Held::Shape(shape) if shape.solid.is_rope()))
}

/// What a point that holds something is called.
pub fn what(holding: &Holding) -> &'static str {
    match holding.other {
        Other::Outside => "anchor",
        Other::Named(_) | Other::Around => "fixing",
    }
}

/// Where a part that a point holds is.
#[derive(Debug)]
pub enum Side {
    /// 0 for the part that the point is in, else one more than its rank among all that is under that one in the model,
    /// each after what holds it.
    There(usize),
    /// A hand took it away.
    Gone {
        /// The path of the piece that it took, from the part that the point is in: this one, or what held it.
        path: String,
        /// Whether this one, and not that piece, is a rope.
        is_rope: bool,
    },
}

/// The parts that a point holds, once it is in the part of this content. The second is None for an anchor. `name` is
/// that of the point.
pub fn ends(
    content: &Content,
    holding: &Holding,
    name: &str,
    bench: &Bench,
) -> Result<(Side, Option<Side>), Said> {
    let points = Points::of(content, bench)?;
    let who = format!("the {} {}", what(holding), quoted(name));
    let around = quoted(&content.name);
    let failed = |what: String| Said {
        at: holding.at,
        ..Said::failed(what)
    };
    let find = |written: &str| {
        let found = points.part(written, &who, &around);
        found.map(|at| at + 1).map_err(failed)
    };
    let one = match &holding.one {
        Some(written) => find(written)?,
        None => 0,
    };
    let other = match &holding.other {
        Other::Named(written) => Some(find(written)?),
        Other::Around => Some(0),
        Other::Outside => None,
    };
    let is_around = one == 0 || other == Some(0);
    if is_around && !points.draws {
        return Err(failed(match &holding.one {
            Some(one) => format!(
                "{who} holds {} to the part that it is in, {around}, which draws nothing itself: name two parts",
                quoted(one)
            ),
            None => format!(
                "{who} holds the part that it is in, {around}, which draws nothing itself: name a part that it holds"
            ),
        }));
    }
    if other == Some(one) {
        let one = holding.one.as_deref().unwrap_or(&content.name);
        return Err(failed(format!(
            "{who} holds {} and itself: a fixing is between two parts",
            quoted(one)
        )));
    }
    let side = |at: usize| points.side(at);
    Ok((side(one), other.map(side)))
}

/// Why the parts that a point holds are not found in a part that holds something else than it was `given`: the paths of
/// those that have a name that it wrote in only one of the two.
pub fn changed(
    (given, now): (&Content, &Content),
    holding: &Holding,
    bench: &Bench,
) -> Result<Vec<String>, Said> {
    let (given, now) = (Points::of(given, bench)?, Points::of(now, bench)?);
    let other = match &holding.other {
        Other::Named(written) => Some(written),
        Other::Around | Other::Outside => None,
    };
    let mut names = holding.one.iter().chain(other);
    let Some(lost) = names.find(|it| now.part(it, "", "").is_err()) else {
        return Ok(Vec::new());
    };
    let [was, is] = [given, now].map(|points| points.meant(lost));
    let gone = was.iter().filter(|path| !is.contains(path));
    let new = is.iter().filter(|path| !was.contains(path));
    Ok(gone.chain(new).cloned().collect())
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
        let mut points = Self {
            draws: draws(content),
            ..Self::default()
        };
        points.add(content, None, (false, false), bench)?;
        Ok(content.points.get_or_init(|| points))
    }

    fn add(
        &mut self,
        content: &Content,
        holder: Option<(usize, Place)>,
        (is_away, is_placed): (bool, bool),
        bench: &Bench,
    ) -> Result<(), Said> {
        let mut ranks = Ranks::default();
        for thing in &content.things {
            let (part, is_gone) = match thing {
                Held::Part(part) => (part, false),
                Held::Gone(part) => (part, true),
                Held::Shape(_) | Held::Mesh(_) => continue,
            };
            bench.go_on()?;
            if is_gone {
                // It is in no count of the parts.
                bench.keep((part.content.parts as usize).saturating_mul(FOR_A_PART))?;
            }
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
            let above = holder.map(|(at, _)| at);
            let at = self.under.len();
            let is_away = is_away || is_gone;
            let rank = (!is_away).then_some(self.there);
            self.there += usize::from(!is_away);
            // One in a model that is placed is of that model, as all that its script draws.
            let is_put = !is_placed && part.before.as_ref().is_some_and(|it| it.is_added);
            let is_added = is_put || above.is_some_and(|above| self.under[above].is_added);
            let is_point = !is_away && part.holds_nothing();
            if is_point {
                let name: Rc<str> = key(&part.name, 1).into();
                let all = self.named.entry(Rc::clone(&name)).or_default();
                if all.is_empty() {
                    self.names.push(name);
                }
                all.push(at);
            }
            let draws = draws(&part.content);
            if draws && !is_added {
                let name: Rc<str> = key(&part.name, 1).into();
                let all = self.drawing.entry(Rc::clone(&name)).or_default();
                if all.is_empty() {
                    self.drawing_names.push(name);
                }
                all.push(at);
            }
            self.steps.insert((above, Rc::clone(&step)), at);
            self.under.push(Under {
                rank,
                is_added,
                holder: above,
                step,
                place,
                point: is_point.then(|| part.clone()),
                draws,
                is_rope: is_rope(&part.content),
            });
            let is_placed = is_placed || part.given_by.is_some();
            self.add(
                &part.content,
                Some((at, place)),
                (is_away, is_placed),
                bench,
            )?;
        }
        Ok(())
    }

    /// The part that draws and is written so, by its rank under the part: its path, or its name alone when no other
    /// one has it. `who` holds it, in the part `around`. An error is a sentence.
    fn part(&self, written: &str, who: &str, around: &str) -> Result<usize, String> {
        let all = self.drawing.get(written);
        let said = quoted(written);
        match (self.script_at(written), all.map(Vec::as_slice)) {
            (Some(at), _) if self.under[at].draws => Ok(at),
            (Some(at), _) => Err(format!(
                "{who} holds {said}, which draws nothing itself: {}",
                self.drawn_under(at)
            )),
            (None, Some(&[at])) => Ok(at),
            (None, Some(all)) => {
                let (count, paths) = (all.len(), self.paths_of(all));
                Err(format!(
                    "{who} holds {said}, and the part {around} has {} parts {said}: the path tells which, as {paths}",
                    grouped(count as u64)
                ))
            }
            (None, None) => {
                // A group, a point or a volume farther under it.
                let mut own = self.under.iter();
                if let Some(at) = own.position(|it| !it.is_added && *it.step == *written) {
                    return Err(format!(
                        "{who} holds {said}, which draws nothing itself: {}",
                        self.drawn_under(at)
                    ));
                }
                let is_one = |it: &Under| it.draws && !it.is_added;
                let which = self.which(written, &self.drawing_names, is_one);
                Err(format!(
                    "{who} holds {said}, and the part {around} has no part {said}{which}"
                ))
            }
        }
    }

    /// What has that path, but for what a hand put down since the script was written.
    fn script_at(&self, path: &str) -> Option<usize> {
        self.any_at(path).filter(|&at| !self.under[at].is_added)
    }

    /// The paths of the parts that draw and that a name, or a path, may mean.
    fn meant(&self, written: &str) -> Vec<String> {
        let named = self.drawing.get(written).into_iter().flatten().copied();
        let by_path = self.script_at(written);
        let by_path = by_path.filter(|&at| self.under[at].draws);
        named.chain(by_path).map(|at| self.path_of(at)).collect()
    }

    /// Where a part is: 0 is the one that holds all of them.
    fn side(&self, at: usize) -> Side {
        let Some(under) = at.checked_sub(1) else {
            return Side::There(0);
        };
        if let Some(rank) = self.under[under].rank {
            return Side::There(rank + 1);
        }
        let mut taken = under;
        while let Some(holder) = self.under[taken].holder
            && self.under[holder].rank.is_none()
        {
            taken = holder;
        }
        Side::Gone {
            path: self.path_of(taken),
            is_rope: self.under[under].is_rope,
        }
    }

    /// The point of that path.
    fn at(&self, path: &str) -> Option<usize> {
        self.any_at(path)
            .filter(|&at| self.under[at].point.is_some())
    }

    /// What has that path.
    fn any_at(&self, path: &str) -> Option<usize> {
        let mut at = None;
        for step in path.split('/') {
            let step: Rc<str> = step.into();
            at = Some(*self.steps.get(&(at, step))?);
        }
        at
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
            "the part {name} has {} points {written}: only their order tells them apart, give each a name of its own",
            grouped(count as u64)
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

    /// The end of the sentence that says that a name, or a path, is not known. `is_one` tells what could be meant,
    /// and `names` are the names of those.
    fn which(&self, written: &str, names: &[Rc<str>], is_one: impl Fn(&Under) -> bool) -> String {
        if written.contains('/') {
            let all = self.under.iter().enumerate();
            let all = all.filter(|(_, it)| is_one(it)).take(MOST_COMPARED);
            let paths: Vec<String> = all.map(|(at, _)| self.path_of(at)).collect();
            or_which(written, paths.iter().map(String::as_str))
        } else {
            let names = names.iter().take(MOST_COMPARED);
            or_which(written, names.map(|it| &**it))
        }
    }

    /// What to name in place of the part at `at`, which draws nothing itself: the parts under it that draw, by their
    /// paths. A placed model may draw only in one of its parts.
    fn drawn_under(&self, at: usize) -> String {
        let is_under = |mut it: usize| {
            while let Some(holder) = self.under[it].holder {
                if holder == at {
                    return true;
                }
                it = holder;
            }
            false
        };
        let all = (0..self.under.len()).filter(|&it| {
            let under = &self.under[it];
            under.draws && !under.is_added && is_under(it)
        });
        let all: Vec<usize> = all.collect();
        let paths = all.iter().take(SHOWN);
        let mut paths: Vec<String> = paths.map(|&it| quoted(&self.path_of(it))).collect();
        match (all.len() - paths.len(), paths.pop()) {
            (_, None) => "name a part that it holds".to_owned(),
            (0, Some(last)) if paths.is_empty() => format!("name the part that it holds: {last}"),
            (0, Some(last)) => format!("name a part that it holds: {} or {last}", paths.join(", ")),
            (more, Some(last)) => format!(
                "name a part that it holds: {}, {last} or {} more",
                paths.join(", "),
                grouped(more as u64)
            ),
        }
    }

    /// Some of these, for the sentence that says that several have a name.
    fn paths_of(&self, all: &[usize]) -> String {
        let paths = all.iter().take(SHOWN);
        let paths: Vec<String> = paths.map(|&at| quoted(&self.path_of(at))).collect();
        paths.join(" or ")
    }

    fn unknown(&self, part: &Part, written: &str) -> Said {
        let which = self.which(written, &self.names, |it| it.point.is_some());
        let (name, written) = (quoted(&part.name), quoted(written));
        Said::failed(format!("the part {name} has no point {written}{which}"))
    }

    fn several(&self, part: &Part, written: &str, all: &[usize]) -> Said {
        let (name, written) = (quoted(&part.name), quoted(written));
        let (count, paths) = (all.len(), self.paths_of(all));
        Said::failed(format!(
            "the part {name} has {} points {written}: the path tells which, as {paths}",
            grouped(count as u64)
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::OnceCell;
    use std::sync::Arc;

    use kassets_core::solids::{Budget, Detail};

    use super::*;

    /// Many points of one part may ask whether it draws: the answer is the one that was noted, and what the part holds
    /// is not gone through again.
    #[test]
    fn a_part_is_gone_through_once_for_all_its_points() {
        let wall = |draws: Option<bool>| Content {
            name: "wall".into(),
            things: Vec::new(),
            calls: Arc::from([]),
            parts: 1,
            triangles: 0,
            deep: 1,
            rank: None,
            volume: None,
            is_point: false,
            role: None,
            points: match draws {
                Some(draws) => OnceCell::from(Points {
                    draws,
                    ..Points::default()
                }),
                None => OnceCell::new(),
            },
        };
        let bench = Bench::new(Budget::default(), 0, Detail::Fine, Arc::default());
        let anchor = Holding {
            one: None,
            other: Other::Outside,
            at: None,
        };
        let ends = |wall: &Content| ends(wall, &anchor, "pin", &bench);
        // It holds nothing: only what was noted says that it draws.
        let known = wall(Some(true));
        for _ in 0..3 {
            assert!(matches!(ends(&known), Ok((Side::There(0), None))));
        }
        // The first one that asks notes it.
        let fresh = wall(None);
        assert!(ends(&fresh).is_err());
        assert!(fresh.points.get().is_some_and(|points| !points.draws));
    }
}
