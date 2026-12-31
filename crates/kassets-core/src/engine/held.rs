//! What the points of an output hold, as its description says it: `docs/fixings.md`.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use super::cut::Cut;
use super::text::{EndLine, Field, FixingLine, NotHeldLine, line, numbers};
use super::{Building, Cutting, EngineError, one_way, pieces};
use crate::fixings::{Judge, LeftOut, Near, between, names, path_to};
use crate::made_of::{End, Ends, Fixing};
use crate::project;
use crate::report::quoted;

/// The fixings of an output, before its parts are broken.
#[derive(Default)]
pub(super) struct Held<'a> {
    fixings: Vec<One<'a>>,
    /// Those that do not hold, by their identities.
    left_out: Vec<(String, LeftOut)>,
}

struct One<'a> {
    id: String,
    fixing: &'a Fixing,
    ends: Vec<EndLine>,
}

/// What a part is broken into, with what it was made from. None for one that is not.
type OfPart = Option<(Near, String)>;

/// Those of an output, in the order of their points.
pub(super) fn of_output<'c>(
    cutting: &Cutting<'c>,
    cut: &Cut,
    at: usize,
) -> impl Iterator<Item = &'c Fixing> {
    let all = &cutting.ran.made_of.fixings;
    let first = all.partition_point(|it| it.point < at);
    let all = all[first..].iter();
    let all = all.take_while(move |it| it.point - at < cut.own.len());
    all.filter(move |it| cut.own[it.point - at].is_some())
}

/// What is said of the fixings of an output in a project that turns `destruction` off. None when it has none, but
/// for those of its ropes: [`Tied`](super::tied::Tied) keeps them.
pub(super) fn left_out(cutting: &Cutting, cut: &Cut, at: usize) -> Option<String> {
    let made_of = cutting.ran.made_of;
    let mut all = of_output(cutting, cut, at).filter(|it| !made_of.is_on_rope(it));
    let first = all.next()?;
    let name = quoted(&cutting.identities[first.point]);
    let who = match all.count() {
        0 => format!("the {} {name} is", first.what()),
        more => format!("{} fixings, {name} first, are", more + 1),
    };
    let file = project::FILE;
    Some(format!(
        "{who} left out, as {file} says destruction = false"
    ))
}

impl<'a> Held<'a> {
    /// Finds those that hold. What is said of the others is added to `lost`.
    pub fn of(
        cutting: &Cutting<'a>,
        cut: &Cut,
        at: usize,
        lost: &mut Vec<String>,
    ) -> Result<Self, EngineError> {
        let ran = cutting.ran;
        let of = (ran.model, ran.made_of);
        let mut judge = Judge::new(of, cutting.looks.as_ref(), &cutting.identities);
        let mut held = Self::default();
        for fixing in of_output(cutting, cut, at) {
            if !(ran.go_on)() {
                return Err(EngineError::Stopped);
            }
            let id = cutting.identities[fixing.point].clone();
            if let Some(left_out) = judge.of(fixing).left_out {
                lost.push(left_out.what.clone());
                held.left_out.push((id, left_out));
                continue;
            }
            let line = |end: &End| {
                let path = path_to(of, &cutting.identities, at, end.part);
                EndLine {
                    path: path.into_iter().map(str::to_owned).collect(),
                    position: numbers(end.place.at().map(|it| it as f32)),
                    rotation: numbers(one_way(end.place.turn()).to_array()),
                    piece: None,
                    made_from: None,
                }
            };
            held.fixings.push(One {
                id,
                fixing,
                ends: fixing.ends.all().iter().map(line).collect(),
            });
        }
        Ok(held)
    }

    /// Whether the script says one, held or not.
    pub fn is_there(&self) -> bool {
        !self.fixings.is_empty() || !self.left_out.is_empty()
    }

    /// Puts them in a description, after its movements, in the place of what was said of them before their pieces
    /// were known.
    pub fn say(&self, fields: &mut Vec<(&'static str, Field)>) -> Result<(), EngineError> {
        const FIELDS: [&str; 2] = ["fixings", "fixings_left_out"];
        fields.retain(|(name, _)| !FIELDS.contains(name));
        let [held, left_out] = self.lines()?;
        // An empty list says that the script has some, and that none holds.
        if self.is_there() {
            fields.push((FIELDS[0], Field::List(held)));
        }
        if !left_out.is_empty() {
            fields.push((FIELDS[1], Field::List(left_out)));
        }
        Ok(())
    }

    /// The lines of those that hold, then of the others.
    fn lines(&self) -> Result<[Vec<String>; 2], EngineError> {
        let held = self.fixings.iter().map(|one| {
            let is_anchored = matches!(one.fixing.ends, Ends::Anchored(_));
            line(&FixingLine {
                id: &one.id,
                between: (!is_anchored).then_some(&one.ends[..]),
                to: is_anchored.then_some("outside"),
                anchored: one.ends.first().filter(|_| is_anchored),
            })
        });
        let left_out = self.left_out.iter().map(|(id, left_out)| {
            line(&NotHeldLine {
                id,
                reason: left_out.reason,
                what: &left_out.what,
            })
        });
        Ok([
            held.collect::<Result<_, _>>()?,
            left_out.collect::<Result<_, _>>()?,
        ])
    }

    /// Finds the piece that carries each end, once the parts are broken: `own` is the file of the pieces of this
    /// output, and `placed` what each of its nodes places, by their identities. Those of another output are read
    /// back from its file, which is made before.
    pub fn carry(
        &mut self,
        building: &Building,
        cutting: &Cutting,
        own: Option<&[u8]>,
        placed: &HashMap<&str, &str>,
        lost: &mut Vec<String>,
    ) -> Result<(), EngineError> {
        let ran = cutting.ran;
        // By the output, None for this one, and the identity of the part there.
        let mut known: HashMap<(Option<String>, String), OfPart> = HashMap::new();
        for one in &mut self.fixings {
            for (end, line) in one.fixing.ends.all().iter().zip(&mut one.ends) {
                if !(ran.go_on)() {
                    return Err(EngineError::Stopped);
                }
                let Some((part, through)) = line.path.split_last() else {
                    continue;
                };
                let mut output: Option<&str> = None;
                for (depth, node) in through.iter().enumerate() {
                    output = match (depth, output) {
                        (0, _) => placed.get(node.as_str()).copied(),
                        (_, Some(output)) => building.placed_by(output, node),
                        (_, None) => None,
                    };
                }
                let file = match output {
                    Some(output) => building.pieces_of(output),
                    None => own.filter(|_| through.is_empty()),
                };
                let key = (output.map(str::to_owned), part.clone());
                let of_part = match known.entry(key) {
                    Entry::Occupied(known) => known.into_mut(),
                    Entry::Vacant(place) => place.insert(read(file, output, part)?),
                };
                let Some((near, made_from)) = of_part else {
                    continue;
                };
                let Some(carrier) = near.carrier(end) else {
                    continue;
                };
                line.piece = Some(carrier.piece);
                line.made_from = Some(made_from.clone());
                let of = (ran.model, ran.made_of);
                let (who, part) = names(of, &cutting.identities, one.fixing, end);
                lost.extend(between(&who, &part, &carrier));
            }
        }
        Ok(())
    }
}

/// The pieces of a part, from the file of its output.
fn read(file: Option<&[u8]>, output: Option<&str>, part: &str) -> Result<OfPart, EngineError> {
    let Some(file) = file else {
        return Ok(None);
    };
    let of_part = pieces::part_of(file, part).map_err(|why| {
        let of = output.map(|output| format!(" of {}", quoted(output)));
        let of = of.unwrap_or_default();
        EngineError::Model(format!("the pieces{of} cannot be read back: {why}"))
    })?;
    Ok(of_part.map(|it| {
        let digits = it.from.iter().map(|byte| format!("{byte:02x}"));
        (Near::of_pieces(it.triangles), digits.collect())
    }))
}
