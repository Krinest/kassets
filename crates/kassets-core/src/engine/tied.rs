//! The ropes of an output, and what they are tied to, as its description says them: `docs/ropes.md`. Both are there
//! whatever the module `destruction` says.

use serde::Serialize;

use super::cut::Cut;
use super::held::{of_output, take};
use super::text::{Field, Number, line, numbers};
use super::{Cutting, EngineError, MOST_TEXT, Shown, one_way};
use crate::fixings::{Judge, names, path_to};
use crate::ropes::{along, doubt};

/// What an output says of its ropes, each on a line.
#[derive(Default)]
pub(super) struct Tied {
    ropes: Vec<String>,
    ties: Vec<String>,
}

#[derive(Serialize)]
struct RopeLine<'a> {
    id: &'a str,
    width: Number,
    line: Vec<[Number; 4]>,
}

#[derive(Serialize)]
struct TieLine<'a> {
    id: &'a str,
    rope: OnRope,
    #[serde(skip_serializing_if = "Option::is_none")]
    other: Option<OtherEnd>,
    #[serde(skip_serializing_if = "Option::is_none")]
    to: Option<&'static str>,
}

#[derive(Serialize)]
struct OnRope {
    path: Vec<String>,
    along: Number,
    position: [Number; 3],
}

#[derive(Serialize)]
struct OtherEnd {
    path: Vec<String>,
    position: [Number; 3],
    rotation: [Number; 4],
}

impl Tied {
    /// Finds them. What is said of a fixing on a rope that does not hold, without the module, and of a place that is
    /// as near to two bits of a rope, is added to `lost`: with the module, the fixings say the first. `whose` begins
    /// the sentence of an error.
    pub fn of(
        cutting: &Cutting,
        (cut, at): (&Cut, usize),
        (shown, placed): (&Shown, &[Option<String>]),
        whose: &str,
        lost: &mut Vec<String>,
    ) -> Result<Self, EngineError> {
        let ran = cutting.ran;
        let (model, made_of) = (ran.model, ran.made_of);
        let rope_of = |part: usize| made_of.ropes.get(part).and_then(Option::as_deref);
        // The last rope may be gone, and what held it is still to be said.
        if !made_of.ropes.iter().any(Option::is_some)
            && !made_of.fixings.iter().any(|it| made_of.is_on_rope(it))
        {
            return Ok(Self::default());
        }
        let mut tied = Self::default();
        for (now, part) in shown.model.parts.iter().enumerate() {
            let whole = shown.whole[now];
            let Some(rope) = rope_of(whole).filter(|_| placed[now].is_none()) else {
                continue;
            };
            let mesh = part.mesh.map(|mesh| &shown.model.meshes[mesh]);
            if !mesh.is_some_and(|mesh| mesh.triangle_count() > 0) {
                continue;
            }
            let id = match now {
                0 => "",
                _ => cutting.identities[whole].as_str(),
            };
            let points = rope.line.iter().map(|it| numbers(it.map(|n| n as f32)));
            tied.ropes.push(line(&RopeLine {
                id,
                width: Number(rope.width as f32),
                line: points.collect(),
            })?);
        }
        let of = (model, made_of);
        let on_ropes = || of_output(cutting, cut, at).filter(|it| made_of.is_on_rope(it));
        let looks = cutting.looks.as_ref();
        let mut judge = Judge::new(of, looks, &cutting.identities, on_ropes());
        let mut left = MOST_TEXT;
        for fixing in on_ropes() {
            if !(ran.go_on)() {
                return Err(EngineError::Stopped);
            }
            let ends = fixing.ends.all();
            let judged = judge.of(fixing).map_err(|_| {
                let what = judge.too_long(fixing);
                EngineError::Model(format!("{whose}{what}"))
            })?;
            if let Some(left_out) = judged.left_out {
                if !ran.destruction {
                    take(&mut left, left_out.what.len(), whose)?;
                    lost.push(left_out.what);
                }
                continue;
            }
            let id = cutting.identities[fixing.point].as_str();
            let mut path = |part: usize| -> Result<Vec<String>, EngineError> {
                let path = path_to(of, &cutting.identities, at, part);
                take(&mut left, path.iter().map(|step| step.len()).sum(), whose)?;
                Ok(path.into_iter().map(str::to_owned).collect())
            };
            for (end, on) in ends.iter().enumerate() {
                let Some(rope) = rope_of(on.part) else {
                    continue;
                };
                let found = along(rope, on.place.at());
                let (who, name) = names(of, &cutting.identities, fixing, on);
                lost.extend(doubt(&who, &name, &found));
                // An anchor has one end.
                let other = ends.get(1 - end).filter(|_| ends.len() == 2);
                let to = other.is_none().then_some("outside");
                let on_rope = OnRope {
                    path: path(on.part)?,
                    along: Number(found.metres as f32),
                    position: numbers(found.at.map(|it| it as f32)),
                };
                let other = match other {
                    Some(other) => Some(OtherEnd {
                        path: path(other.part)?,
                        position: numbers(other.place.at().map(|it| it as f32)),
                        rotation: numbers(one_way(other.place.turn()).to_array()),
                    }),
                    None => None,
                };
                tied.ties.push(line(&TieLine {
                    id,
                    rope: on_rope,
                    other,
                    to,
                })?);
            }
        }
        Ok(tied)
    }

    /// Puts them in a description, after the fixings: those are put again once their pieces are known.
    pub fn say(&self, fields: &mut Vec<(&'static str, Field)>) {
        const FIELDS: [&str; 2] = ["ropes", "ties"];
        fields.retain(|(name, _)| !FIELDS.contains(name));
        if !self.ropes.is_empty() {
            fields.push((FIELDS[0], Field::List(self.ropes.clone())));
        }
        if !self.ties.is_empty() {
            fields.push((FIELDS[1], Field::List(self.ties.clone())));
        }
    }
}
