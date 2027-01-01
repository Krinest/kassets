//! What the points of an output hold, as its description says it: `docs/fixings.md`.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use super::cut::Cut;
use super::pieces::OfFile;
use super::text::{EndLine, Field, FixingLine, NotHeldLine, line, numbers};
use super::{Building, Cutting, EngineError, MOST_TEXT, one_way};
use crate::fixings::{
    Judge, LeftOut, Near, between, names, path_to, too_long, turned_off, work_on,
};
use crate::made_of::{End, Ends, Fixing};
use crate::report::quoted;
use crate::solids::grouped;

/// The fixings of an output, before its parts are broken.
#[derive(Default)]
pub(super) struct Held<'a> {
    fixings: Vec<One<'a>>,
    /// Those that do not hold, by their identities.
    left_out: Vec<(String, LeftOut)>,
    /// Whether a hand took away all that one of its points held.
    has_emptied: bool,
}

struct One<'a> {
    id: String,
    fixing: &'a Fixing,
    ends: Vec<EndLine>,
}

/// What a part is broken into, with what it was made from. None for one that is not.
type OfPart = Option<(Near, String)>;

/// Takes a text from the bytes that are left for a description, before it is copied: a file may have a name of some
/// megabytes, and a thousand fixings on a part under it. `whose` begins the sentence of an error.
pub(super) fn take(left: &mut usize, bytes: usize, whose: &str) -> Result<(), EngineError> {
    *left = left.checked_sub(bytes).ok_or_else(|| {
        let what = format!(
            "{whose}its description takes more than {} bytes",
            grouped(MOST_TEXT as u64)
        );
        EngineError::Model(what)
    })?;
    Ok(())
}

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
    let name = &cutting.identities[first.point];
    Some(turned_off(first, name, 1 + all.count()))
}

impl<'a> Held<'a> {
    /// Finds those that hold. What is said of the others is added to `lost`. `whose` begins the sentence of an error.
    pub fn of(
        cutting: &Cutting<'a>,
        cut: &Cut,
        at: usize,
        whose: &str,
        lost: &mut Vec<String>,
    ) -> Result<Self, EngineError> {
        let ran = cutting.ran;
        let of = (ran.model, ran.made_of);
        let all = of_output(cutting, cut, at);
        let mut judge = Judge::new(of, cutting.looks.as_ref(), &cutting.identities, all);
        let is_own = |point: usize| {
            let own = point.checked_sub(at).and_then(|own| cut.own.get(own));
            own.is_some_and(Option::is_some)
        };
        let mut held = Self {
            has_emptied: ran.made_of.emptied.iter().any(|&point| is_own(point)),
            ..Self::default()
        };
        let mut left = MOST_TEXT;
        for fixing in of_output(cutting, cut, at) {
            if !(ran.go_on)() {
                return Err(EngineError::Stopped);
            }
            let id = cutting.identities[fixing.point].clone();
            let judged = judge.of(fixing).map_err(|_| {
                let what = judge.too_long(fixing);
                EngineError::Model(format!("{whose}{what}"))
            })?;
            if let Some(left_out) = judged.left_out {
                take(&mut left, left_out.what.len(), whose)?;
                lost.push(left_out.what.clone());
                held.left_out.push((id, left_out));
                continue;
            }
            let line = |end: &End| -> Result<EndLine, EngineError> {
                let path = path_to(of, &cutting.identities, at, end.part);
                take(&mut left, path.iter().map(|step| step.len()).sum(), whose)?;
                Ok(EndLine {
                    path: path.into_iter().map(str::to_owned).collect(),
                    position: numbers(end.place.at().map(|it| it as f32)),
                    rotation: numbers(one_way(end.place.turn()).to_array()),
                    piece: None,
                    made_from: None,
                })
            };
            held.fixings.push(One {
                id,
                fixing,
                ends: fixing
                    .ends
                    .all()
                    .iter()
                    .map(line)
                    .collect::<Result<_, _>>()?,
            });
        }
        Ok(held)
    }

    /// Whether the script says one, held or not.
    pub fn is_there(&self) -> bool {
        !self.fixings.is_empty() || !self.left_out.is_empty() || self.has_emptied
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
    /// back from its file, which is made before. `whose` begins the sentence of an error.
    pub fn carry(
        &mut self,
        building: &Building,
        cutting: &Cutting,
        own: Option<&[u8]>,
        placed: &HashMap<&str, &str>,
        whose: &str,
        lost: &mut Vec<String>,
    ) -> Result<(), EngineError> {
        let ran = cutting.ran;
        // By the output, None for this one, and the identity of the part there: its place in the list.
        let mut known: HashMap<(Option<String>, String), usize> = HashMap::new();
        let mut parts: Vec<OfPart> = Vec::new();
        // The files that they are in, by their outputs, None for this one.
        let mut files: HashMap<Option<&str>, OfFile> = HashMap::new();
        // For each end, that of its part.
        let mut on: Vec<Option<usize>> = Vec::new();
        for line in self.fixings.iter().flat_map(|one| &one.ends) {
            if !(ran.go_on)() {
                return Err(EngineError::Stopped);
            }
            let Some((part, through)) = line.path.split_last() else {
                on.push(None);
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
            on.push(Some(match known.entry(key) {
                Entry::Occupied(known) => *known.get(),
                Entry::Vacant(place) => {
                    parts.push(match file {
                        Some(file) => {
                            let file = match files.entry(output) {
                                Entry::Occupied(known) => known.into_mut(),
                                Entry::Vacant(place) => {
                                    let file = OfFile::open(file);
                                    place.insert(file.map_err(|why| not_read_back(output, &why))?)
                                }
                            };
                            read(file, output, part)?
                        }
                        None => None,
                    });
                    *place.insert(parts.len() - 1)
                }
            }));
        }
        // Once all of them are read: what it may take goes by their triangles.
        let mut work = work_on(parts.iter().flatten().map(|(near, _)| near));
        let count = self.fixings.len();
        let mut on = on.into_iter();
        for one in &mut self.fixings {
            for (end, line) in one.fixing.ends.all().iter().zip(&mut one.ends) {
                if !(ran.go_on)() {
                    return Err(EngineError::Stopped);
                }
                let of_part = on.next().flatten().and_then(|part| parts[part].as_ref());
                let Some((near, made_from)) = of_part else {
                    continue;
                };
                let carrier = near
                    .carrier(end, &mut work)
                    .map_err(|_| EngineError::Model(format!("{whose}{}", too_long(count))))?;
                let Some(carrier) = carrier else {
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

fn not_read_back(output: Option<&str>, why: &str) -> EngineError {
    let of = output.map(|output| format!(" of {}", quoted(output)));
    let of = of.unwrap_or_default();
    EngineError::Model(format!("the pieces{of} cannot be read back: {why}"))
}

/// The pieces of a part, from the file of its output.
fn read(file: &OfFile, output: Option<&str>, part: &str) -> Result<OfPart, EngineError> {
    let of_part = file.part(part);
    let of_part = of_part.map_err(|why| not_read_back(output, &why))?;
    Ok(of_part.map(|it| {
        let digits = it.from.iter().map(|byte| format!("{byte:02x}"));
        (Near::of_pieces(it.triangles, it.cut), digits.collect())
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_refused_before_it_is_copied() {
        let mut left = 8;
        take(&mut left, 8, "").unwrap();
        assert_eq!(left, 0);
        let refused = take(&mut left, 1, "yard.kasset:3: ").unwrap_err();
        let most = grouped(MOST_TEXT as u64);
        let what = format!("yard.kasset:3: its description takes more than {most} bytes");
        assert_eq!(refused.to_string(), what);
    }
}
